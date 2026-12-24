use crate::api::ApiState;
use crate::api::devices::device_view::DeviceView;
use crate::api::devices::property_view::PropertyView;
use crate::api::gateway_view::GatewayView;
use crate::claim_registry::ClaimRegistry;
use crate::domain::Device;
use crate::services::DeviceService;
use crate::store::{DeviceUpdate, PropertyChange};
use axum::extract::State;
use axum::response::Sse;
use axum::response::sse::{Event, KeepAlive};
use chrono::{DateTime, Utc};
use futures::{Stream, StreamExt, stream};
use serde::Serialize;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::wrappers::errors::BroadcastStreamRecvError;

const SNAPSHOT_EVENT_NAME: &str = "snapshot";
const PROPERTY_CHANGED_EVENT_NAME: &str = "propertyChanged";

pub(super) async fn device_events(
    State(state): State<ApiState>,
) -> Sse<impl Stream<Item = Result<Event, axum::Error>>> {
    let device_service = state.device_service;
    let claim_registry = state.claim_registry;
    // Subscribe before reading the devices, so a change in between is sent twice instead of never
    let rx = device_service.subscribe();
    let snapshot = snapshot_event(&device_service, &claim_registry);

    let updates = BroadcastStream::new(rx).map(move |update| match update {
        Ok(update) => update_event(&device_service, &claim_registry, update),
        Err(BroadcastStreamRecvError::Lagged(_)) => snapshot_event(&device_service, &claim_registry),
    });

    Sse::new(stream::once(async move { snapshot }).chain(updates)).keep_alive(KeepAlive::default())
}

fn snapshot_event(device_service: &DeviceService, claim_registry: &ClaimRegistry) -> Result<Event, axum::Error> {
    let devices = device_service
        .list()
        .into_iter()
        .map(|device| {
            let claim = claim_registry.claimed_by(&device.id);
            DeviceView::new(device, claim)
        })
        .collect();
    let gateways = snapshot_gateways(device_service);
    Event::default().event(SNAPSHOT_EVENT_NAME).json_data(SnapshotView { devices, gateways })
}

fn snapshot_gateways(device_service: &DeviceService) -> Vec<SnapshotGatewayView> {
    let gateways = device_service.gateways();
    let mut gateways: Vec<_> = gateways
        .iter()
        .flat_map(|(integration_id, gateways)| gateways.iter().map(move |gateway| (*integration_id, gateway)))
        .collect();
    // The map has no order, and the snapshot must not change without a change in the store
    gateways.sort_by(|(a_integration, a), (b_integration, b)| (a_integration, &a.id).cmp(&(b_integration, &b.id)));
    gateways
        .into_iter()
        .map(|(integration_id, gateway)| SnapshotGatewayView { integration_id, gateway: gateway.as_ref().into() })
        .collect()
}

fn update_event(
    device_service: &DeviceService,
    claim_registry: &ClaimRegistry,
    update: DeviceUpdate,
) -> Result<Event, axum::Error> {
    match update {
        DeviceUpdate::PropertyChanged { device, changed } => {
            property_changed_event(device_service, claim_registry, &device, changed)
        }
        DeviceUpdate::SnapshotChanged => snapshot_event(device_service, claim_registry),
    }
}

fn property_changed_event(
    device_service: &DeviceService,
    claim_registry: &ClaimRegistry,
    device: &Device,
    changed: PropertyChange,
) -> Result<Event, axum::Error> {
    let property = device.properties.get(&changed.property_id);
    let Some(property) = property else {
        // Can't happen, the store only reports changes to existing properties
        return snapshot_event(device_service, claim_registry);
    };

    let view = PropertyChangedView {
        device_id: changed.device_id,
        property_id: changed.property_id,
        property: PropertyView::from(property.as_ref()),
        last_seen: device.last_seen,
    };

    Event::default().event(PROPERTY_CHANGED_EVENT_NAME).json_data(view)
}

#[derive(Debug, Serialize)]
struct SnapshotView {
    devices: Vec<DeviceView>,
    gateways: Vec<SnapshotGatewayView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotGatewayView {
    integration_id: &'static str,
    #[serde(flatten)]
    gateway: GatewayView,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PropertyChangedView {
    device_id: String,
    property_id: String,
    property: PropertyView,
    last_seen: Option<DateTime<Utc>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::devices::router;
    use crate::api::devices::test_support::{device, snapshot_with_devices};
    use crate::api::test_support::{body_json, create_state_with_snapshot};
    use crate::claim_registry::ClaimOrigin;
    use crate::domain::{Device, Gateway, InitiatedBy};
    use crate::store::StoreSnapshot;
    use crate::test_support::DeviceBuilder;
    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use axum::response::Response;
    use chrono::TimeZone;
    use http_body_util::BodyExt;
    use serde_json::{Value, json};
    use std::collections::HashMap;
    use std::sync::Arc;
    use std::time::Duration;
    use tokio::sync::{broadcast, watch};
    use tokio::time::{Instant, timeout};
    use tower::ServiceExt;

    struct Fixture {
        state: ApiState,
        snapshot_tx: watch::Sender<StoreSnapshot>,
        updates_tx: broadcast::Sender<DeviceUpdate>,
    }

    /// The API state with the devices in the store, and control over the updates its clients receive
    fn fixture(devices: Vec<Device>) -> Fixture {
        fixture_with_snapshot(snapshot_with_devices(devices), 8)
    }

    fn fixture_with_snapshot(snapshot: StoreSnapshot, capacity: usize) -> Fixture {
        let (snapshot_tx, snapshot_rx) = watch::channel(snapshot.clone());
        let (updates_tx, updates_rx) = broadcast::channel(capacity);
        let mut state = create_state_with_snapshot(snapshot);
        state.device_service = Arc::new(DeviceService::new(snapshot_rx, updates_rx));
        Fixture { state, snapshot_tx, updates_tx }
    }

    async fn call_device_events(state: ApiState) -> Response {
        let request = Request::builder().method("GET").uri("/api/devices/events").body(Body::empty()).unwrap();

        router().with_state(state).oneshot(request).await.unwrap()
    }

    async fn next_frame(body: &mut Body) -> Option<String> {
        let frame = timeout(Duration::from_secs(1), body.frame()).await.expect("expected a frame within a second")?;
        Some(String::from_utf8(frame.unwrap().into_data().unwrap().to_vec()).unwrap())
    }

    /// The name and data of the next event
    async fn next_event(body: &mut Body) -> (String, Value) {
        let text = next_frame(body).await.expect("expected the stream to be open");
        let name = text.lines().find_map(|line| line.strip_prefix("event: ")).expect("expected an event name");
        let data = text.lines().find_map(|line| line.strip_prefix("data: ")).expect("expected event data");
        (name.to_string(), serde_json::from_str(data).unwrap())
    }

    fn lamp(on: bool) -> Device {
        DeviceBuilder::new("lamp").with_boolean_property("on", on).build()
    }

    fn gateway(id: &str) -> Gateway {
        Gateway {
            id: id.to_string(),
            name: "Hue Bridge".to_string(),
            manufacturer: "Signify Netherlands B.V.".to_string(),
            model_id: "BSB002".to_string(),
            product_name: "Hue Bridge".to_string(),
            software_version: Some("1.68.1968096020".to_string()),
            address: Some("192.168.1.150".to_string()),
        }
    }

    fn snapshot_with_gateways(gateways: Vec<(&'static str, Vec<Gateway>)>) -> StoreSnapshot {
        let gateways = gateways
            .into_iter()
            .map(|(integration_id, gateways)| (integration_id, gateways.into_iter().map(Arc::new).collect()))
            .collect::<HashMap<_, _>>();
        StoreSnapshot { gateways: Arc::new(gateways), ..Default::default() }
    }

    fn property_changed(device: Device, property_id: &str) -> DeviceUpdate {
        DeviceUpdate::PropertyChanged {
            changed: PropertyChange {
                device_id: device.id.clone(),
                property_id: property_id.to_string(),
                initiated_by: InitiatedBy::External,
            },
            device: Arc::new(device),
        }
    }

    #[tokio::test]
    async fn device_events_responds_with_an_event_stream() {
        let response = call_device_events(fixture(vec![]).state).await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "text/event-stream");
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-cache");
    }

    #[tokio::test]
    async fn device_events_starts_with_an_empty_snapshot_without_devices() {
        let mut body = call_device_events(fixture(vec![]).state).await.into_body();

        assert_eq!(next_event(&mut body).await, ("snapshot".to_string(), json!({ "devices": [], "gateways": [] })));
    }

    #[tokio::test]
    async fn device_events_starts_with_a_snapshot_with_the_devices_like_the_device_list() {
        let fixture = fixture(vec![device("2", "Lamp"), device("1", "Ceiling"), lamp(true)]);
        let list_request = Request::builder().method("GET").uri("/api/devices").body(Body::empty()).unwrap();
        let list = body_json(router().with_state(fixture.state.clone()).oneshot(list_request).await.unwrap()).await;

        let mut body = call_device_events(fixture.state).await.into_body();

        assert_eq!(next_event(&mut body).await.1["devices"], list["devices"]);
    }

    #[tokio::test]
    async fn device_events_starts_with_a_snapshot_with_the_claims_of_the_devices() {
        let lamp = device("lamp", "Lamp");
        let fixture = fixture(vec![lamp.clone()]);
        fixture.state.claim_registry.claim(&lamp, ClaimOrigin::External).unwrap();
        let claimed_at = fixture.state.claim_registry.claimed_by("lamp").unwrap().claimed_at;

        let mut body = call_device_events(fixture.state).await.into_body();

        assert_eq!(
            next_event(&mut body).await.1["devices"][0]["claim"],
            json!({ "origin": { "type": "external" }, "claimedAt": claimed_at })
        );
    }

    #[tokio::test]
    async fn device_events_starts_with_a_snapshot_with_the_gateways_and_their_integration() {
        let fixture = fixture_with_snapshot(snapshot_with_gateways(vec![("hue", vec![gateway("bridge")])]), 8);

        let mut body = call_device_events(fixture.state).await.into_body();

        assert_eq!(
            next_event(&mut body).await.1["gateways"],
            json!([{
                "integrationId": "hue",
                "id": "bridge",
                "name": "Hue Bridge",
                "manufacturer": "Signify Netherlands B.V.",
                "modelId": "BSB002",
                "productName": "Hue Bridge",
                "softwareVersion": "1.68.1968096020",
                "address": "192.168.1.150"
            }])
        );
    }

    #[tokio::test]
    async fn device_events_sorts_the_gateways_by_integration_and_id() {
        let snapshot = snapshot_with_gateways(vec![
            ("shelly", vec![gateway("a")]),
            ("hue", vec![gateway("c"), gateway("b")]),
            ("other", vec![]),
        ]);
        let fixture = fixture_with_snapshot(snapshot, 8);

        let mut body = call_device_events(fixture.state).await.into_body();

        let gateways = next_event(&mut body).await.1["gateways"].clone();
        let ids: Vec<_> =
            gateways.as_array().unwrap().iter().map(|g| (g["integrationId"].clone(), g["id"].clone())).collect();
        assert_eq!(ids, vec![(json!("hue"), json!("b")), (json!("hue"), json!("c")), (json!("shelly"), json!("a"))]);
    }

    #[tokio::test]
    async fn device_events_sends_the_changed_property() {
        let fixture = fixture(vec![lamp(false)]);
        let mut body = call_device_events(fixture.state).await.into_body();
        next_event(&mut body).await;

        fixture.updates_tx.send(property_changed(lamp(true), "on")).unwrap();

        assert_eq!(
            next_event(&mut body).await,
            (
                "propertyChanged".to_string(),
                json!({
                    "deviceId": "lamp",
                    "propertyId": "on",
                    "property": { "name": "on", "propertyType": "on", "readonly": false, "changedAt": null, "kind": "boolean", "value": true },
                    "lastSeen": null
                })
            )
        );
    }

    #[tokio::test]
    async fn device_events_sends_the_value_of_the_update_instead_of_the_latest_value() {
        // Clients receive every intermediate value, in order
        let fixture = fixture(vec![lamp(false)]);
        let mut body = call_device_events(fixture.state).await.into_body();
        next_event(&mut body).await;

        fixture.updates_tx.send(property_changed(lamp(true), "on")).unwrap();
        fixture.updates_tx.send(property_changed(lamp(false), "on")).unwrap();

        assert_eq!(next_event(&mut body).await.1["property"]["value"], true);
        assert_eq!(next_event(&mut body).await.1["property"]["value"], false);
    }

    #[tokio::test]
    async fn device_events_sends_when_the_device_of_the_update_was_last_seen() {
        let fixture = fixture(vec![lamp(false)]);
        let mut body = call_device_events(fixture.state).await.into_body();
        next_event(&mut body).await;

        let seen_at = |hour| Utc.with_ymd_and_hms(2026, 12, 7, hour, 0, 0).unwrap();
        let seen_lamp = |on, hour| Device { last_seen: Some(seen_at(hour)), ..lamp(on) };
        fixture.updates_tx.send(property_changed(seen_lamp(true, 21), "on")).unwrap();
        fixture.updates_tx.send(property_changed(seen_lamp(false, 22), "on")).unwrap();

        assert_eq!(next_event(&mut body).await.1["lastSeen"], "2026-12-07T21:00:00Z");
        assert_eq!(next_event(&mut body).await.1["lastSeen"], "2026-12-07T22:00:00Z");
    }

    #[tokio::test]
    async fn device_events_sends_a_snapshot_when_devices_are_discovered() {
        let fixture = fixture(vec![device("1", "Ceiling")]);
        let mut body = call_device_events(fixture.state).await.into_body();
        next_event(&mut body).await;

        fixture.snapshot_tx.send(snapshot_with_devices(vec![device("1", "Ceiling"), device("2", "Lamp")])).unwrap();
        fixture.updates_tx.send(DeviceUpdate::SnapshotChanged).unwrap();

        let (name, data) = next_event(&mut body).await;
        assert_eq!(name, "snapshot");
        assert_eq!(data["devices"][0]["id"], "1");
        assert_eq!(data["devices"][1]["id"], "2");
    }

    #[tokio::test]
    async fn device_events_sends_a_snapshot_with_the_gateways_when_they_are_discovered() {
        let fixture = fixture(vec![]);
        let mut body = call_device_events(fixture.state).await.into_body();
        next_event(&mut body).await;

        fixture.snapshot_tx.send(snapshot_with_gateways(vec![("hue", vec![gateway("bridge")])])).unwrap();
        fixture.updates_tx.send(DeviceUpdate::SnapshotChanged).unwrap();

        let (name, data) = next_event(&mut body).await;
        assert_eq!(name, "snapshot");
        assert_eq!(data["gateways"][0]["id"], "bridge");
    }

    #[tokio::test]
    async fn device_events_sends_a_snapshot_when_the_changed_property_is_unknown() {
        let fixture = fixture(vec![lamp(false)]);
        let mut body = call_device_events(fixture.state).await.into_body();
        next_event(&mut body).await;

        fixture.updates_tx.send(property_changed(lamp(true), "unknown")).unwrap();

        let (name, data) = next_event(&mut body).await;
        assert_eq!(name, "snapshot");
        assert_eq!(data["devices"][0]["id"], "lamp");
    }

    #[tokio::test]
    async fn device_events_sends_a_snapshot_when_the_client_missed_updates() {
        let fixture = fixture_with_snapshot(snapshot_with_devices(vec![lamp(false)]), 1);
        let mut body = call_device_events(fixture.state).await.into_body();
        next_event(&mut body).await;

        // The second update pushes the first out of the full channel before the client reads it
        fixture.updates_tx.send(property_changed(lamp(true), "on")).unwrap();
        fixture.updates_tx.send(property_changed(lamp(false), "on")).unwrap();

        assert_eq!(next_event(&mut body).await.0, "snapshot");
        assert_eq!(next_event(&mut body).await.0, "propertyChanged");
    }

    #[tokio::test]
    async fn device_events_ends_when_the_store_stops() {
        let Fixture { state, updates_tx, .. } = fixture(vec![]);
        let mut body = call_device_events(state).await.into_body();
        next_event(&mut body).await;

        drop(updates_tx);

        assert_eq!(next_frame(&mut body).await, None);
    }

    #[tokio::test(start_paused = true)]
    async fn device_events_sends_a_keep_alive_while_idle() {
        let fixture = fixture(vec![]);
        let mut body = call_device_events(fixture.state).await.into_body();
        body.frame().await.unwrap().unwrap();
        let start = Instant::now();

        // No timeout, the paused clock skips ahead to the keep-alive
        let frame = body.frame().await.unwrap().unwrap().into_data().unwrap();

        assert_eq!(frame, ":\n\n");
        assert_eq!(start.elapsed(), Duration::from_secs(15));
    }
}
