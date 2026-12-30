use crate::domain::property::{CartesianCoordinate, PropertyLocator};
use crate::domain::{Event, InitiatedBy, Number};
use crate::extensions::unsigned_ints_ext::MirekConversions;
use crate::hue::domain::LightChanged;
use chrono::{DateTime, Utc};
use tracing::warn;

pub fn map_light_changed_property(property: LightChanged, initiated_by: InitiatedBy, at: DateTime<Utc>) -> Vec<Event> {
    let mut events = Vec::<Event>::with_capacity(4);
    if let Some(on) = property.on {
        events.push(Event::BooleanPropertyChanged {
            device_id: property.owner.rid.to_string(),
            property_id: PropertyLocator::Name("on".to_string()),
            value: on.on,
            initiated_by,
            at,
            device_reached: true,
        });
    }

    if let Some(dimming) = property.dimming {
        events.push(Event::NumberPropertyChanged {
            device_id: property.owner.rid.to_string(),
            property_id: PropertyLocator::Name("brightness".to_string()),
            value: Some(Number::Float(dimming.brightness)),
            initiated_by,
            at,
            device_reached: true,
        });
    }

    if let Some(color_temperature) = property.color_temperature {
        if color_temperature.mirek_valid
            && let Some(mirek) = color_temperature.mirek
        {
            let clamped = mirek.clamp(153, 500);
            if clamped != mirek {
                warn!("⚠️ Mirek value of '{mirek}' is out of range [153, 500], clamping to '{clamped}'")
            }
            events.push(Event::NumberPropertyChanged {
                device_id: property.owner.rid.to_string(),
                property_id: PropertyLocator::Name("colorTemperature".to_string()),
                value: Some(Number::PositiveInt(clamped.mirek_to_kelvin())),
                initiated_by,
                at,
                device_reached: true,
            });
        }
    }

    if let Some(color) = property.color {
        events.push(Event::ColorPropertyChanged {
            device_id: property.owner.rid.to_string(),
            property_id: PropertyLocator::Name("color".to_string()),
            xy: CartesianCoordinate::new(color.xy.x, color.xy.y),
            gamut: color.gamut.map(|mut g| g.take_gamut()),
            initiated_by,
            at,
            device_reached: true,
        });
    }

    if let Some(status) = property.effects_v2.and_then(|effects| effects.status) {
        let stopped = status.effect.as_deref() == Some("no_effect");
        if let Some(effect) = status.effect {
            events.push(Event::EnumPropertyChanged {
                device_id: property.owner.rid.to_string(),
                property_id: PropertyLocator::Name("effect".to_string()),
                value: Some(effect),
                initiated_by,
                at,
                device_reached: true,
            });
        }

        // Hue's speed runs from 0 to 1, and is only known while an effect plays
        let speed = status.parameters.and_then(|parameters| parameters.speed).map(|speed| Number::Float(speed * 100.0));
        if speed.is_some() || stopped {
            events.push(Event::NumberPropertyChanged {
                device_id: property.owner.rid.to_string(),
                property_id: PropertyLocator::Name("effectSpeed".to_string()),
                value: speed,
                initiated_by,
                at,
                device_reached: true,
            });
        }
    }

    events
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::DispatchId;
    use crate::domain::Event::{BooleanPropertyChanged, ColorPropertyChanged, NumberPropertyChanged};
    use crate::domain::Number::{Float, PositiveInt};
    use crate::domain::property::Gamut;
    use crate::hue::domain::{ChangedColor, ChangedColorTemperature, ColorGamut, Dimming, HueOwner, On, Xy};
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use serde_json::json;

    fn at() -> DateTime<Utc> {
        "2026-12-07T21:00:00Z".parse().unwrap()
    }

    #[test]
    fn maps_no_changes() {
        let light_changed = LightChanged {
            id: "42".to_string(),
            owner: HueOwner { rid: "84a3be14-5d90-4165-ac64-818b7981bb32".to_string(), rtype: "device".to_string() },
            on: None,
            dimming: None,
            color_temperature: None,
            color: None,
            effects_v2: None,
        };

        let result = map_light_changed_property(light_changed, InitiatedBy::Hearth(DispatchId::new()), at());
        assert_eq!(result.len(), 0);
    }

    #[test]
    fn maps_on_property() {
        let dispatch_id = DispatchId::new();
        let light_changed = LightChanged {
            id: "42".to_string(),
            owner: HueOwner { rid: "84a3be14-5d90-4165-ac64-818b7981bb32".to_string(), rtype: "device".to_string() },
            on: Some(On { on: true }),
            dimming: None,
            color_temperature: None,
            color: None,
            effects_v2: None,
        };

        let result = map_light_changed_property(light_changed, InitiatedBy::Hearth(dispatch_id), at());
        assert_eq!(result.len(), 1);
        assert_eq!(
            result[0],
            BooleanPropertyChanged {
                device_id: "84a3be14-5d90-4165-ac64-818b7981bb32".to_string(),
                property_id: PropertyLocator::Name("on".to_string()),
                value: true,
                initiated_by: InitiatedBy::Hearth(dispatch_id),
                at: at(),
                device_reached: true,
            }
        );
    }

    #[test]
    fn maps_dimming_property() {
        let dispatch_id = DispatchId::new();
        let light_changed = LightChanged {
            id: "42".to_string(),
            owner: HueOwner { rid: "84a3be14-5d90-4165-ac64-818b7981bb32".to_string(), rtype: "device".to_string() },
            on: None,
            dimming: Some(Dimming { brightness: 20.8, min_dim_level: None }),
            color_temperature: None,
            color: None,
            effects_v2: None,
        };

        let result = map_light_changed_property(light_changed, InitiatedBy::Hearth(dispatch_id), at());
        assert_eq!(result.len(), 1);
        assert_eq!(
            result[0],
            NumberPropertyChanged {
                device_id: "84a3be14-5d90-4165-ac64-818b7981bb32".to_string(),
                property_id: PropertyLocator::Name("brightness".to_string()),
                value: Some(Float(20.8)),
                initiated_by: InitiatedBy::Hearth(dispatch_id),
                at: at(),
                device_reached: true,
            }
        );
    }

    #[test]
    fn maps_color_temperature_property() {
        let dispatch_id = DispatchId::new();
        let light_changed = LightChanged {
            id: "42".to_string(),
            owner: HueOwner { rid: "84a3be14-5d90-4165-ac64-818b7981bb32".to_string(), rtype: "device".to_string() },
            on: None,
            dimming: None,
            color_temperature: Some(ChangedColorTemperature { mirek: Some(153), mirek_valid: true }),
            color: None,
            effects_v2: None,
        };

        let result = map_light_changed_property(light_changed, InitiatedBy::Hearth(dispatch_id), at());
        assert_eq!(result.len(), 1);
        assert_eq!(
            result[0],
            NumberPropertyChanged {
                device_id: "84a3be14-5d90-4165-ac64-818b7981bb32".to_string(),
                property_id: PropertyLocator::Name("colorTemperature".to_string()),
                value: Some(PositiveInt(6535)),
                initiated_by: InitiatedBy::Hearth(dispatch_id),
                at: at(),
                device_reached: true,
            }
        );
    }

    #[test]
    fn ignores_color_temperature_if_mirek_is_invalid() {
        let light_changed = LightChanged {
            id: "42".to_string(),
            owner: HueOwner { rid: "84a3be14-5d90-4165-ac64-818b7981bb32".to_string(), rtype: "device".to_string() },
            on: None,
            dimming: None,
            color_temperature: Some(ChangedColorTemperature { mirek: Some(100), mirek_valid: false }),
            color: None,
            effects_v2: None,
        };

        let result = map_light_changed_property(light_changed, InitiatedBy::Hearth(DispatchId::new()), at());
        assert_eq!(result.len(), 0);
    }

    #[rstest]
    #[case::mirek_too_small(152, 6535)]
    #[case::mirek_too_big(501, 2000)]
    fn ignores_color_temperature_if_mirek_is_out_of_bounds(#[case] mirek: u64, #[case] expected_kelvin: u64) {
        let dispatch_id = DispatchId::new();
        let light_changed = LightChanged {
            id: "42".to_string(),
            owner: HueOwner { rid: "84a3be14-5d90-4165-ac64-818b7981bb32".to_string(), rtype: "device".to_string() },
            on: None,
            dimming: None,
            color_temperature: Some(ChangedColorTemperature { mirek: Some(mirek), mirek_valid: true }),
            color: None,
            effects_v2: None,
        };

        let result = map_light_changed_property(light_changed, InitiatedBy::Hearth(dispatch_id), at());
        assert_eq!(result.len(), 1);
        assert_eq!(
            result[0],
            NumberPropertyChanged {
                device_id: "84a3be14-5d90-4165-ac64-818b7981bb32".to_string(),
                property_id: PropertyLocator::Name("colorTemperature".to_string()),
                value: Some(PositiveInt(expected_kelvin)),
                initiated_by: InitiatedBy::Hearth(dispatch_id),
                at: at(),
                device_reached: true,
            }
        );
    }

    #[test]
    fn maps_color_property() {
        let light_changed = LightChanged {
            id: "42".to_string(),
            owner: HueOwner { rid: "84a3be14-5d90-4165-ac64-818b7981bb32".to_string(), rtype: "device".to_string() },
            on: None,
            dimming: None,
            color_temperature: None,
            color: Some(ChangedColor {
                xy: Xy { x: 0.0, y: 0.0 },
                gamut: Some(ColorGamut {
                    red: Xy { x: 0.1, y: 0.2 },
                    green: Xy { x: 0.3, y: 0.4 },
                    blue: Xy { x: 0.5, y: 0.6 },
                }),
            }),
            effects_v2: None,
        };

        let result = map_light_changed_property(light_changed, InitiatedBy::External, at());
        assert_eq!(result.len(), 1);
        assert_eq!(
            result[0],
            ColorPropertyChanged {
                device_id: "84a3be14-5d90-4165-ac64-818b7981bb32".to_string(),
                property_id: PropertyLocator::Name("color".to_string()),
                xy: CartesianCoordinate::new(0.0, 0.0),
                gamut: Some(Gamut::new(
                    CartesianCoordinate::new(0.1, 0.2),
                    CartesianCoordinate::new(0.3, 0.4),
                    CartesianCoordinate::new(0.5, 0.6)
                )),
                initiated_by: InitiatedBy::External,
                at: at(),
                device_reached: true,
            }
        );
    }

    #[test]
    fn passes_initiated_by_to_every_event() {
        let light_changed = LightChanged {
            id: "42".to_string(),
            owner: HueOwner { rid: "84a3be14-5d90-4165-ac64-818b7981bb32".to_string(), rtype: "device".to_string() },
            on: Some(On { on: true }),
            dimming: Some(Dimming { brightness: 50.0, min_dim_level: None }),
            color_temperature: Some(ChangedColorTemperature { mirek: Some(300), mirek_valid: true }),
            color: Some(ChangedColor { xy: Xy { x: 0.0, y: 0.0 }, gamut: None }),
            effects_v2: None,
        };

        let events = map_light_changed_property(light_changed, InitiatedBy::External, at());

        assert_eq!(events.len(), 4);
        for event in events {
            let initiated_by = match event {
                BooleanPropertyChanged { initiated_by, .. }
                | NumberPropertyChanged { initiated_by, .. }
                | ColorPropertyChanged { initiated_by, .. } => initiated_by,
                other => panic!("unexpected event: {other:?}"),
            };
            assert_eq!(initiated_by, InitiatedBy::External);
        }
    }

    #[test]
    fn maps_a_started_effect() {
        let light_changed = effects_changed(json!({ "status": { "effect": "fire" } }));

        let result = map_light_changed_property(light_changed, InitiatedBy::External, at());

        assert_eq!(result, vec![effect_changed("fire")]);
    }

    #[test]
    fn maps_the_speed_of_an_effect() {
        let light_changed = effects_changed(json!({
            "status": {
                "parameters": {
                    "color": { "xy": { "x": 0.4932, "y": 0.415 } },
                    "color_temperature": { "mirek": 430, "mirek_valid": true },
                    "speed": 0.5
                }
            }
        }));

        let result = map_light_changed_property(light_changed, InitiatedBy::External, at());

        assert_eq!(result, vec![effect_speed_changed(Some(Float(50.0)))]);
    }

    #[test]
    fn maps_a_stopped_effect_without_a_speed() {
        let light_changed = effects_changed(json!({ "status": { "effect": "no_effect", "parameters": null } }));

        let result = map_light_changed_property(light_changed, InitiatedBy::External, at());

        assert_eq!(result, vec![effect_changed("no_effect"), effect_speed_changed(None)]);
    }

    #[rstest]
    #[case::without_status(json!({}))]
    #[case::without_effect_and_parameters(json!({ "status": {} }))]
    #[case::with_only_a_color(json!({ "status": { "parameters": { "color": { "xy": { "x": 0.17, "y": 0.7 } } } } }))]
    fn maps_no_effect_changes(#[case] effects: serde_json::Value) {
        let light_changed = effects_changed(effects);

        let result = map_light_changed_property(light_changed, InitiatedBy::External, at());

        assert_eq!(result.len(), 0);
    }

    fn effects_changed(effects: serde_json::Value) -> LightChanged {
        serde_json::from_value(json!({
            "id": "42",
            "owner": { "rid": "84a3be14-5d90-4165-ac64-818b7981bb32", "rtype": "device" },
            "effects_v2": effects,
        }))
        .unwrap()
    }

    fn effect_changed(effect: &str) -> Event {
        Event::EnumPropertyChanged {
            device_id: "84a3be14-5d90-4165-ac64-818b7981bb32".to_string(),
            property_id: PropertyLocator::Name("effect".to_string()),
            value: Some(effect.to_string()),
            initiated_by: InitiatedBy::External,
            at: at(),
            device_reached: true,
        }
    }

    fn effect_speed_changed(speed: Option<Number>) -> Event {
        NumberPropertyChanged {
            device_id: "84a3be14-5d90-4165-ac64-818b7981bb32".to_string(),
            property_id: PropertyLocator::Name("effectSpeed".to_string()),
            value: speed,
            initiated_by: InitiatedBy::External,
            at: at(),
            device_reached: true,
        }
    }
}
