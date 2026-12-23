use super::natural_order::natural_cmp;
use crate::domain::Device;
use crate::store::{DeviceUpdate, GatewayMap, StoreSnapshot};
use std::sync::Arc;
use thiserror::Error;
use tokio::sync::broadcast;
use tokio::sync::watch::Receiver;

#[derive(Debug)]
pub struct DeviceService {
    snapshot_rx: Receiver<StoreSnapshot>,
    updates_rx: broadcast::Receiver<DeviceUpdate>,
}

impl DeviceService {
    pub fn new(snapshot_rx: Receiver<StoreSnapshot>, updates_rx: broadcast::Receiver<DeviceUpdate>) -> Self {
        DeviceService { snapshot_rx, updates_rx }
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
}

#[derive(Debug, Error)]
pub enum RetrieveDeviceError {
    #[error("device not found")]
    NotFound,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Gateway;
    use crate::test_support::DeviceBuilder;
    use std::collections::HashMap;
    use tokio::sync::watch;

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
        DeviceService::new(snapshot_rx, broadcast::channel(1).1)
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
        let service = DeviceService::new(snapshot_rx, updates_rx);

        let mut subscription = service.subscribe();
        updates_tx.send(DeviceUpdate::SnapshotChanged).unwrap();

        assert!(matches!(subscription.try_recv(), Ok(DeviceUpdate::SnapshotChanged)));
    }

    #[test]
    fn subscribe_skips_the_updates_sent_before_subscribing() {
        let (_snapshot_tx, snapshot_rx) = watch::channel(StoreSnapshot::default());
        let (updates_tx, updates_rx) = broadcast::channel(8);
        let service = DeviceService::new(snapshot_rx, updates_rx);

        updates_tx.send(DeviceUpdate::SnapshotChanged).unwrap();
        let mut subscription = service.subscribe();

        assert!(matches!(subscription.try_recv(), Err(broadcast::error::TryRecvError::Empty)));
    }

    #[test]
    fn every_subscriber_receives_every_update() {
        let (_snapshot_tx, snapshot_rx) = watch::channel(StoreSnapshot::default());
        let (updates_tx, updates_rx) = broadcast::channel(8);
        let service = DeviceService::new(snapshot_rx, updates_rx);

        let mut first = service.subscribe();
        let mut second = service.subscribe();
        updates_tx.send(DeviceUpdate::SnapshotChanged).unwrap();

        assert!(matches!(first.try_recv(), Ok(DeviceUpdate::SnapshotChanged)));
        assert!(matches!(second.try_recv(), Ok(DeviceUpdate::SnapshotChanged)));
    }
}
