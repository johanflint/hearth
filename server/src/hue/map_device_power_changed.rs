use crate::domain::property::PropertyLocator;
use crate::domain::{BatteryState, Event, InitiatedBy, Number};
use crate::hue::domain::DevicePowerChanged;
use chrono::{DateTime, Utc};

pub fn map_device_power_changed(property: DevicePowerChanged, at: DateTime<Utc>) -> Vec<Event> {
    let Some(power_state) = property.power_state else {
        return Vec::new();
    };

    let battery_state = power_state.battery_level.map(|b| BatteryState::from_percent(u64::from(b)).to_string());
    vec![
        Event::NumberPropertyChanged {
            device_id: property.owner.rid.to_string(),
            property_id: PropertyLocator::Name("batteryLevel".to_string()),
            value: power_state.battery_level.map(|level| Number::PositiveInt(u64::from(level))),
            initiated_by: InitiatedBy::External,
            at,
            device_reached: true,
        },
        Event::EnumPropertyChanged {
            device_id: property.owner.rid.to_string(),
            property_id: PropertyLocator::Name("batteryState".to_string()),
            value: battery_state,
            initiated_by: InitiatedBy::External,
            at,
            device_reached: true,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hue::domain::{HueOwner, PowerState};

    fn at() -> DateTime<Utc> {
        "2026-12-07T21:00:00Z".parse().unwrap()
    }

    fn owner() -> HueOwner {
        HueOwner { rid: "3a3225cb-dcda-46fb-8f21-00a8c76024bc".to_string(), rtype: "device".to_string() }
    }

    #[test]
    fn map_device_power_changed_maps_a_battery_level_to_an_event() {
        let property = DevicePowerChanged {
            id: "5568ab93-2bef-4739-a667-8beb87898f78".to_string(),
            owner: owner(),
            power_state: Some(PowerState { battery_level: Some(56), battery_state: Some("normal".to_string()) }),
        };

        let events = map_device_power_changed(property, at());

        assert_eq!(
            events,
            vec![
                Event::NumberPropertyChanged {
                    device_id: owner().rid,
                    property_id: PropertyLocator::Name("batteryLevel".to_string()),
                    value: Some(Number::PositiveInt(56)),
                    initiated_by: InitiatedBy::External,
                    at: at(),
                    device_reached: true,
                },
                Event::EnumPropertyChanged {
                    device_id: owner().rid,
                    property_id: PropertyLocator::Name("batteryState".to_string()),
                    value: Some("normal".to_string()),
                    initiated_by: InitiatedBy::External,
                    at: at(),
                    device_reached: true,
                }
            ]
        );
    }

    #[test]
    fn map_device_power_changed_maps_a_missing_battery_level_to_none() {
        let property = DevicePowerChanged {
            id: "5568ab93-2bef-4739-a667-8beb87898f78".to_string(),
            owner: owner(),
            power_state: Some(PowerState { battery_level: None, battery_state: None }),
        };

        let events = map_device_power_changed(property, at());

        assert_eq!(
            events,
            vec![
                Event::NumberPropertyChanged {
                    device_id: owner().rid,
                    property_id: PropertyLocator::Name("batteryLevel".to_string()),
                    value: None,
                    initiated_by: InitiatedBy::External,
                    at: at(),
                    device_reached: true,
                },
                Event::EnumPropertyChanged {
                    device_id: owner().rid,
                    property_id: PropertyLocator::Name("batteryState".to_string()),
                    value: None,
                    initiated_by: InitiatedBy::External,
                    at: at(),
                    device_reached: true,
                }
            ]
        );
    }

    #[test]
    fn map_device_power_changed_returns_no_events_if_power_state_is_omitted_from_a_partial_update() {
        let property = DevicePowerChanged {
            id: "5568ab93-2bef-4739-a667-8beb87898f78".to_string(),
            owner: owner(),
            power_state: None,
        };

        assert_eq!(map_device_power_changed(property, at()), vec![]);
    }
}
