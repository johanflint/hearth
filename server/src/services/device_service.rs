use super::natural_order::natural_cmp;
use crate::claim_registry::{ClaimOrigin, ClaimRegistry};
use crate::dispatch::dispatch;
use crate::domain::property::ValueKind;
use crate::domain::{Command, CommandFailure, Device, User, Value, controller_registry};
use crate::event_log::{EventLogSender, Origins};
use crate::flow_engine::property_command::ResolvedPropertyCommand;
use crate::store::{DeviceUpdate, GatewayMap, StoreSnapshot};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use tokio::sync::{broadcast, watch};

type PropertyId = String;

#[derive(Debug)]
pub struct DeviceService {
    snapshot_rx: watch::Receiver<StoreSnapshot>,
    updates_rx: broadcast::Receiver<DeviceUpdate>,
    claim_registry: Arc<ClaimRegistry>,
    event_log: EventLogSender,
}

impl DeviceService {
    pub fn new(
        snapshot_rx: watch::Receiver<StoreSnapshot>,
        updates_rx: broadcast::Receiver<DeviceUpdate>,
        claim_registry: Arc<ClaimRegistry>,
        event_log: EventLogSender,
    ) -> Self {
        DeviceService { snapshot_rx, updates_rx, claim_registry, event_log }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<DeviceUpdate> {
        self.updates_rx.resubscribe()
    }

    pub fn list(&self) -> Vec<Arc<Device>> {
        let device_map = self.snapshot_rx.borrow().devices.clone();
        let mut devices: Vec<_> = device_map.values().cloned().collect();
        devices.sort_by(|a, b| natural_cmp(&a.name, &b.name).then_with(|| a.id.cmp(&b.id)));
        devices
    }

    pub fn retrieve_device(&self, id: &str) -> Result<Arc<Device>, RetrieveDeviceError> {
        self.snapshot_rx.borrow().devices.get(id).cloned().ok_or(RetrieveDeviceError::NotFound)
    }

    pub fn gateways(&self) -> Arc<GatewayMap> {
        self.snapshot_rx.borrow().gateways.clone()
    }

    pub async fn control_device(
        &self,
        user: &User,
        id: &str,
        properties: HashMap<PropertyId, Value>,
        transition: Option<Duration>,
    ) -> Result<(), ControlDeviceError> {
        let device = self.snapshot_rx.borrow().devices.get(id).cloned().ok_or(ControlDeviceError::NotFound)?;
        if properties.is_empty() {
            return Ok(());
        }
        Self::validate_properties(&device, &properties)?;

        let Some(controller) = device.controller_id.and_then(controller_registry::get) else {
            return Err(ControlDeviceError::MissingIntegration);
        };

        // A user overrides flows, just like a physical switch. The claim stays when the integration fails:
        // the user meant to take over, and flows shouldn't step in because the command didn't land
        self.claim_registry.claim(&device, ClaimOrigin::External).map_err(|_| ControlDeviceError::NotClaimable)?;

        let origins = Origins::from([(device.id.clone(), properties.keys().map(|id| (id.clone(), vec![])).collect())]);
        let properties =
            properties.into_iter().map(|(id, value)| (id, ResolvedPropertyCommand { value, transition })).collect();
        let command = Command::ControlDevice { device, property: Arc::new(properties) };
        dispatch(&controller, command, origins, Some(user.id.clone()), &self.event_log)
            .await
            .map_err(ControlDeviceError::Failed)
    }

    fn validate_properties(device: &Device, properties: &HashMap<PropertyId, Value>) -> Result<(), ControlDeviceError> {
        for (property_id, value) in properties {
            let Some(property) = device.properties.get(property_id) else {
                return Err(ControlDeviceError::UnknownProperty(property_id.clone()));
            };
            if property.readonly() {
                return Err(ControlDeviceError::ReadonlyProperty(property_id.clone()));
            }
            let (expected, actual) = (property.value_kind(), value.kind());
            if expected != actual {
                return Err(ControlDeviceError::InvalidValue { property_id: property_id.clone(), expected, actual });
            }
        }
        Ok(())
    }
}

#[derive(Debug, Error)]
pub enum RetrieveDeviceError {
    #[error("device not found")]
    NotFound,
}

#[derive(Debug, Error)]
pub enum ControlDeviceError {
    #[error("device not found")]
    NotFound,
    #[error("device has no property '{0}'")]
    UnknownProperty(PropertyId),
    #[error("property '{0}' is readonly")]
    ReadonlyProperty(PropertyId),
    #[error("property '{property_id}' expects a {expected} value, not a {actual} value")]
    InvalidValue { property_id: PropertyId, expected: ValueKind, actual: ValueKind },
    #[error("device cannot be claimed")]
    NotClaimable,
    #[error("device is not tied to an integration")]
    MissingIntegration,
    #[error("integration failed to control the device")]
    Failed(Vec<CommandFailure>),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::property::{BooleanProperty, PropertyType};
    use crate::domain::{Controller, DispatchId, FailureReason, Gateway, Number};
    use crate::event_log::EventLogMessage;
    use crate::test_support::{DeviceBuilder, user};
    use async_trait::async_trait;
    use rstest::rstest;
    use std::collections::{BTreeMap, HashMap};
    use std::sync::Mutex;
    use tokio::sync::{mpsc, watch};

    fn device(id: &str, name: &str) -> Arc<Device> {
        Arc::new(Device { name: name.to_string(), ..DeviceBuilder::new(id).build() })
    }

    fn snapshot(devices: Vec<Arc<Device>>) -> StoreSnapshot {
        let devices: HashMap<_, _> = devices.into_iter().map(|device| (device.id.clone(), device)).collect();
        StoreSnapshot { devices: Arc::new(devices), ..Default::default() }
    }

    fn ids(devices: &[Arc<Device>]) -> Vec<&str> {
        devices.iter().map(|device| device.id.as_str()).collect()
    }

    /// A service without device updates, for the tests that only read the snapshot
    fn device_service(snapshot_rx: watch::Receiver<StoreSnapshot>) -> DeviceService {
        device_service_with_updates(snapshot_rx, broadcast::channel(1).1)
    }

    #[test]
    fn list_returns_nothing_for_an_empty_snapshot() {
        let (_tx, rx) = watch::channel(StoreSnapshot::default());

        assert!(device_service(rx).list().is_empty());
    }

    #[test]
    fn list_orders_the_devices_by_name_instead_of_id() {
        let (_tx, rx) =
            watch::channel(snapshot(vec![device("1", "Remote"), device("2", "Ceiling"), device("3", "Lamp")]));

        let devices = device_service(rx).list();

        assert_eq!(ids(&devices), vec!["2", "3", "1"]);
    }

    #[test]
    fn list_orders_devices_with_the_same_name_by_id() {
        let (_tx, rx) = watch::channel(snapshot(vec![device("c", "Lamp"), device("a", "Lamp"), device("b", "Lamp")]));

        let devices = device_service(rx).list();

        assert_eq!(ids(&devices), vec!["a", "b", "c"]);
    }

    #[test]
    fn list_orders_the_names_naturally_ignoring_case() {
        let (_tx, rx) = watch::channel(snapshot(vec![
            device("1", "Lamp 10"),
            device("2", "lamp 2"),
            device("3", "Ceiling"),
            device("4", "bureau"),
        ]));

        let devices = device_service(rx).list();

        assert_eq!(ids(&devices), vec!["4", "3", "2", "1"]);
    }

    #[test]
    fn list_follows_the_latest_snapshot() {
        let (tx, rx) = watch::channel(snapshot(vec![device("1", "Lamp")]));
        let service = device_service(rx);

        tx.send(snapshot(vec![device("1", "Lamp"), device("2", "Ceiling")])).unwrap();

        assert_eq!(ids(&service.list()), vec!["2", "1"]);
    }

    #[test]
    fn retrieve_device_returns_the_device_with_the_id() {
        let (_tx, rx) = watch::channel(snapshot(vec![device("1", "Lamp"), device("2", "Ceiling")]));

        let found = device_service(rx).retrieve_device("2").unwrap();

        assert_eq!(found.name, "Ceiling");
    }

    #[test]
    fn retrieve_device_returns_not_found_for_an_unknown_id() {
        let (_tx, rx) = watch::channel(snapshot(vec![device("1", "Lamp")]));

        let result = device_service(rx).retrieve_device("unknown");

        assert!(matches!(result, Err(RetrieveDeviceError::NotFound)));
    }

    #[test]
    fn retrieve_device_does_not_match_on_the_name() {
        let (_tx, rx) = watch::channel(snapshot(vec![device("1", "Lamp")]));

        let result = device_service(rx).retrieve_device("Lamp");

        assert!(matches!(result, Err(RetrieveDeviceError::NotFound)));
    }

    #[test]
    fn retrieve_device_follows_the_latest_snapshot() {
        let (tx, rx) = watch::channel(snapshot(vec![device("1", "Lamp")]));
        let service = device_service(rx);

        tx.send(snapshot(vec![device("1", "Lamp"), device("2", "Ceiling")])).unwrap();

        assert!(service.retrieve_device("2").is_ok());
    }

    fn snapshot_with_gateways(gateways: Vec<(&'static str, Vec<&str>)>) -> StoreSnapshot {
        let gateways = gateways
            .into_iter()
            .map(|(integration_id, ids)| (integration_id, ids.into_iter().map(|id| Arc::new(gateway(id))).collect()))
            .collect::<HashMap<_, _>>();
        StoreSnapshot { gateways: Arc::new(gateways), ..Default::default() }
    }

    fn gateway(id: &str) -> Gateway {
        Gateway {
            id: id.to_string(),
            name: "Hue Bridge".to_string(),
            manufacturer: "Signify Netherlands B.V.".to_string(),
            model_id: "BSB002".to_string(),
            product_name: "Hue Bridge".to_string(),
            software_version: None,
            address: None,
        }
    }

    fn gateway_ids(gateways: &GatewayMap, integration_id: &str) -> Vec<String> {
        gateways[integration_id].iter().map(|gateway| gateway.id.clone()).collect()
    }

    #[test]
    fn gateways_returns_nothing_for_an_empty_snapshot() {
        let (_tx, rx) = watch::channel(StoreSnapshot::default());

        assert!(device_service(rx).gateways().is_empty());
    }

    #[test]
    fn gateways_returns_the_gateways_per_integration() {
        let (_tx, rx) = watch::channel(snapshot_with_gateways(vec![("hue", vec!["bridge"]), ("shelly", vec![])]));

        let gateways = device_service(rx).gateways();

        assert_eq!(gateway_ids(&gateways, "hue"), vec!["bridge"]);
        assert!(gateway_ids(&gateways, "shelly").is_empty());
    }

    #[test]
    fn gateways_follows_the_latest_snapshot() {
        let (tx, rx) = watch::channel(StoreSnapshot::default());
        let service = device_service(rx);

        tx.send(snapshot_with_gateways(vec![("hue", vec!["bridge"])])).unwrap();

        assert_eq!(gateway_ids(&service.gateways(), "hue"), vec!["bridge"]);
    }

    #[test]
    fn subscribe_receives_the_updates_sent_after_subscribing() {
        let (_snapshot_tx, snapshot_rx) = watch::channel(StoreSnapshot::default());
        let (updates_tx, updates_rx) = broadcast::channel(8);
        let service = device_service_with_updates(snapshot_rx, updates_rx);

        let mut subscription = service.subscribe();
        updates_tx.send(DeviceUpdate::SnapshotChanged).unwrap();

        assert!(matches!(subscription.try_recv(), Ok(DeviceUpdate::SnapshotChanged)));
    }

    #[test]
    fn subscribe_skips_the_updates_sent_before_subscribing() {
        let (_snapshot_tx, snapshot_rx) = watch::channel(StoreSnapshot::default());
        let (updates_tx, updates_rx) = broadcast::channel(8);
        let service = device_service_with_updates(snapshot_rx, updates_rx);

        updates_tx.send(DeviceUpdate::SnapshotChanged).unwrap();
        let mut subscription = service.subscribe();

        assert!(matches!(subscription.try_recv(), Err(broadcast::error::TryRecvError::Empty)));
    }

    #[test]
    fn every_subscriber_receives_every_update() {
        let (_snapshot_tx, snapshot_rx) = watch::channel(StoreSnapshot::default());
        let (updates_tx, updates_rx) = broadcast::channel(8);
        let service = device_service_with_updates(snapshot_rx, updates_rx);

        let mut first = service.subscribe();
        let mut second = service.subscribe();
        updates_tx.send(DeviceUpdate::SnapshotChanged).unwrap();

        assert!(matches!(first.try_recv(), Ok(DeviceUpdate::SnapshotChanged)));
        assert!(matches!(second.try_recv(), Ok(DeviceUpdate::SnapshotChanged)));
    }

    // The controller registry is global, so these tests use controller ids that no other test uses
    const STUB_CONTROLLER_ID: &str = "device_service_stub";
    const FAILING_CONTROLLER_ID: &str = "device_service_failing";
    const RECORDING_CONTROLLER_ID: &str = "device_service_recording";
    const TRANSITION_RECORDING_CONTROLLER_ID: &str = "device_service_transition_recording";

    /// A service with the device in the store, plus the claims and event log behind it to inspect them
    struct ControlFixture {
        service: DeviceService,
        claim_registry: Arc<ClaimRegistry>,
        event_log_rx: mpsc::Receiver<EventLogMessage>,
    }

    fn control_fixture(device: Device) -> ControlFixture {
        controller_registry::register_controller(STUB_CONTROLLER_ID, Arc::new(StubController));
        controller_registry::register_controller(FAILING_CONTROLLER_ID, Arc::new(FailingController));

        let (_tx, rx) = watch::channel(snapshot(vec![Arc::new(device)]));
        let claim_registry = Arc::new(ClaimRegistry::default());
        let (event_log, event_log_rx) = mpsc::channel(8);
        let service = DeviceService::new(rx, broadcast::channel(1).1, Arc::clone(&claim_registry), event_log);
        ControlFixture { service, claim_registry, event_log_rx }
    }

    /// A lamp with a writable `on` and a readonly `reachable` property
    fn lamp(controller_id: Option<&'static str>) -> Device {
        let on = BooleanProperty::new("on".to_string(), PropertyType::On, false, None, false);
        let reachable = BooleanProperty::new("reachable".to_string(), PropertyType::On, true, None, true);
        let mut lamp = DeviceBuilder::new("lamp").with_properties(vec![Box::new(on), Box::new(reachable)]).build();
        lamp.controller_id = controller_id;
        lamp
    }

    fn turn_on() -> HashMap<PropertyId, Value> {
        HashMap::from([("on".to_string(), Value::Boolean(true))])
    }

    #[tokio::test]
    async fn control_device_sends_the_properties_to_the_controller_of_the_device() {
        let controller = Arc::new(RecordingController::default());
        controller_registry::register_controller(RECORDING_CONTROLLER_ID, controller.clone());
        let fixture = control_fixture(lamp(Some(RECORDING_CONTROLLER_ID)));

        fixture.service.control_device(&user(), "lamp", turn_on(), None).await.unwrap();

        let commands = controller.commands.lock().unwrap();
        let [Command::ControlDevice { device, property }] = commands.as_slice() else {
            panic!("expected one device command")
        };
        assert_eq!(device.id, "lamp");
        assert_eq!(
            **property,
            HashMap::from([(
                "on".to_string(),
                ResolvedPropertyCommand { value: Value::Boolean(true), transition: None }
            )])
        );
    }

    #[tokio::test]
    async fn control_device_sends_the_transition_with_the_properties() {
        let controller = Arc::new(RecordingController::default());
        controller_registry::register_controller(TRANSITION_RECORDING_CONTROLLER_ID, controller.clone());
        let fixture = control_fixture(lamp(Some(TRANSITION_RECORDING_CONTROLLER_ID)));
        let transition = Some(Duration::from_secs(2));

        fixture.service.control_device(&user(), "lamp", turn_on(), transition).await.unwrap();

        let commands = controller.commands.lock().unwrap();
        let [Command::ControlDevice { property, .. }] = commands.as_slice() else {
            panic!("expected one device command")
        };
        assert_eq!(
            **property,
            HashMap::from([("on".to_string(), ResolvedPropertyCommand { value: Value::Boolean(true), transition })])
        );
    }

    #[tokio::test]
    async fn control_device_claims_the_device_like_a_physical_switch() {
        let fixture = control_fixture(lamp(Some(STUB_CONTROLLER_ID)));

        fixture.service.control_device(&user(), "lamp", turn_on(), None).await.unwrap();

        assert_eq!(fixture.claim_registry.claimed_by("lamp").map(|claim| claim.origin), Some(ClaimOrigin::External));
    }

    #[tokio::test]
    async fn control_device_overrides_the_claim_of_a_flow() {
        let fixture = control_fixture(lamp(Some(STUB_CONTROLLER_ID)));
        let flows = ClaimOrigin::Flows(vec!["flow".to_string()]);
        fixture.claim_registry.claim(&lamp(Some(STUB_CONTROLLER_ID)), flows).unwrap();

        fixture.service.control_device(&user(), "lamp", turn_on(), None).await.unwrap();

        assert_eq!(fixture.claim_registry.claimed_by("lamp").map(|claim| claim.origin), Some(ClaimOrigin::External));
    }

    #[tokio::test]
    async fn control_device_sends_the_dispatch_by_the_user_to_the_event_log() {
        let mut fixture = control_fixture(lamp(Some(STUB_CONTROLLER_ID)));

        fixture.service.control_device(&user(), "lamp", turn_on(), None).await.unwrap();

        let Ok(EventLogMessage::Dispatched { origins, user_id, .. }) = fixture.event_log_rx.try_recv() else {
            panic!("expected a dispatch")
        };
        assert_eq!(origins, Origins::from([("lamp".to_string(), BTreeMap::from([("on".to_string(), vec![])]))]));
        assert_eq!(user_id, Some("johan-id".to_string()));
        assert!(fixture.event_log_rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn control_device_returns_the_failures_of_the_controller() {
        let fixture = control_fixture(lamp(Some(FAILING_CONTROLLER_ID)));

        let result = fixture.service.control_device(&user(), "lamp", turn_on(), None).await;

        let Err(ControlDeviceError::Failed(failures)) = result else { panic!("expected the command to fail") };
        let failures: Vec<_> = failures.iter().map(|failure| (failure.device_id.as_str(), failure.reason)).collect();
        assert_eq!(failures, vec![("lamp", FailureReason::Unreachable)]);
    }

    #[tokio::test]
    async fn control_device_neither_claims_nor_dispatches_without_properties() {
        let mut fixture = control_fixture(lamp(Some(STUB_CONTROLLER_ID)));

        let result = fixture.service.control_device(&user(), "lamp", HashMap::new(), None).await;

        assert!(result.is_ok());
        assert_eq!(fixture.claim_registry.claimed_by("lamp"), None);
        assert!(fixture.event_log_rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn control_device_returns_not_found_for_an_unknown_device_without_properties() {
        let fixture = control_fixture(lamp(Some(STUB_CONTROLLER_ID)));

        let result = fixture.service.control_device(&user(), "unknown", HashMap::new(), None).await;

        assert!(matches!(result, Err(ControlDeviceError::NotFound)));
    }

    #[tokio::test]
    async fn control_device_returns_not_found_for_an_unknown_device() {
        let fixture = control_fixture(lamp(Some(STUB_CONTROLLER_ID)));

        let result = fixture.service.control_device(&user(), "unknown", turn_on(), None).await;

        assert!(matches!(result, Err(ControlDeviceError::NotFound)));
    }

    #[tokio::test]
    async fn control_device_rejects_an_unknown_property() {
        let fixture = control_fixture(lamp(Some(STUB_CONTROLLER_ID)));
        let properties = HashMap::from([("brightness".to_string(), Value::Number(Number::PositiveInt(50)))]);

        let result = fixture.service.control_device(&user(), "lamp", properties, None).await;

        assert!(matches!(result, Err(ControlDeviceError::UnknownProperty(id)) if id == "brightness"));
    }

    #[tokio::test]
    async fn control_device_rejects_a_readonly_property() {
        let fixture = control_fixture(lamp(Some(STUB_CONTROLLER_ID)));
        let properties = HashMap::from([("reachable".to_string(), Value::Boolean(false))]);

        let result = fixture.service.control_device(&user(), "lamp", properties, None).await;

        assert!(matches!(result, Err(ControlDeviceError::ReadonlyProperty(id)) if id == "reachable"));
    }

    #[tokio::test]
    async fn control_device_rejects_a_value_of_another_kind_than_the_property() {
        let fixture = control_fixture(lamp(Some(STUB_CONTROLLER_ID)));
        let properties = HashMap::from([("on".to_string(), Value::Number(Number::PositiveInt(1)))]);

        let result = fixture.service.control_device(&user(), "lamp", properties, None).await;

        assert!(matches!(
            result,
            Err(ControlDeviceError::InvalidValue { property_id, expected: ValueKind::Boolean, actual: ValueKind::Number })
                if property_id == "on"
        ));
    }

    #[tokio::test]
    async fn control_device_neither_claims_nor_dispatches_when_a_property_is_rejected() {
        let mut fixture = control_fixture(lamp(Some(STUB_CONTROLLER_ID)));
        let properties =
            HashMap::from([("on".to_string(), Value::Boolean(true)), ("reachable".to_string(), Value::Boolean(false))]);

        let result = fixture.service.control_device(&user(), "lamp", properties, None).await;

        assert!(matches!(result, Err(ControlDeviceError::ReadonlyProperty(_))));
        assert_eq!(fixture.claim_registry.claimed_by("lamp"), None);
        assert!(fixture.event_log_rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn control_device_does_not_dispatch_to_a_device_that_is_not_claimable() {
        let mut fixture = control_fixture(Device { claimable: false, ..lamp(Some(STUB_CONTROLLER_ID)) });

        let result = fixture.service.control_device(&user(), "lamp", turn_on(), None).await;

        assert!(matches!(result, Err(ControlDeviceError::NotClaimable)));
        assert!(fixture.event_log_rx.try_recv().is_err());
    }

    #[rstest]
    #[case::without_a_controller(None)]
    #[case::with_an_unregistered_controller(Some("device_service_unregistered"))]
    #[tokio::test]
    async fn control_device_returns_missing_integration_without_claiming_the_device(
        #[case] controller_id: Option<&'static str>,
    ) {
        let fixture = control_fixture(lamp(controller_id));

        let result = fixture.service.control_device(&user(), "lamp", turn_on(), None).await;

        assert!(matches!(result, Err(ControlDeviceError::MissingIntegration)));
        assert_eq!(fixture.claim_registry.claimed_by("lamp"), None);
    }

    #[derive(Debug)]
    struct StubController;

    #[async_trait]
    impl Controller for StubController {
        async fn execute(&self, _dispatch_id: DispatchId, _command: Command) -> Result<(), Vec<CommandFailure>> {
            Ok(())
        }
    }

    #[derive(Debug)]
    struct FailingController;

    #[async_trait]
    impl Controller for FailingController {
        async fn execute(&self, _dispatch_id: DispatchId, command: Command) -> Result<(), Vec<CommandFailure>> {
            let Command::ControlDevice { device, .. } = command else { return Ok(()) };
            Err(vec![CommandFailure {
                device_id: device.id.clone(),
                reason: FailureReason::Unreachable,
                detail: "timed out".to_string(),
            }])
        }
    }

    #[derive(Debug, Default)]
    struct RecordingController {
        commands: Mutex<Vec<Command>>,
    }

    #[async_trait]
    impl Controller for RecordingController {
        async fn execute(&self, _dispatch_id: DispatchId, command: Command) -> Result<(), Vec<CommandFailure>> {
            self.commands.lock().unwrap().push(command);
            Ok(())
        }
    }

    fn device_service_with_updates(
        snapshot_rx: watch::Receiver<StoreSnapshot>,
        updates_rx: broadcast::Receiver<DeviceUpdate>,
    ) -> DeviceService {
        DeviceService::new(snapshot_rx, updates_rx, Arc::new(ClaimRegistry::default()), mpsc::channel(1).0)
    }
}
