use crate::domain::property::PropertyLocator;
use crate::domain::{Event, InitiatedBy, Number};
use crate::hue::domain::{MotionChanged, SensitivityChanged, SensitivityStatus};
use chrono::{DateTime, Utc};

pub fn map_motion_sensors_changed(property: MotionChanged, at: DateTime<Utc>) -> Vec<Event> {
    let mut events = Vec::<Event>::with_capacity(3);
    if let Some(enabled) = property.enabled {
        events.push(Event::BooleanPropertyChanged {
            device_id: property.owner.rid.to_string(),
            property_id: PropertyLocator::Name("enabled".to_string()),
            value: enabled,
            initiated_by: InitiatedBy::External,
            at,
            device_reached: true,
        });
    }

    if let Some(report) = property.motion.and_then(|m| m.motion_report) {
        events.push(Event::BooleanPropertyChanged {
            device_id: property.owner.rid.to_string(),
            property_id: PropertyLocator::Name("motion".to_string()),
            value: report.motion,
            initiated_by: InitiatedBy::External,
            at,
            device_reached: true,
        });
        events.push(Event::DateTimePropertyChanged {
            device_id: property.owner.rid.to_string(),
            property_id: PropertyLocator::Name("motionLastChanged".to_string()),
            value: Some(report.changed),
            initiated_by: InitiatedBy::External,
            at,
            device_reached: true,
        })
    }

    if let Some(SensitivityChanged { status, sensitivity: Some(sensitivity) }) = property.sensitivity {
        // The bridge re-announces the target value with status "changing" while it propagates to the
        // (battery-powered) physical sensor; only apply it once the sensor has confirmed the change.
        if matches!(status, Some(SensitivityStatus::Set)) {
            events.push(Event::NumberPropertyChanged {
                device_id: property.owner.rid.to_string(),
                property_id: PropertyLocator::Name("sensitivity".to_string()),
                value: Some(Number::PositiveInt(sensitivity)),
                initiated_by: InitiatedBy::External,
                at,
                device_reached: true,
            });
        }
    }

    events
}

#[cfg(test)]
mod tests {
    use crate::domain::Event::{BooleanPropertyChanged, DateTimePropertyChanged, NumberPropertyChanged};
    use crate::domain::InitiatedBy;
    use crate::domain::Number::PositiveInt;
    use crate::domain::property::PropertyLocator;
    use crate::hue::domain::{
        HueOwner, Motion, MotionChanged, MotionReport, MotionType, SensitivityChanged, SensitivityStatus,
    };
    use crate::hue::map_motion_sensors_changed::map_motion_sensors_changed;
    use chrono::{DateTime, TimeZone, Utc};

    fn at() -> DateTime<Utc> {
        "2026-12-07T21:00:00Z".parse().unwrap()
    }

    fn owner() -> HueOwner {
        HueOwner { rid: "84a3be14-5d90-4165-ac64-818b7981bb32".to_string(), rtype: "device".to_string() }
    }

    fn motion_changed() -> MotionChanged {
        MotionChanged {
            id: "42".to_string(),
            owner: owner(),
            enabled: None,
            motion: None,
            sensitivity: None,
            r#type: Some(MotionType::Motion),
        }
    }

    #[test]
    fn maps_no_changes() {
        let result = map_motion_sensors_changed(motion_changed(), at());
        assert_eq!(result.len(), 0);
    }

    #[test]
    fn maps_enabled_property() {
        let motion_changed = MotionChanged { enabled: Some(true), ..motion_changed() };

        let result = map_motion_sensors_changed(motion_changed, at());
        assert_eq!(result.len(), 1);
        assert_eq!(
            result[0],
            BooleanPropertyChanged {
                device_id: owner().rid,
                property_id: PropertyLocator::Name("enabled".to_string()),
                value: true,
                initiated_by: InitiatedBy::External,
                at: at(),
                device_reached: true,
            }
        );
    }

    #[test]
    fn maps_motion_report() {
        let changed = Utc.with_ymd_and_hms(2006, 9, 22, 12, 42, 59).unwrap();
        let motion_changed = MotionChanged {
            motion: Some(Motion { motion_report: Some(MotionReport { changed, motion: true }) }),
            ..motion_changed()
        };

        let result = map_motion_sensors_changed(motion_changed, at());
        assert_eq!(result.len(), 2);
        assert_eq!(
            result[0],
            BooleanPropertyChanged {
                device_id: owner().rid,
                property_id: PropertyLocator::Name("motion".to_string()),
                value: true,
                initiated_by: InitiatedBy::External,
                at: at(),
                device_reached: true,
            }
        );
        assert_eq!(
            result[1],
            DateTimePropertyChanged {
                device_id: owner().rid,
                property_id: PropertyLocator::Name("motionLastChanged".to_string()),
                value: Some(changed),
                initiated_by: InitiatedBy::External,
                at: at(),
                device_reached: true,
            }
        );
    }

    #[test]
    fn maps_sensitivity_when_confirmed() {
        let motion_changed = MotionChanged {
            sensitivity: Some(SensitivityChanged { status: Some(SensitivityStatus::Set), sensitivity: Some(3) }),
            ..motion_changed()
        };

        let result = map_motion_sensors_changed(motion_changed, at());
        assert_eq!(result.len(), 1);
        assert_eq!(
            result[0],
            NumberPropertyChanged {
                device_id: owner().rid,
                property_id: PropertyLocator::Name("sensitivity".to_string()),
                value: Some(PositiveInt(3)),
                initiated_by: InitiatedBy::External,
                at: at(),
                device_reached: true,
            }
        );
    }

    #[test]
    fn ignores_sensitivity_while_changing() {
        let motion_changed = MotionChanged {
            sensitivity: Some(SensitivityChanged { status: Some(SensitivityStatus::Changing), sensitivity: Some(3) }),
            ..motion_changed()
        };

        let result = map_motion_sensors_changed(motion_changed, at());
        assert_eq!(result.len(), 0);
    }

    #[test]
    fn ignores_sensitivity_without_a_status() {
        let motion_changed = MotionChanged {
            sensitivity: Some(SensitivityChanged { status: None, sensitivity: Some(3) }),
            ..motion_changed()
        };

        let result = map_motion_sensors_changed(motion_changed, at());
        assert_eq!(result.len(), 0);
    }
}
