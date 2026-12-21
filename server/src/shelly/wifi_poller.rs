use crate::domain::property::{EnumProperty, NumberProperty, PropertyType};
use crate::domain::{Connectivity, Device, Event};
use crate::shelly::device_address::DeviceAddress;
use crate::shelly::domain::WifiStatus;
use crate::shelly::events::wifi_changed;
use crate::shelly::fetch::fetch;
use crate::shelly::prober::{ProbedDevice, ProbedDeviceMap};
use crate::store::StoreSnapshot;
use chrono::Utc;
use futures::stream::{self, StreamExt};
use reqwest::Client;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::Sender;
use tokio::sync::watch::Receiver as WatchReceiver;
use tokio::task;
use tokio::time::{Instant, MissedTickBehavior, interval_at};
use tracing::debug;

// Shelly only publishes the wifi status on a significant change, so the signal is polled
const POLL_INTERVAL: Duration = Duration::from_secs(60);
const MAX_CONCURRENT_POLLS: usize = 8;
// The signal jitters a few dBm between readings, smaller changes aren't worth an event
const DEADBAND_DBM: u64 = 5;

pub fn poll_wifi_signals(
    client: &Client,
    probed_rx: WatchReceiver<ProbedDeviceMap>,
    store_rx: WatchReceiver<StoreSnapshot>,
    tx: Sender<Event>,
) {
    let client = client.clone();
    task::spawn(async move {
        // The probe just read the signal, so the first poll waits a full interval
        let mut ticks = interval_at(Instant::now() + POLL_INTERVAL, POLL_INTERVAL);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
        while !tx.is_closed() {
            ticks.tick().await;
            poll_all(&client, &probed_rx, &store_rx, &tx).await;
        }
    });
}

async fn poll_all(
    client: &Client,
    probed_rx: &WatchReceiver<ProbedDeviceMap>,
    store_rx: &WatchReceiver<StoreSnapshot>,
    tx: &Sender<Event>,
) {
    let due = pollable_devices(&probed_rx.borrow(), &store_rx.borrow());
    stream::iter(due)
        .for_each_concurrent(MAX_CONCURRENT_POLLS, |(probed_device, current)| async move {
            poll_device(client, tx, &probed_device.info.id, &probed_device.address, current).await;
        })
        .await;
}

// Online devices that have a signal strength, with its current value
fn pollable_devices(probed: &ProbedDeviceMap, snapshot: &StoreSnapshot) -> Vec<(Arc<ProbedDevice>, Option<i64>)> {
    probed
        .values()
        .filter_map(|probed_device| {
            let device = snapshot.devices.get(&probed_device.info.id)?;
            if !is_online(device) {
                return None;
            }
            let current = current_signal_strength(device)?;
            Some((Arc::clone(probed_device), current))
        })
        .collect()
}

fn is_online(device: &Device) -> bool {
    device
        .get_property_of_type::<EnumProperty>(PropertyType::Connectivity)
        .and_then(|property| property.value())
        .and_then(|value| Connectivity::from_str(value).ok())
        .is_some_and(|connectivity| connectivity.proves_contact())
}

// None when the device has no signal strength, Some(None) when it has no value
fn current_signal_strength(device: &Device) -> Option<Option<i64>> {
    device.get_property_of_type::<NumberProperty>(PropertyType::SignalStrength).map(|property| property.as_i64())
}

async fn poll_device(
    client: &Client,
    tx: &Sender<Event>,
    device_id: &str,
    address: &DeviceAddress,
    current: Option<i64>,
) {
    match fetch::<WifiStatus>(client, address, "Wifi.GetStatus", &[]).await {
        Ok(status) if is_significant_change(current, status.rssi) => {
            if tx.send(wifi_changed(device_id, &status, Utc::now())).await.is_err() {
                debug!("⚠️ Event channel closed, dropping the wifi signal of '{device_id}'");
            }
        }
        Ok(_) => {}
        // Most likely the device just went offline, the broker reports that
        Err(err) => debug!("⚠️ Polling the wifi signal of '{device_id}' failed: {err}"),
    }
}

fn is_significant_change(current: Option<i64>, polled: Option<i64>) -> bool {
    match (current, polled) {
        (Some(current), Some(polled)) => current.abs_diff(polled) >= DEADBAND_DBM,
        (current, polled) => current != polled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shelly::map_shelly::map_shelly;
    use crate::shelly::test_support::{PLUS_1_ID, device_address, probed_device, switch_component, wifi_component};
    use mockito::{Server, ServerGuard};
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use std::collections::HashMap;
    use tokio::sync::mpsc::Receiver;
    use tokio::sync::mpsc::error::TryRecvError;
    use tokio::sync::{mpsc, watch};

    fn plus_1(id: &str, rssi: Option<i64>) -> ProbedDevice {
        probed_device(id, &[switch_component(0, false), wifi_component(rssi)])
    }

    fn at(server: &ServerGuard, probed_device: ProbedDevice) -> ProbedDevice {
        ProbedDevice { address: device_address(server.socket_address()), ..probed_device }
    }

    // The device as the store has it, with the given connectivity
    fn stored(probed_device: &ProbedDevice, connectivity: Connectivity) -> Device {
        let mut device = map_shelly(probed_device, Utc::now()).unwrap();
        let property = device.properties.get_mut("connectivity").unwrap();
        property
            .as_any_mut()
            .downcast_mut::<EnumProperty>()
            .unwrap()
            .set_value(Some(connectivity.to_string()))
            .unwrap();
        device
    }

    fn probed(devices: Vec<ProbedDevice>) -> ProbedDeviceMap {
        Arc::new(devices.into_iter().map(|device| (device.info.id.clone(), Arc::new(device))).collect())
    }

    fn snapshot(devices: Vec<Device>) -> StoreSnapshot {
        let devices: HashMap<_, _> = devices.into_iter().map(|device| (device.id.clone(), Arc::new(device))).collect();
        StoreSnapshot { devices: Arc::new(devices), ..Default::default() }
    }

    fn ids(due: &[(Arc<ProbedDevice>, Option<i64>)]) -> Vec<(&str, Option<i64>)> {
        due.iter().map(|(probed_device, current)| (probed_device.info.id.as_str(), *current)).collect()
    }

    async fn mock_wifi_status(server: &mut ServerGuard, body: &str) -> mockito::Mock {
        server.mock("GET", "/rpc/Wifi.GetStatus").with_body(body).create_async().await
    }

    fn assert_wifi_changed(rx: &mut Receiver<Event>, device_id: &str, rssi: i64) {
        let event = rx.try_recv().unwrap();
        let Event::NumberPropertyChanged { at, .. } = event else { panic!("expected a number change, got {event:?}") };
        assert_eq!(event, wifi_changed(device_id, &WifiStatus { rssi: Some(rssi) }, at));
    }

    #[rstest]
    #[case::same(Some(-60), Some(-60), false)]
    #[case::weaker_within_the_deadband(Some(-60), Some(-64), false)]
    #[case::stronger_within_the_deadband(Some(-60), Some(-56), false)]
    #[case::weaker_by_the_deadband(Some(-60), Some(-65), true)]
    #[case::stronger_by_the_deadband(Some(-60), Some(-55), true)]
    #[case::signal_lost(Some(-60), None, true)]
    #[case::signal_found(None, Some(-60), true)]
    #[case::no_signal(None, None, false)]
    fn is_significant_change_ignores_changes_within_the_deadband(
        #[case] current: Option<i64>,
        #[case] polled: Option<i64>,
        #[case] expected: bool,
    ) {
        assert_eq!(is_significant_change(current, polled), expected);
    }

    #[rstest]
    #[case::connected(Connectivity::Connected, true)]
    #[case::issues(Connectivity::Issues, true)]
    #[case::disconnected(Connectivity::Disconnected, false)]
    #[case::unknown(Connectivity::Unknown, false)]
    fn pollable_devices_returns_only_online_devices(#[case] connectivity: Connectivity, #[case] expected: bool) {
        let device = plus_1(PLUS_1_ID, Some(-60));
        let snapshot = snapshot(vec![stored(&device, connectivity)]);

        let due = pollable_devices(&probed(vec![device]), &snapshot);

        assert_eq!(!due.is_empty(), expected);
    }

    #[rstest]
    #[case::with_a_signal(Some(-60))]
    #[case::without_a_signal(None)]
    fn pollable_devices_returns_the_current_signal_strength(#[case] rssi: Option<i64>) {
        let device = plus_1(PLUS_1_ID, rssi);
        let snapshot = snapshot(vec![stored(&device, Connectivity::Connected)]);

        let due = pollable_devices(&probed(vec![device]), &snapshot);

        assert_eq!(ids(&due), [(PLUS_1_ID, rssi)]);
    }

    #[test]
    fn pollable_devices_skips_a_device_unknown_to_the_store() {
        let due = pollable_devices(&probed(vec![plus_1(PLUS_1_ID, Some(-60))]), &snapshot(vec![]));

        assert!(due.is_empty());
    }

    #[test]
    fn pollable_devices_skips_a_device_without_a_signal_strength() {
        let device = probed_device(PLUS_1_ID, &[switch_component(0, false)]);
        let snapshot = snapshot(vec![stored(&device, Connectivity::Connected)]);

        let due = pollable_devices(&probed(vec![device]), &snapshot);

        assert!(due.is_empty());
    }

    #[tokio::test]
    async fn poll_device_sends_a_significant_change() {
        let mut server = Server::new_async().await;
        mock_wifi_status(&mut server, r#"{"sta_ip":"192.168.1.35","status":"got ip","rssi":-70}"#).await;
        let (tx, mut rx) = mpsc::channel(1);

        poll_device(&Client::new(), &tx, PLUS_1_ID, &device_address(server.socket_address()), Some(-60)).await;

        assert_wifi_changed(&mut rx, PLUS_1_ID, -70);
    }

    #[tokio::test]
    async fn poll_device_sends_nothing_for_a_change_within_the_deadband() {
        let mut server = Server::new_async().await;
        let mock = mock_wifi_status(&mut server, r#"{"status":"got ip","rssi":-62}"#).await;
        let (tx, mut rx) = mpsc::channel(1);

        poll_device(&Client::new(), &tx, PLUS_1_ID, &device_address(server.socket_address()), Some(-60)).await;

        mock.assert();
        assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));
    }

    #[tokio::test]
    async fn poll_device_sends_nothing_when_the_poll_fails() {
        let mut server = Server::new_async().await;
        let mock = server.mock("GET", "/rpc/Wifi.GetStatus").with_status(500).create_async().await;
        let (tx, mut rx) = mpsc::channel(1);

        poll_device(&Client::new(), &tx, PLUS_1_ID, &device_address(server.socket_address()), Some(-60)).await;

        mock.assert();
        assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));
    }

    #[tokio::test]
    async fn poll_all_polls_the_online_devices_only() {
        let mut online_server = Server::new_async().await;
        let online_mock = mock_wifi_status(&mut online_server, r#"{"status":"got ip","rssi":-70}"#).await;
        let mut offline_server = Server::new_async().await;
        let offline_mock = mock_wifi_status(&mut offline_server, r#"{"status":"got ip","rssi":-70}"#).await.expect(0);
        let online = at(&online_server, plus_1("shellyplus1-online", Some(-60)));
        let offline = at(&offline_server, plus_1("shellyplus1-offline", Some(-60)));
        let snapshot =
            snapshot(vec![stored(&online, Connectivity::Connected), stored(&offline, Connectivity::Disconnected)]);
        let (_probed_tx, probed_rx) = watch::channel(probed(vec![online, offline]));
        let (_store_tx, store_rx) = watch::channel(snapshot);
        let (tx, mut rx) = mpsc::channel(2);

        poll_all(&Client::new(), &probed_rx, &store_rx, &tx).await;

        online_mock.assert();
        offline_mock.assert();
        assert_wifi_changed(&mut rx, "shellyplus1-online", -70);
        assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));
    }
}
