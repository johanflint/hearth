use crate::domain::Event;
use crate::shelly::device_address::DeviceAddress;
use crate::shelly::domain::DeviceInfo;
use crate::shelly::fetch::fetch;
use crate::shelly::prober::ProbedDeviceMap;
use crate::store::StoreSnapshot;
use reqwest::Client;
use tokio::sync::mpsc::Sender;
use tokio::sync::watch::Receiver as WatchReceiver;
use tokio::task;
use tracing::debug;

// A firmware update reboots the device, which then reports online again, so that's when the version is checked
pub struct SoftwareVersionChecker {
    client: Client,
    probed_rx: WatchReceiver<ProbedDeviceMap>,
    store_rx: WatchReceiver<StoreSnapshot>,
    tx: Sender<Event>,
}

impl SoftwareVersionChecker {
    pub fn new(
        client: &Client,
        probed_rx: WatchReceiver<ProbedDeviceMap>,
        store_rx: WatchReceiver<StoreSnapshot>,
        tx: Sender<Event>,
    ) -> Self {
        Self { client: client.clone(), probed_rx, store_rx, tx }
    }

    pub fn check(&self, device_id: &str) {
        let Some(address) = self.probed_rx.borrow().get(device_id).map(|probed| probed.address.clone()) else {
            debug!("⚠️ Unable to check the software version of unprobed device '{device_id}'");
            return;
        };
        let client = self.client.clone();
        let store_rx = self.store_rx.clone();
        let tx = self.tx.clone();
        let device_id = device_id.to_string();
        task::spawn(async move { check_device(&client, &store_rx, &tx, &device_id, &address).await });
    }
}

async fn check_device(
    client: &Client,
    store_rx: &WatchReceiver<StoreSnapshot>,
    tx: &Sender<Event>,
    device_id: &str,
    address: &DeviceAddress,
) {
    let info = match fetch::<DeviceInfo>(client, address, "Shelly.GetDeviceInfo", &[]).await {
        Ok(info) => info,
        Err(err) => {
            debug!("⚠️ Checking the software version of '{device_id}' failed: {err}");
            return;
        }
    };
    let current = store_rx.borrow().devices.get(device_id).and_then(|device| device.software_version.clone());
    let Some(event) = version_changed(device_id, current.as_deref(), info) else {
        return;
    };
    if tx.send(event).await.is_err() {
        debug!("⚠️ Event channel closed, dropping the software version of '{device_id}'");
    }
}

fn version_changed(device_id: &str, current: Option<&str>, info: DeviceInfo) -> Option<Event> {
    // The address now belongs to another device
    if info.id != device_id || current == Some(info.ver.as_str()) {
        return None;
    }
    Some(Event::SoftwareVersionChanged { device_id: device_id.to_string(), software_version: info.ver })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Device;
    use crate::shelly::prober::ProbedDevice;
    use crate::shelly::test_support::{PLUS_1_ID, device_address, probed_device};
    use crate::test_support::DeviceBuilder;
    use mockito::{Server, ServerGuard};
    use pretty_assertions::assert_eq;
    use std::collections::HashMap;
    use std::sync::Arc;
    use tokio::sync::mpsc::error::TryRecvError;
    use tokio::sync::{mpsc, watch};

    const DEVICE_INFO: &str = include_str!("../../tests/resources/shelly_device_info_plus1_response.json");

    fn device_info(id: &str, ver: &str) -> DeviceInfo {
        let mut info = probed_device(id, &[]).info;
        info.ver = ver.to_string();
        info
    }

    fn version_changed_event(software_version: &str) -> Event {
        Event::SoftwareVersionChanged {
            device_id: PLUS_1_ID.to_string(),
            software_version: software_version.to_string(),
        }
    }

    fn at(server: &ServerGuard) -> ProbedDevice {
        ProbedDevice { address: device_address(server.socket_address()), ..probed_device(PLUS_1_ID, &[]) }
    }

    fn create_checker(
        probed_devices: Vec<ProbedDevice>,
        current: Option<&str>,
    ) -> (SoftwareVersionChecker, mpsc::Receiver<Event>) {
        let devices: HashMap<_, _> = probed_devices
            .iter()
            .map(|probed_device| {
                let device = Device {
                    software_version: current.map(str::to_string),
                    ..DeviceBuilder::new(&probed_device.info.id).build()
                };
                (device.id.clone(), Arc::new(device))
            })
            .collect();
        let probed: ProbedDeviceMap =
            Arc::new(probed_devices.into_iter().map(|device| (device.info.id.clone(), Arc::new(device))).collect());
        let (_probed_tx, probed_rx) = watch::channel(probed);
        let (_store_tx, store_rx) = watch::channel(StoreSnapshot { devices: Arc::new(devices), ..Default::default() });
        let (tx, rx) = mpsc::channel(1);
        (SoftwareVersionChecker::new(&Client::new(), probed_rx, store_rx, tx), rx)
    }

    async fn mock_device_info(server: &mut ServerGuard) -> mockito::Mock {
        server.mock("GET", "/rpc/Shelly.GetDeviceInfo").with_body(DEVICE_INFO).create_async().await
    }

    async fn run(checker: &SoftwareVersionChecker, address: &DeviceAddress) {
        check_device(&checker.client, &checker.store_rx, &checker.tx, PLUS_1_ID, address).await;
    }

    #[test]
    fn version_changed_returns_an_event_for_a_new_version() {
        let event = version_changed(PLUS_1_ID, Some("1.7.6"), device_info(PLUS_1_ID, "1.8.0"));

        assert_eq!(event, Some(version_changed_event("1.8.0")));
    }

    #[test]
    fn version_changed_returns_an_event_when_the_current_version_is_unknown() {
        let event = version_changed(PLUS_1_ID, None, device_info(PLUS_1_ID, "1.8.0"));

        assert_eq!(event, Some(version_changed_event("1.8.0")));
    }

    #[test]
    fn version_changed_returns_nothing_for_the_same_version() {
        let event = version_changed(PLUS_1_ID, Some("1.7.6"), device_info(PLUS_1_ID, "1.7.6"));

        assert_eq!(event, None);
    }

    #[test]
    fn version_changed_returns_nothing_for_another_device() {
        let event = version_changed(PLUS_1_ID, Some("1.7.6"), device_info("shellyplus1-other", "1.8.0"));

        assert_eq!(event, None);
    }

    #[tokio::test]
    async fn check_device_sends_a_changed_version() {
        let mut server = Server::new_async().await;
        let mock = mock_device_info(&mut server).await;
        let (checker, mut rx) = create_checker(vec![at(&server)], Some("1.7.5"));

        run(&checker, &device_address(server.socket_address())).await;

        mock.assert();
        assert_eq!(rx.try_recv(), Ok(version_changed_event("1.7.6")));
    }

    #[tokio::test]
    async fn check_device_sends_nothing_for_an_unchanged_version() {
        let mut server = Server::new_async().await;
        let mock = mock_device_info(&mut server).await;
        let (checker, mut rx) = create_checker(vec![at(&server)], Some("1.7.6"));

        run(&checker, &device_address(server.socket_address())).await;

        mock.assert();
        assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));
    }

    #[tokio::test]
    async fn check_device_sends_nothing_when_the_fetch_fails() {
        let mut server = Server::new_async().await;
        let mock = server.mock("GET", "/rpc/Shelly.GetDeviceInfo").with_status(500).create_async().await;
        let (checker, mut rx) = create_checker(vec![at(&server)], Some("1.7.5"));

        run(&checker, &device_address(server.socket_address())).await;

        mock.assert();
        assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));
    }

    #[tokio::test]
    async fn check_sends_a_changed_version() {
        let mut server = Server::new_async().await;
        let mock = mock_device_info(&mut server).await;
        let (checker, mut rx) = create_checker(vec![at(&server)], Some("1.7.5"));

        checker.check(PLUS_1_ID);

        assert_eq!(rx.recv().await, Some(version_changed_event("1.7.6")));
        mock.assert();
    }

    #[tokio::test]
    async fn check_skips_an_unprobed_device() {
        let mut server = Server::new_async().await;
        let mock = mock_device_info(&mut server).await.expect(0);
        let (checker, mut rx) = create_checker(vec![], None);

        checker.check(PLUS_1_ID);

        mock.assert();
        assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));
    }
}
