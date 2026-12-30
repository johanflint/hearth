use crate::domain::property::{
    BooleanProperty, CartesianCoordinate, ColorProperty, EnumProperty, NumberProperty, Property, PropertyError,
    PropertyType, Unit,
};
use crate::domain::{Device, DeviceType};
use crate::extensions::unsigned_ints_ext::MirekConversions;
use crate::hue::domain::{DeviceGet, LightGet};
use crate::hue::integration::ID;
use std::collections::HashMap;
use thiserror::Error;

pub fn map_lights(
    lights: Vec<LightGet>,
    device_map: &mut HashMap<String, DeviceGet>,
) -> Result<Vec<Device>, MapLightsError> {
    lights
        .into_iter()
        .map(|light| {
            let device_get = device_map
                .remove(&light.owner.rid)
                .ok_or(MapLightsError::UnknownDevice { device_id: light.owner.rid })?;

            let mut properties = HashMap::with_capacity(6);

            let on_property: Box<dyn Property> = Box::new(BooleanProperty::new(
                "on".to_string(),
                PropertyType::On,
                false,
                Some(light.id.clone()),
                light.on.on,
            ));
            properties.insert(on_property.name().to_owned(), on_property);

            if let Some(dimming) = light.dimming {
                let brightness_property: Box<dyn Property> = Box::new(
                    NumberProperty::builder("brightness".to_string(), PropertyType::Brightness, false)
                        .external_id(light.id.clone())
                        .unit(Unit::Percentage)
                        .float(Some(dimming.brightness), dimming.min_dim_level.or(Some(0.0)), Some(100.0))
                        .build(),
                );
                properties.insert(brightness_property.name().to_owned(), brightness_property);
            }

            if let Some(temperature) = light.color_temperature {
                let mirek_value = temperature.mirek.unwrap_or(temperature.mirek_schema.mirek_minimum);

                let color_temperature_property: Box<dyn Property> = Box::new(
                    NumberProperty::builder("colorTemperature".to_string(), PropertyType::ColorTemperature, false)
                        .external_id(light.id.clone())
                        .unit(Unit::Kelvin)
                        .positive_int(
                            Some(mirek_value.max(temperature.mirek_schema.mirek_minimum).mirek_to_kelvin()),
                            Some(temperature.mirek_schema.mirek_maximum.mirek_to_kelvin()), // Not a bug: mirek is inverse to K
                            Some(temperature.mirek_schema.mirek_minimum.mirek_to_kelvin()),
                        )
                        .build(),
                );

                properties.insert(color_temperature_property.name().to_owned(), color_temperature_property);
            }

            if let Some(color) = light.color {
                let color_property: Box<dyn Property> = Box::new(ColorProperty::new(
                    "color".to_string(),
                    PropertyType::Color,
                    false,
                    Some(light.id.clone()),
                    CartesianCoordinate::new(color.xy.x, color.xy.y),
                    color.gamut.map(|mut g| g.take_gamut()),
                ));
                properties.insert(color_property.name().to_owned(), color_property);
            }

            if let Some(effects) = light.effects_v2 {
                let effect_property: Box<dyn Property> = Box::new(
                    EnumProperty::new(
                        "effect".to_string(),
                        PropertyType::Effect,
                        false,
                        Some(light.id.clone()),
                        Some(effects.status.effect),
                        effects.status.effect_values,
                    )
                    .map_err(|source| MapLightsError::InvalidEffectProperty { light_id: light.id.clone(), source })?,
                );
                properties.insert(effect_property.name().to_owned(), effect_property);

                // Hue's speed runs from 0 to 1, and is only known while an effect plays
                let speed = effects.status.parameters.map(|parameters| parameters.speed * 100.0);
                let effect_speed_property: Box<dyn Property> = Box::new(
                    NumberProperty::builder("effectSpeed".to_string(), PropertyType::EffectSpeed, false)
                        .external_id(light.id.clone())
                        .unit(Unit::Percentage)
                        .float(speed, Some(0.0), Some(100.0))
                        .build(),
                );
                properties.insert(effect_speed_property.name().to_owned(), effect_speed_property);
            }

            Ok(Device {
                id: device_get.id,
                r#type: DeviceType::Light,
                manufacturer: device_get.product_data.manufacturer_name,
                model_id: device_get.product_data.model_id,
                product_name: device_get.product_data.product_name,
                software_version: Some(device_get.product_data.software_version),
                name: device_get.metadata.name,
                claimable: true,
                properties,
                last_seen: None,
                external_id: None,
                address: None,
                controller_id: Some(ID),
            })
        })
        .collect()
}

#[derive(Error, Debug)]
pub enum MapLightsError {
    #[error("unknown device '{device_id}'")]
    UnknownDevice { device_id: String },
    #[error("invalid effect property for light '{light_id}': {source}")]
    InvalidEffectProperty {
        light_id: String,
        #[source]
        source: PropertyError,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::property::Gamut;
    use crate::hue::domain::{HueResponse, Metadata, ProductData};
    use pretty_assertions::assert_eq;
    use serde_json::json;

    #[tokio::test]
    async fn test_map_lights() -> Result<(), MapLightsError> {
        let json = include_str!("../../tests/resources/hue_light_response.json");

        let response = serde_json::from_str::<HueResponse<LightGet>>(json).unwrap();

        let device_get = DeviceGet {
            id: "ab917a9a-a7d5-4853-9518-75909236a182".to_string(),
            product_data: ProductData {
                model_id: "LCT007".to_string(),
                manufacturer_name: "Signify Netherlands B.V.".to_string(),
                product_name: "Hue color lamp".to_string(),
                product_archetype: "sultan_bulb".to_string(),
                certified: false,
                software_version: "67.116.3".to_string(),
                hardware_platform_type: Some("100b-104".to_string()),
            },
            metadata: Metadata { name: "Lamp".to_string(), archetype: "sultan_bulb".to_string() },
        };

        let mut device_map = HashMap::from([(device_get.id.clone(), device_get)]);
        let result = map_lights(response.data, &mut device_map)?;

        let on_property: Box<dyn Property> = Box::new(BooleanProperty::new(
            "on".to_string(),
            PropertyType::On,
            false,
            Some("43e4f3a7-8b35-4b0c-a2ba-e6ca8f4c099b".to_string()),
            false,
        ));

        let brightness_property: Box<dyn Property> = Box::new(
            NumberProperty::builder("brightness".to_string(), PropertyType::Brightness, false)
                .external_id("43e4f3a7-8b35-4b0c-a2ba-e6ca8f4c099b".to_string())
                .unit(Unit::Percentage)
                .float(Some(58.89), Some(2.0), Some(100.0))
                .build(),
        );

        let color_temperature_property: Box<dyn Property> = Box::new(
            NumberProperty::builder("colorTemperature".to_string(), PropertyType::ColorTemperature, false)
                .external_id("43e4f3a7-8b35-4b0c-a2ba-e6ca8f4c099b".to_string())
                .unit(Unit::Kelvin)
                .positive_int(Some(6535), Some(2000), Some(6535))
                .build(),
        );

        let color_property: Box<dyn Property> = Box::new(ColorProperty::new(
            "color".to_string(),
            PropertyType::Color,
            false,
            Some("43e4f3a7-8b35-4b0c-a2ba-e6ca8f4c099b".to_string()),
            CartesianCoordinate::new(0.4851, 0.4331),
            Some(Gamut::new(
                CartesianCoordinate::new(0.675, 0.322),
                CartesianCoordinate::new(0.409, 0.518),
                CartesianCoordinate::new(0.167, 0.04),
            )),
        ));

        assert_eq!(
            result[0],
            Device {
                id: "ab917a9a-a7d5-4853-9518-75909236a182".to_string(),
                r#type: DeviceType::Light,
                manufacturer: "Signify Netherlands B.V.".to_string(),
                model_id: "LCT007".to_string(),
                product_name: "Hue color lamp".to_string(),
                software_version: Some("67.116.3".to_string()),
                name: "Lamp".to_string(),
                claimable: true,
                properties: HashMap::from([
                    (on_property.name().to_string(), on_property),
                    (brightness_property.name().to_string(), brightness_property),
                    (color_temperature_property.name().to_string(), color_temperature_property),
                    (color_property.name().to_string(), color_property),
                ]),
                last_seen: None,
                external_id: None,
                address: None,
                controller_id: Some("hue"),
            }
        );

        Ok(())
    }

    #[test]
    fn map_lights_maps_a_playing_effect_and_its_speed() -> Result<(), MapLightsError> {
        let light = light(Some(json!({
            "status": {
                "effect": "fire",
                "effect_values": ["no_effect", "candle", "fire"],
                "parameters": { "speed": 0.5 }
            }
        })));

        let devices = map_lights(vec![light], &mut device_map())?;

        let properties = &devices[0].properties;
        assert_eq!(&properties["effect"], &effect_property("fire"));
        assert_eq!(&properties["effectSpeed"], &effect_speed_property(Some(50.0)));
        Ok(())
    }

    #[test]
    fn map_lights_maps_no_effect_without_a_speed() -> Result<(), MapLightsError> {
        let light = light(Some(json!({
            "status": { "effect": "no_effect", "effect_values": ["no_effect", "candle", "fire"] }
        })));

        let devices = map_lights(vec![light], &mut device_map())?;

        let properties = &devices[0].properties;
        assert_eq!(&properties["effect"], &effect_property("no_effect"));
        assert_eq!(&properties["effectSpeed"], &effect_speed_property(None));
        Ok(())
    }

    #[test]
    fn map_lights_skips_the_effect_of_a_light_without_effects() -> Result<(), MapLightsError> {
        let light = light(None);

        let devices = map_lights(vec![light], &mut device_map())?;

        let properties = &devices[0].properties;
        assert!(!properties.contains_key("effect"));
        assert!(!properties.contains_key("effectSpeed"));
        Ok(())
    }

    #[test]
    fn map_lights_returns_an_error_for_an_effect_outside_its_values() {
        let light = light(Some(json!({
            "status": { "effect": "prism", "effect_values": ["no_effect", "candle", "fire"] }
        })));

        let result = map_lights(vec![light], &mut device_map());

        assert!(matches!(
            result,
            Err(MapLightsError::InvalidEffectProperty { light_id, .. }) if light_id == LIGHT_ID
        ));
    }

    const LIGHT_ID: &str = "43e4f3a7-8b35-4b0c-a2ba-e6ca8f4c099b";
    const DEVICE_ID: &str = "ab917a9a-a7d5-4853-9518-75909236a182";

    fn light(effects: Option<serde_json::Value>) -> LightGet {
        serde_json::from_value(json!({
            "id": LIGHT_ID,
            "owner": { "rid": DEVICE_ID, "rtype": "device" },
            "on": { "on": true },
            "effects_v2": effects,
        }))
        .unwrap()
    }

    fn device_map() -> HashMap<String, DeviceGet> {
        let device_get = DeviceGet {
            id: DEVICE_ID.to_string(),
            product_data: ProductData {
                model_id: "929003535301".to_string(),
                manufacturer_name: "Signify Netherlands B.V.".to_string(),
                product_name: "Hue OmniGlow".to_string(),
                product_archetype: "hue_omniglow".to_string(),
                certified: true,
                software_version: "1.0.0".to_string(),
                hardware_platform_type: None,
            },
            metadata: Metadata { name: "Bureau".to_string(), archetype: "hue_omniglow".to_string() },
        };
        HashMap::from([(device_get.id.clone(), device_get)])
    }

    fn effect_property(effect: &str) -> Box<dyn Property> {
        Box::new(
            EnumProperty::new(
                "effect".to_string(),
                PropertyType::Effect,
                false,
                Some(LIGHT_ID.to_string()),
                Some(effect.to_string()),
                vec!["no_effect".to_string(), "candle".to_string(), "fire".to_string()],
            )
            .unwrap(),
        )
    }

    fn effect_speed_property(speed: Option<f64>) -> Box<dyn Property> {
        Box::new(
            NumberProperty::builder("effectSpeed".to_string(), PropertyType::EffectSpeed, false)
                .external_id(LIGHT_ID.to_string())
                .unit(Unit::Percentage)
                .float(speed, Some(0.0), Some(100.0))
                .build(),
        )
    }
}
