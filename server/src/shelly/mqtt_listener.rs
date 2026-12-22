use crate::domain::property::PropertyLocator;
use crate::domain::{Connectivity, Event, InitiatedBy, IntegrationError};
use crate::mqtt::{MqttMessage, MqttService};
use crate::shelly::domain::{PresenceZoneStatus, SwitchStatus, WifiStatus};
use crate::shelly::events::wifi_changed;
use crate::shelly::pending_writes::PendingWrites;
use crate::shelly::software_version::SoftwareVersionChecker;
use crate::store::StoreSnapshot;
use chrono::{DateTime, Utc};
use std::sync::Arc;
use std::time::Instant;
use thiserror::Error;
use tokio::sync::mpsc::Sender;
use tokio::sync::watch::Receiver as WatchReceiver;
use tracing::{debug, warn};

const AVAILABILITY_TOPIC: &str = "online";
const SWITCH_STATUS_PREFIX: &str = "status/switch:";
const PRESENCE_ZONE_STATUS_PREFIX: &str = "status/presencezone:";
const WIFI_STATUS_TOPIC: &str = "status/wifi";

#[derive(Debug, PartialEq)]
enum ShellyMessage {
    Availability(bool),
    Switch(SwitchStatus),
    PresenceZone(PresenceZoneStatus),
    Wifi(WifiStatus),
}

pub fn mqtt_listen(
    mqtt_service: &MqttService,
    pending_writes: Arc<PendingWrites>,
    version_checker: SoftwareVersionChecker,
    store_rx: WatchReceiver<StoreSnapshot>,
    tx: Sender<Event>,
) -> Result<(), IntegrationError> {
    debug!("Listening to MQTT messages...");
    let mut rx = mqtt_service.subscribe(&["+/status/+", "+/online"])?;
    tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            match parse(&msg) {
                Ok(Some((device_id, message))) => {
                    if !store_rx.borrow().devices.contains_key(device_id) {
                        debug!("⚠️ Ignoring message for unknown device '{device_id}'");
                        continue;
                    }
                    if message == ShellyMessage::Availability(true) {
                        version_checker.check(device_id);
                    }
                    let event = to_event(&pending_writes, device_id, &message, Utc::now());
                    if tx.send(event).await.is_err() {
                        warn!("⚠️ Event channel closed, stopping MQTT listener");
                        break;
                    }
                }
                Ok(None) => {}
                Err(err) => warn!("⚠️ Unable to parse message on '{}': {err}", msg.topic),
            }
        }
    });
    Ok(())
}

fn to_event(pending_writes: &PendingWrites, device_id: &str, message: &ShellyMessage, at: DateTime<Utc>) -> Event {
    match message {
        ShellyMessage::Availability(status) => {
            let value = if *status { Connectivity::Connected } else { Connectivity::Disconnected };
            Event::EnumPropertyChanged {
                device_id: device_id.to_string(),
                property_id: PropertyLocator::Name("connectivity".to_string()),
                value: Some(value.to_string()),
                initiated_by: InitiatedBy::External,
                at,
                // The broker publishes offline when it loses the device, so only online comes from the device
                device_reached: *status,
            }
        }
        ShellyMessage::Switch(status) => {
            let property_id = PropertyLocator::ExternalId(format!("switch:{}", status.id));
            let initiated_by = switch_initiated_by(pending_writes, device_id, status);

            Event::BooleanPropertyChanged {
                device_id: device_id.to_string(),
                property_id,
                value: status.output,
                initiated_by,
                at,
                device_reached: true,
            }
        }
        ShellyMessage::PresenceZone(status) => {
            // The sensor is read-only, so there are no writes to match in pending writes
            Event::BooleanPropertyChanged {
                device_id: device_id.to_string(),
                property_id: PropertyLocator::ExternalId(format!("presencezone:{}", status.id)),
                value: status.value,
                initiated_by: InitiatedBy::External,
                at,
                device_reached: true,
            }
        }
        ShellyMessage::Wifi(status) => wifi_changed(device_id, status, at),
    }
}

fn switch_initiated_by(pending_writes: &PendingWrites, device_id: &str, status: &SwitchStatus) -> InitiatedBy {
    match pending_writes.confirm(device_id, status.id, status.output, Instant::now()) {
        Some(dispatch_id) => InitiatedBy::Hearth(dispatch_id),
        None => InitiatedBy::External,
    }
}

fn parse(message: &MqttMessage) -> Result<Option<(&str, ShellyMessage)>, ParseError> {
    let Some((device_id, rest)) = message.topic.split_once('/') else { return Ok(None) };
    let parsed = match rest {
        AVAILABILITY_TOPIC => match message.payload.as_ref() {
            b"true" => ShellyMessage::Availability(true),
            b"false" => ShellyMessage::Availability(false),
            other => return Err(ParseError::Availability(other.to_vec())),
        },
        r if r.starts_with(SWITCH_STATUS_PREFIX) => ShellyMessage::Switch(serde_json::from_slice(&message.payload)?),
        r if r.starts_with(PRESENCE_ZONE_STATUS_PREFIX) => {
            ShellyMessage::PresenceZone(serde_json::from_slice(&message.payload)?)
        }
        WIFI_STATUS_TOPIC => ShellyMessage::Wifi(serde_json::from_slice(&message.payload)?),
        _ => return Ok(None),
    };

    Ok(Some((device_id, parsed)))
}

#[derive(Debug, Error)]
pub enum ParseError {
    #[error("unexpected availability payload: {0:?}")]
    Availability(Vec<u8>),
    #[error("invalid status payload: {0}")]
    Status(#[from] serde_json::Error),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::DispatchId;
    use bytes::Bytes;
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    fn message(topic: &str, payload: &'static str) -> MqttMessage {
        MqttMessage { topic: topic.to_string(), payload: Bytes::from_static(payload.as_bytes()) }
    }

    #[rstest]
    #[case("true", true)]
    #[case("false", false)]
    fn parse_reads_the_availability(#[case] payload: &'static str, #[case] expected: bool) {
        let message = message("shellyplus1-a8032abdaad0/online", payload);

        let parsed = parse(&message).unwrap();

        assert_eq!(parsed, Some(("shellyplus1-a8032abdaad0", ShellyMessage::Availability(expected))));
    }

    #[rstest]
    #[case("")]
    #[case("True")]
    #[case("1")]
    #[case(r#"{"online":true}"#)]
    fn parse_rejects_an_unexpected_availability_payload(#[case] payload: &'static str) {
        let message = message("shelly-1/online", payload);
        let result = parse(&message);

        assert!(matches!(result, Err(ParseError::Availability(_))));
    }

    #[test]
    fn switch_initiated_by_recognizes_an_echo_of_a_hearth_write() {
        let dispatch_id = DispatchId::new();
        let pending_writes = PendingWrites::default();
        pending_writes.record(dispatch_id, "shelly-1", 0, true, Instant::now());

        let initiated_by = switch_initiated_by(&pending_writes, "shelly-1", &SwitchStatus { id: 0, output: true });

        assert_eq!(initiated_by, InitiatedBy::Hearth(dispatch_id));
    }

    #[test]
    fn switch_initiated_by_treats_an_unrecorded_change_as_external() {
        let initiated_by =
            switch_initiated_by(&PendingWrites::default(), "shelly-1", &SwitchStatus { id: 0, output: true });

        assert_eq!(initiated_by, InitiatedBy::External);
    }

    #[test]
    fn switch_initiated_by_treats_the_opposite_value_as_external() {
        let pending_writes = PendingWrites::default();
        pending_writes.record(DispatchId::new(), "shelly-1", 0, true, Instant::now());

        let initiated_by = switch_initiated_by(&pending_writes, "shelly-1", &SwitchStatus { id: 0, output: false });

        assert_eq!(initiated_by, InitiatedBy::External);
    }

    #[test]
    fn switch_initiated_by_treats_a_change_to_another_switch_as_external() {
        let pending_writes = PendingWrites::default();
        pending_writes.record(DispatchId::new(), "shelly-1", 0, true, Instant::now());

        let initiated_by = switch_initiated_by(&pending_writes, "shelly-1", &SwitchStatus { id: 1, output: true });

        assert_eq!(initiated_by, InitiatedBy::External);
    }

    #[test]
    fn switch_initiated_by_treats_a_second_identical_change_as_external() {
        let pending_writes = PendingWrites::default();
        pending_writes.record(DispatchId::new(), "shelly-1", 0, true, Instant::now());
        let status = SwitchStatus { id: 0, output: true };
        switch_initiated_by(&pending_writes, "shelly-1", &status);

        assert_eq!(switch_initiated_by(&pending_writes, "shelly-1", &status), InitiatedBy::External);
    }

    #[rstest]
    #[case::online(true, Connectivity::Connected)]
    #[case::offline(false, Connectivity::Disconnected)]
    fn to_event_maps_the_availability_and_only_reaches_the_device_when_online(
        #[case] online: bool,
        #[case] connectivity: Connectivity,
    ) {
        let at = Utc::now();

        let event = to_event(&PendingWrites::default(), "shelly-1", &ShellyMessage::Availability(online), at);

        assert_eq!(
            event,
            Event::EnumPropertyChanged {
                device_id: "shelly-1".to_string(),
                property_id: PropertyLocator::Name("connectivity".to_string()),
                value: Some(connectivity.to_string()),
                initiated_by: InitiatedBy::External,
                at,
                device_reached: online,
            }
        );
    }

    #[test]
    fn to_event_maps_a_switch_status_that_reached_the_device() {
        let at = Utc::now();
        let message = ShellyMessage::Switch(SwitchStatus { id: 1, output: true });

        let event = to_event(&PendingWrites::default(), "shelly-1", &message, at);

        assert_eq!(
            event,
            Event::BooleanPropertyChanged {
                device_id: "shelly-1".to_string(),
                property_id: PropertyLocator::ExternalId("switch:1".to_string()),
                value: true,
                initiated_by: InitiatedBy::External,
                at,
                device_reached: true,
            }
        );
    }

    #[test]
    fn to_event_maps_a_switch_status_that_echoes_a_hearth_write() {
        let dispatch_id = DispatchId::new();
        let pending_writes = PendingWrites::default();
        pending_writes.record(dispatch_id, "shelly-1", 0, true, Instant::now());
        let message = ShellyMessage::Switch(SwitchStatus { id: 0, output: true });

        let event = to_event(&pending_writes, "shelly-1", &message, Utc::now());

        let Event::BooleanPropertyChanged { initiated_by, .. } = event else { panic!("expected a boolean change") };
        assert_eq!(initiated_by, InitiatedBy::Hearth(dispatch_id));
    }

    #[test]
    fn to_event_maps_a_presence_zone_status_that_reached_the_device() {
        let at = Utc::now();
        let message = ShellyMessage::PresenceZone(PresenceZoneStatus { id: 200, value: true, num_objects: 1 });

        let event = to_event(&PendingWrites::default(), "shelly-1", &message, at);

        assert_eq!(
            event,
            Event::BooleanPropertyChanged {
                device_id: "shelly-1".to_string(),
                property_id: PropertyLocator::ExternalId("presencezone:200".to_string()),
                value: true,
                initiated_by: InitiatedBy::External,
                at,
                device_reached: true,
            }
        );
    }

    #[test]
    fn parse_reads_a_switch_status() {
        let message = message("shelly-1/status/switch:0", r#"{"id":0,"source":"button","output":true,"apower":0.0}"#);

        let parsed = parse(&message).unwrap();

        assert_eq!(parsed, Some(("shelly-1", ShellyMessage::Switch(SwitchStatus { id: 0, output: true }))));
    }

    #[test]
    fn parse_reads_the_id_of_the_switch_from_the_payload() {
        let message = message("shelly-1/status/switch:1", r#"{"id":1,"output":false}"#);

        let parsed = parse(&message).unwrap();

        assert_eq!(parsed, Some(("shelly-1", ShellyMessage::Switch(SwitchStatus { id: 1, output: false }))));
    }

    #[rstest]
    #[case("{")]
    #[case("{}")]
    #[case(r#"{"id":0}"#)]
    #[case(r#"{"id":0,"output":"on"}"#)]
    fn parse_rejects_an_invalid_switch_status(#[case] payload: &'static str) {
        let message = message("shelly-1/status/switch:0", payload);
        let result = parse(&message);

        assert!(matches!(result, Err(ParseError::Status(_))));
    }

    #[test]
    fn parse_reads_a_presence_zone_status() {
        let message = message("shellypresence-1/status/presencezone:200", r#"{"id":200,"value":true,"num_objects":1}"#);

        let parsed = parse(&message).unwrap();

        assert_eq!(
            parsed,
            Some((
                "shellypresence-1",
                ShellyMessage::PresenceZone(PresenceZoneStatus { id: 200, value: true, num_objects: 1 })
            ))
        );
    }

    #[rstest]
    #[case("{")]
    #[case("{}")]
    #[case(r#"{"id":200}"#)]
    #[case(r#"{"id":200,"value":"yes","num_objects":1}"#)]
    fn parse_rejects_an_invalid_presence_zone_status(#[case] payload: &'static str) {
        let message = message("shellypresence-1/status/presencezone:200", payload);
        let result = parse(&message);

        assert!(matches!(result, Err(ParseError::Status(_))));
    }

    #[rstest]
    #[case::connected(r#"{"sta_ip":"192.168.1.35","status":"got ip","ssid":"Home","rssi":-60}"#, Some(-60))]
    #[case::disconnected(r#"{"sta_ip":null,"status":"disconnected","ssid":null}"#, None)]
    fn parse_reads_a_wifi_status(#[case] payload: &'static str, #[case] rssi: Option<i64>) {
        let message = message("shelly-1/status/wifi", payload);

        let parsed = parse(&message).unwrap();

        assert_eq!(parsed, Some(("shelly-1", ShellyMessage::Wifi(WifiStatus { rssi }))));
    }

    #[rstest]
    #[case("{")]
    #[case(r#"{"rssi":"strong"}"#)]
    fn parse_rejects_an_invalid_wifi_status(#[case] payload: &'static str) {
        let message = message("shelly-1/status/wifi", payload);
        let result = parse(&message);

        assert!(matches!(result, Err(ParseError::Status(_))));
    }

    #[rstest]
    #[case("shelly-1/status/input:0")]
    #[case("shelly-1/status/switchfoo")]
    #[case("shelly-1/events/rpc")]
    #[case("shelly-1/online/extra")]
    #[case("shelly-1")]
    #[case("")]
    fn parse_ignores_topics_it_does_not_handle(#[case] topic: &str) {
        let message = message(topic, "{}");
        let parsed = parse(&message).unwrap();

        assert_eq!(parsed, None);
    }
}
