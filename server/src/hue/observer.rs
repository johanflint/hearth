use crate::app_config::AppConfig;
use crate::domain::{DispatchId, Event, InitiatedBy, IntegrationError, IntegrationStatus, SharedStatus};
use crate::hue::corrections::is_unnoticeable_correction;
use crate::hue::discoverer::discover;
use crate::hue::domain::{ChangedProperty, DataType, LightChanged, ServerSentEventPayload, UnknownProperty};
use crate::hue::integration::ID;
use crate::hue::map_connectivity_changed::map_connectivity_changed;
use crate::hue::map_contact_sensors_changed::map_contact_sensors_changed;
use crate::hue::map_device_power_changed::map_device_power_changed;
use crate::hue::map_light_changed::map_light_changed_property;
use crate::hue::map_light_level_changed::map_light_level_changed;
use crate::hue::map_motion_sensors_changed::map_motion_sensors_changed;
use crate::hue::map_remotes_changed::map_remote_changed;
use crate::hue::map_rooms_changed::map_rooms_changed;
use crate::hue::map_tamper_changed::map_tamper_changed;
use crate::hue::map_temperature_changed::map_temperature_changed;
use crate::hue::map_zones_changed::map_zones_changed;
use crate::hue::pending_writes::PendingWrites;
use crate::sse;
use crate::sse::{Config, SseMessage};
use crate::store::StoreSnapshot;
use chrono::Utc;
use reqwest::Client;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tokio::sync::mpsc::{Receiver, Sender};
use tokio::sync::watch::Receiver as WatchReceiver;
use tokio::task;
use tokio::task::JoinError;
use tracing::{debug, info, instrument, trace, warn};

type HueMessage = SseMessage<Vec<ServerSentEventPayload>>;

#[instrument(skip_all)]
pub async fn observe(
    tx: Sender<Event>,
    pending_writes: Arc<PendingWrites>,
    store_rx: WatchReceiver<StoreSnapshot>,
    status: SharedStatus,
    client: &Client,
    config: Arc<AppConfig>,
) -> Result<(), IntegrationError> {
    let sse_config = Config {
        url: config.hue().url().to_owned(),
        retry_ms: config.hue().retry_ms(),
        retry_max_delay: config.hue().retry_max_delay_ms(),
        stale_connection_timeout_ms: config.hue().stale_connection_timeout_ms(),
        send_timeout_ms: config.hue().send_timeout_ms(),
        resume: false, // The Reconciler catches up instead, replayed events would be older than its snapshot
    };
    let buffer_size = config.core().store_buffer_size();
    let client = client.clone();
    let reconciler = Reconciler { client: client.clone(), config };
    let event_processor = EventProcessor { tx, reconciler, pending_writes, store_rx };
    task::spawn(supervise_hue_pipeline(event_processor, client, sse_config, buffer_size, status));

    Ok(())
}

/// Owns the Hue SSE listener and event processor pair for the app's lifetime.
/// If either task ends - gracefully, with an error, or by panicking - the other
/// task is aborted and a fresh channel and task pair is rebuilt.
async fn supervise_hue_pipeline(
    event_processor: EventProcessor,
    client: Client,
    sse_config: Config,
    buffer_size: usize,
    status: SharedStatus,
) {
    loop {
        let (sse_tx, sse_rx) = mpsc::channel::<HueMessage>(buffer_size);

        let mut processor = task::spawn(event_processor.clone().run(sse_rx));
        let mut listener = {
            let cloned_client = client.clone();
            let cloned_sse_config = sse_config.clone();
            let cloned_status = status.clone();
            task::spawn(async move {
                let on_connection_change = |connected| match connected {
                    true => cloned_status.set(IntegrationStatus::Up),
                    false => cloned_status.degrade(),
                };
                if let Err(e) = sse::listen::<Vec<ServerSentEventPayload>>(
                    sse_tx,
                    &cloned_client,
                    &cloned_sse_config,
                    on_connection_change,
                )
                .await
                {
                    warn!("⚠️ SSE listener exited with error: {}", e);
                }
            })
        };

        tokio::select! {
            result = &mut processor => {
                status.set(IntegrationStatus::Down);
                warn!("⚠️ Hue event processor {}. Rebuilding Hue pipeline...", describe(result));
                listener.abort();
            }
            result = &mut listener => {
                status.set(IntegrationStatus::Down);
                warn!("⚠️ Hue SSE listener {}. Rebuilding Hue pipeline...", describe(result));
                processor.abort();
            }
        }

        tokio::time::sleep(Duration::from_secs(1)).await; // Avoid a tight crash loop
    }
}

/// Turns the Hue SSE messages into store events. Cloned for every pipeline rebuild.
#[derive(Clone)]
struct EventProcessor {
    tx: Sender<Event>,
    reconciler: Reconciler,
    pending_writes: Arc<PendingWrites>,
    store_rx: WatchReceiver<StoreSnapshot>,
}

impl EventProcessor {
    async fn run(self, mut sse_rx: Receiver<HueMessage>) {
        while let Some(message) = sse_rx.recv().await {
            let hue_event = match message {
                SseMessage::Connected => {
                    self.reconciler.reconcile(&self.tx).await;
                    continue;
                }
                SseMessage::Event(hue_event) => hue_event,
            };

            if let Some(comment) = &hue_event.comment {
                info!("🔹 {}", comment);
            }
            if let Some(data) = hue_event.data {
                let confirmed_writes = confirm_light_writes(&data, &self.pending_writes);
                for payload in data {
                    let data_type = payload.r#type;
                    for property in payload.data {
                        handle_changed_property(
                            self.tx.clone(),
                            property,
                            data_type.clone(),
                            &confirmed_writes,
                            &self.store_rx,
                        )
                        .await;
                    }
                }
            }
        }
    }
}

// A write's echo spans several changes of a batch, and some changes are side effects that the write didn't ask for, like
// the brightness of a started effect. So any confirmed change claims all changes of its light in the batch.
fn confirm_light_writes(
    data: &[ServerSentEventPayload],
    pending_writes: &PendingWrites,
) -> HashMap<String, DispatchId> {
    let now = Instant::now();
    let mut confirmed_writes = HashMap::new();
    for property in data.iter().flat_map(|payload| &payload.data) {
        if let ChangedProperty::Light(change) = property
            && let Some(dispatch_id) = pending_writes.confirm(change, now)
        {
            confirmed_writes.entry(change.id.clone()).or_insert(dispatch_id);
        }
    }
    confirmed_writes
}

async fn handle_changed_property(
    tx: Sender<Event>,
    property: ChangedProperty,
    data_type: DataType,
    confirmed_writes: &HashMap<String, DispatchId>,
    store_rx: &WatchReceiver<StoreSnapshot>,
) {
    let at = Utc::now();
    match property {
        ChangedProperty::Light(property) => {
            let initiated_by = light_initiated_by(&property, confirmed_writes, store_rx);
            debug!(light_id = property.id, ?initiated_by, "Light changed");
            for event in map_light_changed_property(property, initiated_by, at) {
                tx.send(event).await.unwrap_or_else(|e| {
                    warn!("⚠️ Unable to send changed light event: {}", e);
                });
            }
        }
        ChangedProperty::Motion(property) => {
            for event in map_motion_sensors_changed(property, at) {
                tx.send(event).await.unwrap_or_else(|e| {
                    warn!("⚠️ Unable to send changed motion sensor event: {}", e);
                });
            }
        }
        ChangedProperty::LightLevel(property) => {
            for event in map_light_level_changed(property, at) {
                tx.send(event).await.unwrap_or_else(|e| {
                    warn!("⚠️ Unable to send changed light level event: {}", e);
                });
            }
        }
        ChangedProperty::Button(property) => {
            for event in map_remote_changed(property, at) {
                tx.send(event).await.unwrap_or_else(|e| {
                    warn!("⚠️ Unable to send changed button event: {}", e);
                });
            }
        }
        ChangedProperty::ZigbeeConnectivity(property) => {
            for event in map_connectivity_changed(property, at) {
                tx.send(event).await.unwrap_or_else(|e| {
                    warn!("⚠️ Unable to send changed connectivity event: {}", e);
                });
            }
        }
        ChangedProperty::DevicePower(property) => {
            for event in map_device_power_changed(property, at) {
                tx.send(event).await.unwrap_or_else(|e| {
                    warn!("⚠️ Unable to send changed device power event: {}", e);
                });
            }
        }
        ChangedProperty::Temperature(property) => {
            for event in map_temperature_changed(property, at) {
                tx.send(event).await.unwrap_or_else(|e| {
                    warn!("⚠️ Unable to send changed temperature event: {}", e);
                });
            }
        }
        ChangedProperty::Contact(property) => {
            for event in map_contact_sensors_changed(property, at) {
                tx.send(event).await.unwrap_or_else(|e| {
                    warn!("⚠️ Unable to send change contact sensor event: {}", e);
                });
            }
        }
        ChangedProperty::Tamper(property) => {
            for event in map_tamper_changed(property, at) {
                tx.send(event).await.unwrap_or_else(|e| {
                    warn!("⚠️ Unable to send changed tamper event: {}", e);
                });
            }
        }
        ChangedProperty::Room(property) => {
            let snapshot = store_rx.borrow().clone(); // Cheap: clones the Arcs
            for event in map_rooms_changed(property, data_type, &snapshot) {
                tx.send(event).await.unwrap_or_else(|e| {
                    warn!("⚠️ Unable to send changed room event: {}", e);
                });
            }
        }
        ChangedProperty::Zone(property) => {
            let snapshot = store_rx.borrow().clone(); // Cheap: clones the Arcs
            for event in map_zones_changed(property, data_type, &snapshot) {
                tx.send(event).await.unwrap_or_else(|e| {
                    warn!("⚠️ Unable to send changed zone event: {}", e);
                });
            }
        }
        ChangedProperty::Unknown(UnknownProperty { property_type, value }) => {
            debug!("⚠️ Unknown changed property type '{}'", property_type);
            trace!("   Payload: {}", value);
        }
    }
}

fn light_initiated_by(
    change: &LightChanged,
    confirmed_writes: &HashMap<String, DispatchId>,
    store_rx: &WatchReceiver<StoreSnapshot>,
) -> InitiatedBy {
    if let Some(dispatch_id) = confirmed_writes.get(&change.id) {
        return InitiatedBy::Hearth(*dispatch_id);
    }

    let snapshot = store_rx.borrow().clone(); // Cheap: clones the Arcs
    let device = snapshot.devices.get(&change.owner.rid);
    if device.is_some_and(|device| is_unnoticeable_correction(change, device)) {
        return InitiatedBy::Device;
    }

    InitiatedBy::External
}

fn describe(result: Result<(), JoinError>) -> &'static str {
    match result {
        Ok(()) => "ended gracefully",
        Err(e) if e.is_panic() => "panicked",
        Err(_) => "was cancelled",
    }
}

/// The stream isn't resumed, so the events missed while disconnected are lost and each connection starts by
/// reconciling its devices, groups and zones.
/// Events of the new connection wait in the channel until then.
#[derive(Clone)]
struct Reconciler {
    client: Client,
    config: Arc<AppConfig>,
}

impl Reconciler {
    async fn reconcile(&self, tx: &Sender<Event>) {
        let discovery = match discover(&self.client, &self.config).await {
            Ok(discovery) => discovery,
            Err(e) => {
                warn!("⚠️ Unable to reconcile Hue, changes missed while disconnected stay missed: {e}");
                return;
            }
        };
        if let Err(e) = tx.send(Event::IntegrationReconciled { integration_id: ID, discovery }).await {
            warn!("⚠️ Unable to send the reconciled Hue discovery: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_config::AppConfigBuilder;
    use crate::domain::Device;
    use crate::domain::property::CartesianCoordinate;
    use crate::hue::domain::LightRequest;
    use crate::test_support::DeviceBuilder;
    use serde_json::json;
    use tokio::sync::watch;

    const LIGHT_ID: &str = "light_id";
    const DEVICE_ID: &str = "device_id";

    fn store_rx(device: Device) -> WatchReceiver<StoreSnapshot> {
        let snapshot = StoreSnapshot {
            devices: Arc::new(HashMap::from([(device.id.clone(), Arc::new(device))])),
            ..Default::default()
        };
        watch::channel(snapshot).1
    }

    fn device() -> Device {
        DeviceBuilder::new(DEVICE_ID)
            .with_color_property("color", CartesianCoordinate::new(0.3691, 0.3719), None)
            .build()
    }

    fn color_changed(x: f64, y: f64) -> LightChanged {
        serde_json::from_value(json!({ "id": LIGHT_ID, "owner": { "rid": DEVICE_ID, "rtype": "device" }, "color": { "xy": { "x": x, "y": y } } })).unwrap()
    }

    fn light_payloads(changes: Vec<serde_json::Value>) -> Vec<ServerSentEventPayload> {
        let changes: Vec<_> = changes
            .into_iter()
            .map(|change| {
                let mut value =
                    json!({ "id": LIGHT_ID, "owner": { "rid": DEVICE_ID, "rtype": "device" }, "type": "light" });
                value.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
                value
            })
            .collect();
        serde_json::from_value(
            json!([{ "id": "event_id", "creationtime": "2025-01-01T00:00:00Z", "type": "update", "data": changes }]),
        )
        .unwrap()
    }

    #[test]
    fn confirm_light_writes_claims_the_side_effects_of_a_write_for_its_dispatch() {
        let dispatch_id = DispatchId::new();
        let pending_writes = PendingWrites::default();
        let request = LightRequest::new(None, None, None, None, Some("candle".to_string()), None, None);
        pending_writes.record(dispatch_id, LIGHT_ID, &request, Instant::now());
        // Hue reports the brightness of a started effect before the effect itself
        let data = light_payloads(vec![
            json!({ "dimming": { "brightness": 32.81 } }),
            json!({ "effects_v2": { "status": { "effect": "candle" } } }),
        ]);

        assert_eq!(confirm_light_writes(&data, &pending_writes), HashMap::from([(LIGHT_ID.to_string(), dispatch_id)]));
    }

    #[test]
    fn confirm_light_writes_ignores_a_batch_without_an_echo() {
        let pending_writes = PendingWrites::default();
        let data = light_payloads(vec![json!({ "dimming": { "brightness": 32.81 } })]);

        assert!(confirm_light_writes(&data, &pending_writes).is_empty());
    }

    #[test]
    fn light_initiated_by_recognizes_an_echo_of_a_hearth_write() {
        let dispatch_id = DispatchId::new();
        let confirmed_writes = HashMap::from([(LIGHT_ID.to_string(), dispatch_id)]);

        assert_eq!(
            light_initiated_by(&color_changed(0.5, 0.4), &confirmed_writes, &store_rx(device())),
            InitiatedBy::Hearth(dispatch_id)
        );
    }

    #[test]
    fn light_initiated_by_recognizes_an_unnoticeable_correction_by_the_device() {
        assert_eq!(
            light_initiated_by(&color_changed(0.3669, 0.3706), &HashMap::new(), &store_rx(device())),
            InitiatedBy::Device
        );
    }

    #[test]
    fn light_initiated_by_treats_a_noticeable_change_as_external() {
        assert_eq!(
            light_initiated_by(&color_changed(0.5, 0.4), &HashMap::new(), &store_rx(device())),
            InitiatedBy::External
        );
    }

    #[test]
    fn light_initiated_by_treats_a_change_to_an_unknown_device_as_external() {
        let empty_store_rx = watch::channel(StoreSnapshot::default()).1;

        assert_eq!(
            light_initiated_by(&color_changed(0.3669, 0.3706), &HashMap::new(), &empty_store_rx),
            InitiatedBy::External
        );
    }

    const HUE_RESOURCES: [&str; 12] = [
        "device",
        "light",
        "motion",
        "light_level",
        "temperature",
        "button",
        "contact",
        "tamper",
        "zigbee_connectivity",
        "device_power",
        "room",
        "zone",
    ];

    /// Runs the processor for a single `Connected` and returns the events it sent to the store
    async fn process_connected(hue_url: String) -> Vec<Event> {
        let (sse_tx, sse_rx) = mpsc::channel(1);
        let (tx, mut rx) = mpsc::channel(8);
        let config = Arc::new(AppConfigBuilder::new().hue_url(hue_url).build());
        let event_processor = EventProcessor {
            tx,
            reconciler: Reconciler { client: Client::new(), config },
            pending_writes: Arc::new(PendingWrites::default()),
            store_rx: store_rx(device()),
        };
        sse_tx.send(SseMessage::Connected).await.unwrap();
        drop(sse_tx); // Ends the processor once it handled the message

        event_processor.run(sse_rx).await;

        let mut events = Vec::new();
        while let Ok(event) = rx.try_recv() {
            events.push(event);
        }
        events
    }

    #[tokio::test]
    async fn processor_reconciles_the_integration_when_connected() {
        let mut server = mockito::Server::new_async().await;
        for resource in HUE_RESOURCES {
            let file_name = match resource {
                "device" => "hue_device_response.json".to_string(),
                _ => format!("hue_{resource}_simplified_response.json"),
            };
            server
                .mock("GET", format!("/clip/v2/resource/{resource}").as_str())
                .with_status(200)
                .with_header("content-type", "application/json")
                .with_body(std::fs::read_to_string(format!("tests/resources/{file_name}")).unwrap())
                .create_async()
                .await;
        }

        let events = process_connected(server.url()).await;

        let [Event::IntegrationReconciled { integration_id, discovery }] = events.as_slice() else {
            panic!("expected only the reconciled integration, got {events:?}");
        };
        assert_eq!(*integration_id, ID);
        assert!(!discovery.devices.is_empty(), "expected the discovered devices");
        assert!(!discovery.groups.is_empty(), "expected the discovered groups");
        assert!(!discovery.zones.is_empty(), "expected the discovered zones");
    }

    #[tokio::test]
    async fn processor_sends_nothing_when_the_discovery_fails() {
        let mut server = mockito::Server::new_async().await;
        server.mock("GET", "/clip/v2/resource/device").with_status(500).create_async().await;

        let events = process_connected(server.url()).await;

        assert_eq!(events, vec![]);
    }
}
