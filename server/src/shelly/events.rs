use crate::domain::property::PropertyLocator;
use crate::domain::{Event, InitiatedBy, Number};
use crate::shelly::domain::WifiStatus;
use chrono::{DateTime, Utc};

pub fn wifi_changed(device_id: &str, status: &WifiStatus, at: DateTime<Utc>) -> Event {
    Event::NumberPropertyChanged {
        device_id: device_id.to_string(),
        property_id: PropertyLocator::ExternalId("wifi".to_string()),
        value: status.rssi.map(Number::NegativeInt),
        initiated_by: InitiatedBy::External,
        at,
        device_reached: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    #[rstest]
    #[case::connected(Some(-60), Some(Number::NegativeInt(-60)))]
    #[case::disconnected(None, None)]
    fn wifi_changed_maps_the_signal_strength_of_a_reached_device(
        #[case] rssi: Option<i64>,
        #[case] value: Option<Number>,
    ) {
        let at = Utc::now();

        let event = wifi_changed("shelly-1", &WifiStatus { rssi }, at);

        assert_eq!(
            event,
            Event::NumberPropertyChanged {
                device_id: "shelly-1".to_string(),
                property_id: PropertyLocator::ExternalId("wifi".to_string()),
                value,
                initiated_by: InitiatedBy::External,
                at,
                device_reached: true,
            }
        );
    }
}
