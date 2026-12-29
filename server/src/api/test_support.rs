use crate::api::ApiState;
use crate::attention::AttentionList;
use crate::claim_registry::ClaimRegistry;
use crate::core_tasks::CoreTasks;
use crate::database::{Database, DatabaseError};
use crate::domain::{
    Command, CommandFailure, Controller, Discovery, DispatchId, Event, Integration, IntegrationError,
    IntegrationStatus, Permission, Token,
};
use crate::event_log::{self, EventLogSender};
use crate::flow_engine::SchedulerCommand;
use crate::flow_registry::FlowRegistry;
use crate::preset_registry::PresetRegistry;
use crate::repositories::{
    EventLogRepository, FlowRepository, GroupRepository, PresetRepository, TokenRepository, UserRepository,
    ZoneRepository,
};
use crate::services::{
    AttentionService, DeviceService, EventLogService, FlowService, GroupService, PresetService, ZoneService,
};
use crate::store::StoreSnapshot;
use async_trait::async_trait;
use axum::response::Response;
use chrono::{TimeDelta, Utc};
use http_body_util::BodyExt;
use metrics_exporter_prometheus::PrometheusBuilder;
use rusqlite::params;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc, watch};

pub(super) const VALID_FLOW_ID: &str = "01K7KK6H5R7Y72QJEJSJQCKMRQ";
pub(super) const VALID_FLOW_JSON: &str = include_str!("../../tests/resources/flows/logFlow.json");
pub(super) const INVALID_FLOW_JSON: &str = include_str!("../../tests/resources/flows/invalid/missingEndNodeFlow.json");

/// A flow whose only action controls a group that doesn't exist in the default snapshot
pub(super) const UNKNOWN_GROUP_FLOW_JSON: &str = r#"{"id":"flow","name":"Test","nodes":[
    {"id":"startNode","type":"startNode","outgoingNode":"groupNode"},
    {"id":"groupNode","type":"actionNode","outgoingNode":"endNode","action":{"type":"controlGroup","groupId":"unknown","property":{}}},
    {"id":"endNode","type":"endNode"}
]}"#;

pub(super) fn assert_unknown_group_validation_failure(body: &serde_json::Value) {
    assert_eq!(body["code"], "validationFailed");
    assert_eq!(
        body["issues"],
        serde_json::json!([{
            "location": { "type": "node", "nodeId": "groupNode" },
            "code": "unknownGroup",
            "message": "unknown group 'unknown'"
        }])
    );
}

pub(super) fn valid_flow_document() -> serde_json::Value {
    serde_json::from_str(VALID_FLOW_JSON).expect("valid flow JSON")
}

/// The API state, plus the dependencies behind its flow service to seed and inspect them.
/// Bind `scheduler_rx` when the handler reserves a scheduler permit: dropping it, e.g. by leaving it out with `..`,
/// makes the scheduler unavailable.
pub(super) struct Fixture {
    pub(super) state: ApiState,
    pub(super) flow_repository: Arc<FlowRepository>,
    pub(super) flow_registry: Arc<FlowRegistry>,
    pub(super) scheduler_rx: mpsc::Receiver<SchedulerCommand>,
}

pub(super) fn create_state(flow_registry: FlowRegistry) -> Fixture {
    create_state_with_database(flow_registry).0
}

/// The API state with the given store snapshot, e.g. to seed groups
pub(super) fn create_state_with_snapshot(snapshot: StoreSnapshot) -> ApiState {
    build_state(FlowRegistry::new(vec![]), snapshot, draining_store_tx()).0.state
}

/// The API state with the given store snapshot and attention items
pub(super) fn create_state_with_attention(snapshot: StoreSnapshot, attention: AttentionList) -> ApiState {
    let mut state = create_state_with_snapshot(snapshot);
    let (_, attention_rx) = watch::channel(attention);
    state.attention_service = Arc::new(AttentionService::new(attention_rx));
    state
}

/// The API state, plus the event log's own database to seed events
pub(super) fn create_state_with_event_log() -> (ApiState, Database) {
    let mut state = create_state_with_snapshot(StoreSnapshot::default());
    let database = event_log_database();
    state.event_log_service = Arc::new(event_log_service(database.clone()));
    (state, database)
}

/// The API state with a running event log, plus the sender to write events with
pub(super) async fn create_state_with_event_log_writer() -> (ApiState, EventLogSender) {
    let mut state = create_state_with_snapshot(StoreSnapshot::default());
    let database = event_log_database();
    let (event_log, latest_event_id_rx) =
        event_log::spawn(database.clone(), TimeDelta::days(1)).await.expect("event log started");
    state.event_log_service =
        Arc::new(EventLogService::new(Arc::new(EventLogRepository::new(database)), latest_event_id_rx));
    (state, event_log)
}

/// The API state with the given snapshot and store event sender, to inspect the events a handler sends.
/// Also returns the database behind the repositories.
pub(super) fn create_state_with_store_tx(
    snapshot: StoreSnapshot,
    store_tx: mpsc::Sender<Event>,
) -> (ApiState, Database) {
    create_state_with_flows(FlowRegistry::new(vec![]), snapshot, store_tx)
}

/// Like `create_state_with_store_tx`, with the given flows registered
pub(super) fn create_state_with_flows(
    flow_registry: FlowRegistry,
    snapshot: StoreSnapshot,
    store_tx: mpsc::Sender<Event>,
) -> (ApiState, Database) {
    let (fixture, database) = build_state(flow_registry, snapshot, store_tx);
    (fixture.state, database)
}

/// A store event sender whose events are discarded, for tests that don't look at them
fn draining_store_tx() -> mpsc::Sender<Event> {
    let (store_tx, mut store_rx) = mpsc::channel(8);
    tokio::spawn(async move { while store_rx.recv().await.is_some() {} });
    store_tx
}

/// Also returns the database behind the repositories, to seed rows the repositories can't write
pub(super) fn create_state_with_database(flow_registry: FlowRegistry) -> (Fixture, Database) {
    build_state(flow_registry, StoreSnapshot::default(), draining_store_tx())
}

fn build_state(
    flow_registry: FlowRegistry,
    snapshot: StoreSnapshot,
    store_tx: mpsc::Sender<Event>,
) -> (Fixture, Database) {
    let (scheduler_tx, scheduler_rx) = mpsc::channel(8);
    let handle = PrometheusBuilder::new().build_recorder().handle();
    let database =
        Database::open(Path::new(":memory:"), crate::database::MIGRATIONS).expect("failed to open in-memory database");
    let flow_repository = Arc::new(FlowRepository::new(database.clone()));
    let flow_registry = Arc::new(flow_registry);
    let preset_repository = Arc::new(PresetRepository::new(database.clone()));
    let preset_registry = Arc::new(PresetRegistry::new(vec![]));
    let (_, snapshot_rx) = watch::channel(snapshot);
    let claim_registry = Arc::new(ClaimRegistry::default());
    // Without a reader, the event log drops what it receives
    let device_service = Arc::new(DeviceService::new(
        snapshot_rx.clone(),
        broadcast::channel(1).1,
        Arc::clone(&claim_registry),
        mpsc::channel(1).0,
    ));
    let flow_service = Arc::new(FlowService::new(
        Arc::clone(&flow_repository),
        Arc::clone(&flow_registry),
        preset_registry.clone(),
        scheduler_tx,
        snapshot_rx.clone(),
    ));
    let group_service = Arc::new(GroupService::new(
        snapshot_rx.clone(),
        Arc::new(GroupRepository::new(database.clone())),
        Arc::clone(&flow_registry),
        store_tx.clone(),
    ));
    let zone_service = Arc::new(ZoneService::new(
        snapshot_rx,
        Arc::new(ZoneRepository::new(database.clone())),
        Arc::clone(&flow_registry),
        store_tx,
    ));
    let preset_service = Arc::new(PresetService::new(preset_repository, preset_registry, Arc::clone(&flow_registry)));
    // Tasks that keep running until a test aborts them
    let core_tasks = CoreTasks {
        store: tokio::spawn(std::future::pending()),
        scheduler: tokio::spawn(std::future::pending()),
        store_listener: tokio::spawn(std::future::pending()),
    };
    let (_, attention_rx) = watch::channel(AttentionList::default());
    let attention_service = Arc::new(AttentionService::new(attention_rx));
    let event_log_service = Arc::new(event_log_service(event_log_database()));
    let state = ApiState::new(
        handle,
        database.clone(),
        Arc::new(UserRepository::new(database.clone())),
        Arc::new(core_tasks),
        vec![],
        claim_registry,
        device_service,
        flow_service,
        group_service,
        zone_service,
        preset_service,
        attention_service,
        event_log_service,
    );
    (Fixture { state, flow_repository, flow_registry, scheduler_rx }, database)
}

fn event_log_database() -> Database {
    Database::open(Path::new(":memory:"), crate::event_log::MIGRATIONS).expect("failed to open in-memory event log")
}

// Without a writer, so its streams end at once
fn event_log_service(database: Database) -> EventLogService {
    let (_, latest_event_id_rx) = watch::channel(0);
    EventLogService::new(Arc::new(EventLogRepository::new(database)), latest_event_id_rx)
}

/// Seeds a user with the given permissions and one token, and returns the `Authorization` header value for it
pub(super) async fn insert_user_with_token(database: &Database, permissions: &[Permission]) -> String {
    UserRepository::new(database.clone())
        .insert("user-1", "johan", permissions.iter().copied().collect())
        .await
        .expect("insert user");
    let token = Token::generate();
    TokenRepository::new(database.clone()).insert("token-1", "user-1", "test", &token).await.expect("insert token");
    format!("Bearer {}", token.as_str())
}

pub(super) async fn body_json(response: Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

/// Writes a preset row directly, with a chosen id
pub(super) async fn insert_preset_row(database: &Database, id: &str, name: &str, value: &str) {
    let (id, name, value) = (id.to_string(), name.to_string(), value.to_string());
    database
        .call(move |conn| {
            conn.execute(
                "INSERT INTO presets (id, revision, name, value, created_at) VALUES (?1, 0, ?2, ?3, ?4)",
                params![id, name, value, Utc::now().to_rfc3339()],
            )
            .map_err(DatabaseError::from)
        })
        .await
        .expect("insert preset row");
}

/// Writes a preset's revision directly, the repository only ever increments it by one
pub(super) async fn set_preset_revision(database: &Database, id: &str, revision: i64) {
    let id = id.to_string();
    database
        .call(move |conn| {
            conn.execute("UPDATE presets SET revision = ?2 WHERE id = ?1", params![id, revision])
                .map_err(DatabaseError::from)
        })
        .await
        .expect("set preset revision");
}

/// An integration that only reports its identity and status, e.g. for the health and integrations endpoints
pub(super) fn stub_integration(
    id: &'static str,
    name: &'static str,
    status: IntegrationStatus,
) -> Arc<dyn Integration> {
    Arc::new(StubIntegration { id, name, status })
}

#[derive(Debug)]
struct StubIntegration {
    id: &'static str,
    name: &'static str,
    status: IntegrationStatus,
}

#[async_trait]
impl Integration for StubIntegration {
    fn id(&self) -> &'static str {
        self.id
    }

    fn name(&self) -> &'static str {
        self.name
    }

    fn enabled(&self) -> bool {
        true
    }

    async fn discover(&self) -> Result<Discovery, IntegrationError> {
        unimplemented!()
    }

    async fn observe(&self, _tx: mpsc::Sender<Event>) -> Result<(), IntegrationError> {
        unimplemented!()
    }

    fn controller(&self) -> Arc<dyn Controller> {
        Arc::new(StubController)
    }

    fn status(&self) -> IntegrationStatus {
        self.status
    }
}

#[derive(Debug)]
struct StubController;

#[async_trait]
impl Controller for StubController {
    async fn execute(&self, _dispatch_id: DispatchId, _command: Command) -> Result<(), Vec<CommandFailure>> {
        Ok(())
    }
}
