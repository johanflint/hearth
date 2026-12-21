use crate::mdns_browser::{DiscoveredService, DiscoveredServices, ServiceKey};
use crate::shelly::device_address::DeviceAddress;
use crate::shelly::domain::{Component, ComponentsResult, DeviceInfo};
use crate::shelly::fetch::{FetchError, fetch};
use reqwest::Client;
use std::collections::{BTreeSet, HashMap};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use tokio::sync::watch;
use tokio::sync::watch::Receiver as WatchReceiver;
use tokio::sync::watch::Sender;
use tokio::task;
use tokio::task::AbortHandle;
use tracing::{debug, warn};

#[derive(Debug)]
pub struct ProbedDevice {
    pub address: DeviceAddress,
    pub info: DeviceInfo,
    pub components: Vec<Component>,
}

pub type ProbedDeviceMap = Arc<HashMap<String, Arc<ProbedDevice>>>;

pub fn probe_announced_devices(
    client: &Client,
    mdns_rx: WatchReceiver<DiscoveredServices>,
) -> WatchReceiver<ProbedDeviceMap> {
    let client = client.clone();
    let (tx, rx) = watch::channel(Arc::new(HashMap::new()));
    task::spawn(async move {
        listen(tx, &client, mdns_rx).await;
    });
    rx
}

async fn listen(tx: Sender<ProbedDeviceMap>, client: &Client, mut mdns_rx: WatchReceiver<DiscoveredServices>) {
    let mut seen: HashMap<ServiceKey, BTreeSet<SocketAddr>> = HashMap::new();
    let mut probes: HashMap<ServiceKey, AbortHandle> = HashMap::new();
    loop {
        let new = take_new_or_moved(&mdns_rx.borrow_and_update(), &mut seen);
        for (key, service) in new {
            let client = client.clone();
            let tx = tx.clone();
            let probe = task::spawn(async move {
                probe_with_retry(&client, &service, tx).await;
            });
            if let Some(previous) = probes.insert(key, probe.abort_handle()) {
                // Stop a previous prober that still has the old address
                previous.abort();
            }
        }

        if mdns_rx.changed().await.is_err() {
            break; // all browse tasks ended, e.g. the daemon was shut down
        }
    }
}

// New services, and known services that announce other addresses (e.g. after a new DHCP lease).
// Compares addresses because every re-resolve creates a new Arc with the same content.
fn take_new_or_moved(
    services: &HashMap<ServiceKey, Arc<DiscoveredService>>,
    seen: &mut HashMap<ServiceKey, BTreeSet<SocketAddr>>,
) -> Vec<(ServiceKey, Arc<DiscoveredService>)> {
    services
        .iter()
        .filter(|(key, service)| {
            seen.insert((*key).clone(), service.addresses.clone()).as_ref() != Some(&service.addresses)
        })
        .map(|(key, service)| (key.clone(), Arc::clone(service)))
        .collect()
}

async fn probe_with_retry(client: &Client, service: &DiscoveredService, tx: Sender<ProbedDeviceMap>) {
    let mut delay = Duration::from_secs(1);
    loop {
        match probe(client, service).await {
            Ok(probed_device) => {
                let id = probed_device.info.id.clone();
                let added = tx.send_if_modified(|devices| {
                    if devices.get(&id).is_some_and(|known| known.address == probed_device.address) {
                        return false;
                    }
                    Arc::make_mut(devices).insert(id.clone(), Arc::new(probed_device));
                    true
                });
                if !added {
                    debug!("Skipping '{}', device '{id}' is already known at that address", service.hostname);
                }
                return;
            }
            Err(err) if err.is_permanent() => {
                warn!("⚠️ Probing '{}' failed, giving up: {err}", service.hostname);
                return;
            }
            Err(err) => {
                warn!("⚠️ Probing '{}' failed, retrying in {delay:?}: {err}", service.hostname);
            }
        }
        tokio::time::sleep(delay).await;
        delay = (delay * 2).min(Duration::from_secs(60));
    }
}

// The resolver that the client has tries all IPv4 and IPv6 announced addresses
async fn probe(client: &Client, service: &DiscoveredService) -> Result<ProbedDevice, ProbeError> {
    probe_address(client, DeviceAddress::new(&service.hostname, service.port)).await
}

async fn probe_address(client: &Client, address: DeviceAddress) -> Result<ProbedDevice, ProbeError> {
    let device_info = fetch::<DeviceInfo>(client, &address, "Shelly.GetDeviceInfo", &[]).await?;
    let components = fetch_components(client, &address).await?;

    Ok(ProbedDevice { address, info: device_info, components })
}

// Shelly returns the components in pages of at most 10
async fn fetch_components(client: &Client, address: &DeviceAddress) -> Result<Vec<Component>, FetchError> {
    let mut components = Vec::new();
    loop {
        let offset = components.len().to_string();
        let params = [("include", r#"["config","status"]"#), ("offset", offset.as_str())];
        let page = fetch::<ComponentsResult>(client, address, "Shelly.GetComponents", &params).await?;
        let is_last_page = page.components.is_empty() || components.len() + page.components.len() >= page.total;
        components.extend(page.components);
        if is_last_page {
            return Ok(components);
        }
    }
}

#[derive(Error, Debug)]
pub enum ProbeError {
    #[error(transparent)]
    Fetch(#[from] FetchError),
}

impl ProbeError {
    // Whether the error is permanent or whether retrying helps
    fn is_permanent(&self) -> bool {
        match self {
            ProbeError::Fetch(err) => err.is_permanent(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shelly::test_support::{
        PLUS_1_COMPONENTS, PLUS_1_DEVICE_INFO, PLUS_1_ID, device_address, probed_device,
    };
    use mockito::{Matcher, Mock, Server, ServerGuard};
    use reqwest::StatusCode;
    use rstest::rstest;
    use std::collections::BTreeSet;
    use tokio::sync::watch;

    fn service(hostname: &str, addresses: &[SocketAddr]) -> DiscoveredService {
        DiscoveredService {
            hostname: hostname.to_string(),
            port: 80,
            addresses: BTreeSet::from_iter(addresses.iter().copied()),
            txt: HashMap::new(),
        }
    }

    // Reached by its IP as hostname, mockito doesn't resolve mDNS hostnames. The trailing dot is the one of mDNS.
    fn service_at(server: &ServerGuard) -> DiscoveredService {
        let address = server.socket_address();
        DiscoveredService {
            hostname: format!("{}.", address.ip()),
            port: address.port(),
            addresses: BTreeSet::from([address]),
            txt: HashMap::new(),
        }
    }

    async fn mock_device_info(server: &mut ServerGuard, status: usize, body: &str) -> Mock {
        server.mock("GET", "/rpc/Shelly.GetDeviceInfo").with_status(status).with_body(body).create_async().await
    }

    async fn mock_components(server: &mut ServerGuard) -> Mock {
        server
            .mock("GET", "/rpc/Shelly.GetComponents")
            .match_query(Matcher::UrlEncoded("include".to_string(), r#"["config","status"]"#.to_string()))
            .with_body(PLUS_1_COMPONENTS)
            .create_async()
            .await
    }

    async fn mock_components_page(server: &mut ServerGuard, offset: &str, body: &str) -> Mock {
        server
            .mock("GET", "/rpc/Shelly.GetComponents")
            .match_query(Matcher::UrlEncoded("offset".to_string(), offset.to_string()))
            .with_body(body)
            .create_async()
            .await
    }

    fn key(hostname: &str) -> ServiceKey {
        ServiceKey { hostname: hostname.to_string() }
    }

    fn services_at(hostname: &str, address: &str) -> HashMap<ServiceKey, Arc<DiscoveredService>> {
        HashMap::from([(key(hostname), Arc::new(service(hostname, &[address.parse().unwrap()])))])
    }

    #[test]
    fn take_new_or_moved_returns_a_new_service() {
        let mut seen = HashMap::new();

        let new = take_new_or_moved(&services_at("a.local.", "192.168.1.10:80"), &mut seen);

        assert_eq!(new.len(), 1);
        assert_eq!(new[0].0, key("a.local."));
    }

    #[test]
    fn take_new_or_moved_skips_a_service_at_the_same_addresses() {
        let mut seen = HashMap::new();
        take_new_or_moved(&services_at("a.local.", "192.168.1.10:80"), &mut seen);

        let new = take_new_or_moved(&services_at("a.local.", "192.168.1.10:80"), &mut seen);

        assert!(new.is_empty());
    }

    #[test]
    fn take_new_or_moved_returns_a_service_at_other_addresses() {
        let mut seen = HashMap::new();
        take_new_or_moved(&services_at("a.local.", "192.168.1.10:80"), &mut seen);

        let moved = take_new_or_moved(&services_at("a.local.", "192.168.1.20:80"), &mut seen);

        assert_eq!(moved.len(), 1);
        assert_eq!(moved[0].1.addresses, BTreeSet::from(["192.168.1.20:80".parse().unwrap()]));
    }

    #[rstest]
    #[case::permanent_fetch_error(
        ProbeError::Fetch(FetchError::UnexpectedResponse(StatusCode::UNAUTHORIZED, "url".to_string())),
        true
    )]
    #[case::transient_fetch_error(
        ProbeError::Fetch(FetchError::UnexpectedResponse(StatusCode::INTERNAL_SERVER_ERROR, "url".to_string())),
        false
    )]
    fn is_permanent(#[case] error: ProbeError, #[case] expected: bool) {
        assert_eq!(error.is_permanent(), expected);
    }

    #[tokio::test]
    async fn probe_announced_devices_publishes_each_announced_device() {
        let mut server = Server::new_async().await;
        mock_device_info(&mut server, 200, PLUS_1_DEVICE_INFO).await;
        mock_components(&mut server).await;
        let services = HashMap::from([(key("a.local."), Arc::new(service_at(&server)))]);
        let (_mdns_tx, mdns_rx) = watch::channel(Arc::new(services));

        let mut probed_rx = probe_announced_devices(&Client::new(), mdns_rx);

        probed_rx.changed().await.unwrap();
        assert!(probed_rx.borrow().contains_key(PLUS_1_ID));
    }

    #[tokio::test]
    async fn probe_address_returns_the_probed_device() {
        let mut server = Server::new_async().await;
        let device_info = mock_device_info(&mut server, 200, PLUS_1_DEVICE_INFO).await;
        let components = mock_components(&mut server).await;
        let address = device_address(server.socket_address());

        let probed = probe_address(&Client::new(), address.clone()).await.unwrap();

        assert_eq!(probed.address, address);
        assert_eq!(probed.info.id, PLUS_1_ID);
        assert_eq!(probed.components.len(), 7);
        device_info.assert();
        components.assert();
    }

    #[tokio::test]
    async fn probe_address_fails_on_an_unexpected_status() {
        let mut server = Server::new_async().await;
        mock_device_info(&mut server, 404, "").await;

        let error = probe_address(&Client::new(), device_address(server.socket_address())).await.unwrap_err();

        assert!(
            matches!(error, ProbeError::Fetch(FetchError::UnexpectedResponse(StatusCode::NOT_FOUND, _))),
            "got {error:?}"
        );
    }

    #[tokio::test]
    async fn probe_address_fails_when_the_components_are_protected() {
        let mut server = Server::new_async().await;
        mock_device_info(&mut server, 200, PLUS_1_DEVICE_INFO).await;
        server.mock("GET", "/rpc/Shelly.GetComponents").match_query(Matcher::Any).with_status(401).create_async().await;

        let error = probe_address(&Client::new(), device_address(server.socket_address())).await.unwrap_err();

        assert!(
            matches!(error, ProbeError::Fetch(FetchError::UnexpectedResponse(StatusCode::UNAUTHORIZED, _))),
            "got {error:?}"
        );
    }

    // Whether a device is supported is up to the consumers, the prober only probes
    #[tokio::test]
    async fn probe_address_returns_a_device_without_switches() {
        let mut server = Server::new_async().await;
        mock_device_info(&mut server, 200, PLUS_1_DEVICE_INFO).await;
        server
            .mock("GET", "/rpc/Shelly.GetComponents")
            .match_query(Matcher::Any)
            .with_body(r#"{"components":[{"key":"ble","status":{},"config":{}}],"total":1}"#)
            .create_async()
            .await;

        let probed = probe_address(&Client::new(), device_address(server.socket_address())).await.unwrap();

        assert!(matches!(probed.components[..], [Component::Unsupported]), "got {:?}", probed.components);
    }

    #[tokio::test]
    async fn probe_address_fetches_all_component_pages() {
        let mut server = Server::new_async().await;
        mock_device_info(&mut server, 200, PLUS_1_DEVICE_INFO).await;
        let first =
            mock_components_page(&mut server, "0", r#"{"components":[{"key":"ble","status":{}}],"total":2}"#).await;
        let second = mock_components_page(
            &mut server,
            "1",
            r#"{"components":[{"key":"wifi","status":{"rssi":-57}}],"total":2}"#,
        )
        .await;

        let probed = probe_address(&Client::new(), device_address(server.socket_address())).await.unwrap();

        assert!(
            matches!(probed.components[..], [Component::Unsupported, Component::Wifi { .. }]),
            "got {:?}",
            probed.components
        );
        first.assert();
        second.assert();
    }

    #[tokio::test]
    async fn probe_address_stops_at_an_empty_component_page() {
        let mut server = Server::new_async().await;
        mock_device_info(&mut server, 200, PLUS_1_DEVICE_INFO).await;
        mock_components_page(&mut server, "0", r#"{"components":[{"key":"ble","status":{}}],"total":3}"#).await;
        let empty = mock_components_page(&mut server, "1", r#"{"components":[],"total":3}"#).await;

        let probed = probe_address(&Client::new(), device_address(server.socket_address())).await.unwrap();

        assert!(matches!(probed.components[..], [Component::Unsupported]), "got {:?}", probed.components);
        empty.assert();
    }

    #[tokio::test]
    async fn probe_uses_the_hostname_and_port_of_the_service() {
        let mut server = Server::new_async().await;
        mock_device_info(&mut server, 200, PLUS_1_DEVICE_INFO).await;
        mock_components(&mut server).await;

        let probed = probe(&Client::new(), &service_at(&server)).await.unwrap();

        assert_eq!(probed.address, device_address(server.socket_address()));
    }

    #[tokio::test]
    async fn probe_with_retry_publishes_the_probed_device() {
        let mut server = Server::new_async().await;
        mock_device_info(&mut server, 200, PLUS_1_DEVICE_INFO).await;
        mock_components(&mut server).await;
        let (tx, rx) = watch::channel(ProbedDeviceMap::default());

        probe_with_retry(&Client::new(), &service_at(&server), tx).await;

        assert_eq!(rx.borrow().keys().collect::<Vec<_>>(), [PLUS_1_ID]);
    }

    #[tokio::test]
    async fn probe_with_retry_keeps_a_device_known_at_the_same_address() {
        let mut server = Server::new_async().await;
        mock_device_info(&mut server, 200, PLUS_1_DEVICE_INFO).await;
        mock_components(&mut server).await;
        let known = Arc::new(ProbedDevice {
            address: device_address(server.socket_address()),
            ..probed_device(PLUS_1_ID, &[])
        });
        let (tx, rx) = watch::channel(Arc::new(HashMap::from([(PLUS_1_ID.to_string(), Arc::clone(&known))])));

        // Keep the sender alive, has_changed fails once it's dropped
        probe_with_retry(&Client::new(), &service_at(&server), tx.clone()).await;

        assert!(!rx.has_changed().unwrap(), "receivers should not be notified");
        let probed = rx.borrow();
        assert_eq!(probed.len(), 1);
        assert!(Arc::ptr_eq(&probed[PLUS_1_ID], &known), "the known device should not be replaced");
    }

    #[tokio::test]
    async fn probe_with_retry_replaces_a_device_known_at_another_address() {
        let mut server = Server::new_async().await;
        mock_device_info(&mut server, 200, PLUS_1_DEVICE_INFO).await;
        mock_components(&mut server).await;
        let known = Arc::new(probed_device(PLUS_1_ID, &[]));
        let (tx, rx) = watch::channel(Arc::new(HashMap::from([(PLUS_1_ID.to_string(), known)])));

        probe_with_retry(&Client::new(), &service_at(&server), tx).await;

        let probed = rx.borrow();
        assert_eq!(probed.len(), 1);
        assert_eq!(probed[PLUS_1_ID].address, device_address(server.socket_address()));
    }

    #[tokio::test]
    async fn probe_with_retry_gives_up_on_a_permanent_error() {
        let mut server = Server::new_async().await;
        let device_info = mock_device_info(&mut server, 404, "").await.expect(1);
        let (tx, rx) = watch::channel(ProbedDeviceMap::default());

        probe_with_retry(&Client::new(), &service_at(&server), tx).await;

        device_info.assert();
        assert!(rx.borrow().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn probe_with_retry_retries_a_transient_error() {
        let mut server = Server::new_async().await;
        let failing = mock_device_info(&mut server, 500, "").await.expect(1);
        let (tx, mut rx) = watch::channel(ProbedDeviceMap::default());
        let service = service_at(&server);

        let handle = task::spawn(async move {
            probe_with_retry(&Client::new(), &service, tx).await;
        });

        // The first attempt fails; replace the failing mock before the retry fires
        while !failing.matched_async().await {
            tokio::task::yield_now().await;
        }
        failing.remove_async().await;
        mock_device_info(&mut server, 200, PLUS_1_DEVICE_INFO).await;
        mock_components(&mut server).await;

        rx.changed().await.unwrap();
        assert!(rx.borrow().contains_key(PLUS_1_ID));
        handle.await.unwrap();
    }
}
