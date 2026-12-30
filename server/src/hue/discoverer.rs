use crate::app_config::AppConfig;
use crate::domain::{Discovery, Gateway};
use crate::hue::domain::{
    ButtonGet, ContactGet, DeviceGet, DevicePowerGet, HueResponse, LightGet, LightLevelGet, MotionGet, RoomGet,
    TamperGet, TemperatureGet, ZigbeeConnectivityGet, ZoneGet,
};
use crate::hue::enrich_devices::enrich_devices;
use crate::hue::map_contact_sensors::{MapContactSensorsError, map_contact_sensors};
use crate::hue::map_lights::{MapLightsError, map_lights};
use crate::hue::map_motion_sensors::{MapMotionSensorsError, map_motion_sensors};
use crate::hue::map_remotes::{MapRemotesError, map_remotes};
use crate::hue::map_rooms::map_rooms;
use crate::hue::map_zones::{MapZonesError, map_zones};
use chrono::Utc;
use reqwest::{Client, StatusCode, Url};
use serde::de::DeserializeOwned;
use std::collections::{HashMap, HashSet};
use thiserror::Error;
use tracing::{debug, info, instrument, warn};

#[instrument(skip_all)]
pub async fn discover(client: &Client, config: &AppConfig) -> Result<Discovery, DiscoverError> {
    info!("Retrieving Hue devices...");
    let now = Utc::now();

    let hue_url = config.hue().url();
    let device_response = fetch_resources::<DeviceGet>(client, hue_url, "device").await?;
    info!("Retrieving Hue devices... OK, {} found", device_response.data.len());

    let light_response = fetch_resources::<LightGet>(client, hue_url, "light").await?;
    info!("Retrieving lights... OK, {} found", light_response.data.len());

    let motion_response = fetch_resources::<MotionGet>(client, hue_url, "motion").await?;
    info!("Retrieving motion sensors... OK, {} found", motion_response.data.len());

    let light_levels_response = fetch_resources::<LightLevelGet>(client, hue_url, "light_level").await?;
    debug!("Retrieving lights levels... OK, {} found", light_levels_response.data.len()); // Using debug as these aren't devices but services

    let temperature_response = fetch_resources::<TemperatureGet>(client, hue_url, "temperature").await?;
    debug!("Retrieving temperature sensors... OK, {} found", temperature_response.data.len()); // Using debug as these aren't devices but services

    let button_response = fetch_resources::<ButtonGet>(client, hue_url, "button").await?;
    // Count the devices, not the buttons that button_response contains
    let remotes: HashSet<&str> = button_response.data.iter().map(|b| b.owner.rid.as_str()).collect();
    info!("Retrieving remotes... OK, {} found", remotes.len());

    let contact_response = fetch_resources::<ContactGet>(client, hue_url, "contact").await?;
    info!("Retrieving contact sensors... OK, {} found", contact_response.data.len());

    let tamper_response = fetch_resources::<TamperGet>(client, hue_url, "tamper").await?;
    debug!("Retrieving tamper states... OK, {} found", tamper_response.data.len());

    let zigbee_connectivity_response =
        fetch_resources::<ZigbeeConnectivityGet>(client, hue_url, "zigbee_connectivity").await?;
    debug!("Retrieving zigbee connectivity... OK, {} found", zigbee_connectivity_response.data.len());

    let device_power_response = fetch_resources::<DevicePowerGet>(client, hue_url, "device_power").await?;
    debug!("Retrieving device power... OK, {} found", device_power_response.data.len());

    let room_response = fetch_resources::<RoomGet>(client, hue_url, "room").await?;
    info!("Retrieving rooms... OK, {} found", room_response.data.len());

    let zones_response = fetch_resources::<ZoneGet>(client, hue_url, "zone").await?;
    info!("Retrieving zones... OK, {} found", zones_response.data.len());

    let light_device_ids: HashSet<String> = light_response.data.iter().map(|light| light.owner.rid.clone()).collect();
    let groups = map_rooms(room_response.data, &light_device_ids);
    let zones = map_zones(zones_response.data, &light_response.data)?;

    let mut device_map = device_response.data.into_iter().map(|device| (device.id.clone(), device)).collect();

    let gateways = map_bridge(&mut device_map, hue_url).into_iter().collect();
    let mut devices = vec![];
    let lights = map_lights(light_response.data, &mut device_map)?;
    let motion_sensors = map_motion_sensors(
        motion_response.data,
        light_levels_response.data,
        temperature_response.data,
        &mut device_map,
    )?;
    let buttons = map_remotes(button_response.data, &mut device_map)?;
    let contact_sensors = map_contact_sensors(contact_response.data, tamper_response.data, &mut device_map)?;

    devices.extend(lights);
    devices.extend(motion_sensors);
    devices.extend(buttons);
    devices.extend(contact_sensors);

    // Enrich the devices with connectivity information
    enrich_devices(zigbee_connectivity_response.data, device_power_response.data, &mut devices, now);

    if !device_map.is_empty() {
        log_unmapped_devices(&device_map);
    }

    Ok(Discovery { devices, groups, zones, gateways })
}

fn map_bridge(device_map: &mut HashMap<String, DeviceGet>, hue_url: &str) -> Option<Gateway> {
    let id = device_map
        .values()
        .find(|d| d.product_data.product_archetype == "bridge_v2" || d.product_data.product_archetype == "bridge_v3")?
        .id
        .clone();
    let bridge = device_map.remove(&id)?;
    Some(Gateway {
        id: bridge.id,
        name: bridge.metadata.name,
        manufacturer: bridge.product_data.manufacturer_name,
        model_id: bridge.product_data.model_id,
        product_name: bridge.product_data.product_name,
        software_version: Some(bridge.product_data.software_version),
        address: Url::parse(hue_url).ok().and_then(|url| url.host_str().map(str::to_string)),
    })
}

async fn fetch_resources<T>(client: &Client, hue_url: &str, name: &'static str) -> Result<HueResponse<T>, DiscoverError>
where
    T: DeserializeOwned,
{
    let response = client
        .get(format!("{}/clip/v2/resource/{}", hue_url, name))
        .send()
        .await?
        .error_for_status()
        .map_err(to_discover_error)?;

    Ok(response.json::<HueResponse<T>>().await?)
}

fn to_discover_error(e: reqwest::Error) -> DiscoverError {
    if let (Some(status), Some(url)) = (e.status(), e.url()) {
        DiscoverError::UnexpectedResponse(status, url.to_string())
    } else {
        DiscoverError::ClientError(e)
    }
}

#[instrument(skip_all)]
fn log_unmapped_devices(device_map: &HashMap<String, DeviceGet>) {
    let unmapped_devices = device_map
        .values()
        .map(|d| {
            format!("- {} {} '{}'", d.product_data.manufacturer_name, d.product_data.product_name, d.metadata.name)
        })
        .collect::<Vec<String>>()
        .join("\n");
    warn!("⚠️ Ignored {} unsupported Hue devices:\n{}", device_map.len(), unmapped_devices);
}

#[derive(Error, Debug)]
pub enum DiscoverError {
    #[error("client error: {0}")]
    ClientError(#[from] reqwest::Error),
    #[error("unexpected status code {0} when calling {1}")]
    UnexpectedResponse(StatusCode, String),
    #[error(transparent)]
    MapLights(#[from] MapLightsError),
    #[error(transparent)]
    MapMotionSensors(#[from] MapMotionSensorsError),
    #[error(transparent)]
    MapRemotes(#[from] MapRemotesError),
    #[error(transparent)]
    MapContactSensors(#[from] MapContactSensorsError),
    #[error(transparent)]
    MapZones(#[from] MapZonesError),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_config::AppConfigBuilder;
    use crate::domain::property::{
        BooleanProperty, DateTimeProperty, EnumProperty, NumberProperty, Property, PropertyType, Unit,
    };
    use crate::domain::{BatteryState, Connectivity, ContactState, Device, DeviceType, Group, Owner, Zone};
    use crate::hue::client::new_client;
    use crate::hue::domain::{Metadata, ProductData};
    use crate::hue::integration::ID;
    use chrono::{TimeZone, Timelike, Utc};
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use std::collections::{BTreeSet, HashMap};
    use strum::IntoEnumIterator;

    fn connectivity_property(status: &str) -> Box<dyn Property> {
        let allowed_connectivity_values: Vec<String> = Connectivity::iter().map(|c| c.to_string()).collect();
        Box::new(
            EnumProperty::new(
                "connectivity".to_string(),
                PropertyType::Connectivity,
                true,
                None,
                Some(status.to_string()),
                allowed_connectivity_values.clone(),
            )
            .unwrap(),
        )
    }

    fn battery_level_property(battery_level: Option<u64>) -> Box<dyn Property> {
        Box::new(
            NumberProperty::builder("batteryLevel".to_string(), PropertyType::BatteryLevel, true)
                .unit(Unit::Percentage)
                .positive_int(battery_level, Some(0), Some(100))
                .build(),
        )
    }

    fn battery_state_property(state: Option<&str>) -> Box<dyn Property> {
        let allowed_battery_state_values: Vec<String> = BatteryState::iter().map(|s| s.to_string()).collect();
        Box::new(
            EnumProperty::new(
                "batteryState".to_string(),
                PropertyType::BatteryState,
                true,
                None,
                state.map(str::to_string),
                allowed_battery_state_values,
            )
            .unwrap(),
        )
    }

    #[tokio::test]
    async fn discover_returns_mapped_devices() -> Result<(), DiscoverError> {
        let mut server = mockito::Server::new_async().await;

        let mock = server
            .mock("GET", "/clip/v2/resource/device")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(include_str!("../../tests/resources/hue_device_response.json"))
            .match_header("hue-application-key", "key")
            .create_async()
            .await;

        server
            .mock("GET", "/clip/v2/resource/light")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(include_str!("../../tests/resources/hue_light_simplified_response.json"))
            .create_async()
            .await;

        server
            .mock("GET", "/clip/v2/resource/motion")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(include_str!("../../tests/resources/hue_motion_simplified_response.json"))
            .create_async()
            .await;

        server
            .mock("GET", "/clip/v2/resource/light_level")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(include_str!("../../tests/resources/hue_light_level_simplified_response.json"))
            .create_async()
            .await;

        server
            .mock("GET", "/clip/v2/resource/temperature")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(include_str!("../../tests/resources/hue_temperature_simplified_response.json"))
            .create_async()
            .await;

        server
            .mock("GET", "/clip/v2/resource/button")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(include_str!("../../tests/resources/hue_button_simplified_response.json"))
            .create_async()
            .await;

        server
            .mock("GET", "/clip/v2/resource/contact")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(include_str!("../../tests/resources/hue_contact_simplified_response.json"))
            .create_async()
            .await;

        server
            .mock("GET", "/clip/v2/resource/tamper")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(include_str!("../../tests/resources/hue_tamper_simplified_response.json"))
            .create_async()
            .await;

        server
            .mock("GET", "/clip/v2/resource/zigbee_connectivity")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(include_str!("../../tests/resources/hue_zigbee_connectivity_simplified_response.json"))
            .create_async()
            .await;

        server
            .mock("GET", "/clip/v2/resource/device_power")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(include_str!("../../tests/resources/hue_device_power_simplified_response.json"))
            .create_async()
            .await;

        server
            .mock("GET", "/clip/v2/resource/room")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(include_str!("../../tests/resources/hue_room_simplified_response.json"))
            .create_async()
            .await;

        server
            .mock("GET", "/clip/v2/resource/zone")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(include_str!("../../tests/resources/hue_zone_simplified_response.json"))
            .create_async()
            .await;

        let app_config = AppConfigBuilder::new().hue_url(server.url()).build();
        let client = new_client(&app_config).unwrap();

        let before = Utc::now();
        let response = discover(&client, &app_config).await?;
        let after = Utc::now();

        let last_seen = response.devices[0].last_seen.expect("a connected device is seen");
        assert!(before <= last_seen && last_seen <= after, "got {last_seen}");

        let on_property: Box<dyn Property> = Box::new(BooleanProperty::new(
            "on".to_string(),
            PropertyType::On,
            false,
            Some("703c7167-ff79-4fd4-a3d9-635b3f237a4f".to_string()),
            false,
        ));

        let effect_property: Box<dyn Property> = Box::new(
            EnumProperty::new(
                "effect".to_string(),
                PropertyType::Effect,
                false,
                Some("703c7167-ff79-4fd4-a3d9-635b3f237a4f".to_string()),
                Some("no_effect".to_string()),
                vec!["no_effect".to_string(), "candle".to_string()],
            )
            .unwrap(),
        );

        let effect_speed_property: Box<dyn Property> = Box::new(
            NumberProperty::builder("effectSpeed".to_string(), PropertyType::EffectSpeed, false)
                .external_id("703c7167-ff79-4fd4-a3d9-635b3f237a4f".to_string())
                .unit(Unit::Percentage)
                .float(None, Some(0.0), Some(100.0))
                .build(),
        );

        let enabled_property: Box<dyn Property> = Box::new(BooleanProperty::new(
            "enabled".to_string(),
            PropertyType::Enabled,
            false,
            Some("0af9eb8a-f38f-427c-b819-0c6850f55fe9".to_string()),
            false,
        ));

        let motion_property: Box<dyn Property> = Box::new(BooleanProperty::new(
            "motion".to_string(),
            PropertyType::Motion,
            true,
            Some("0af9eb8a-f38f-427c-b819-0c6850f55fe9".to_string()),
            false,
        ));

        let motion_last_changed_property: Box<dyn Property> = Box::new(DateTimeProperty::new(
            "motionLastChanged".to_string(),
            PropertyType::MotionLastChanged,
            true,
            None,
            Some(Utc.with_ymd_and_hms(2026, 9, 19, 19, 53, 59).unwrap().with_nanosecond(108_000_000).unwrap()),
        ));

        let sensitivity_property: Box<dyn Property> = Box::new(
            NumberProperty::builder("sensitivity".to_string(), PropertyType::MotionSensitivity, false)
                .external_id("0af9eb8a-f38f-427c-b819-0c6850f55fe9".to_string())
                .unit(Unit::None)
                .positive_int(Some(2), Some(0), Some(4))
                .build(),
        );

        let illuminance_property: Box<dyn Property> = Box::new(
            NumberProperty::builder("illuminance".to_string(), PropertyType::Illuminance, true)
                .unit(Unit::Lux)
                .float(Some(36.257679024119625), Some(0.0), None)
                .build(),
        );

        let illuminance_last_changed_property: Box<dyn Property> = Box::new(DateTimeProperty::new(
            "illuminanceLastChanged".to_string(),
            PropertyType::IlluminanceLastChanged,
            true,
            None,
            Some("2026-09-23T15:37:20.001Z".parse().unwrap()),
        ));

        let temperature_property: Box<dyn Property> = Box::new(
            NumberProperty::builder("temperature".to_string(), PropertyType::Temperature, true)
                .unit(Unit::DegreesCelsius)
                .float(Some(21.34), None, None)
                .build(),
        );

        let temperature_last_changed_property: Box<dyn Property> = Box::new(DateTimeProperty::new(
            "temperatureLastChanged".to_string(),
            PropertyType::TemperatureLastChanged,
            true,
            None,
            Some("2026-09-23T15:37:21.003Z".parse().unwrap()),
        ));

        let button_property: Box<dyn Property> = Box::new(
            EnumProperty::new(
                "button1".to_string(),
                PropertyType::Button,
                true,
                Some("f72e36a1-50e1-4d01-9c04-c9d44327285e".to_string()),
                Some("short_release".to_string()),
                vec![
                    "initial_press".to_string(),
                    "repeat".to_string(),
                    "short_release".to_string(),
                    "long_release".to_string(),
                    "long_press".to_string(),
                ],
            )
            .unwrap(),
        );

        let button_last_changed_property: Box<dyn Property> = Box::new(DateTimeProperty::new(
            "button1LastChanged".to_string(),
            PropertyType::ButtonLastChanged,
            true,
            Some("f72e36a1-50e1-4d01-9c04-c9d44327285e".to_string()),
            Some("2026-09-20T18:36:08.948Z".parse().unwrap()),
        ));

        let contact_property: Box<dyn Property> = Box::new(
            EnumProperty::new(
                "contact".to_string(),
                PropertyType::ContactSensor,
                true,
                Some("6d8f3b41-5b3c-4a52-8d1a-9f1b6a0c7e21".to_string()),
                Some("open".to_string()),
                ContactState::iter().map(|s| s.to_string()).collect(),
            )
            .unwrap(),
        );

        let contact_last_changed_property: Box<dyn Property> = Box::new(DateTimeProperty::new(
            "contactLastChanged".to_string(),
            PropertyType::ContactSensorLastChanged,
            true,
            None,
            Some("2026-09-23T15:37:22.004Z".parse().unwrap()),
        ));

        let tampered_property: Box<dyn Property> = Box::new(BooleanProperty::new(
            "tampered".to_string(),
            PropertyType::Tampered,
            true,
            Some("3b7e1c94-2f6a-4d8e-9c15-7a0d4e8b6f32".to_string()),
            false,
        ));

        let tampered_last_changed_property: Box<dyn Property> = Box::new(DateTimeProperty::new(
            "tamperedLastChanged".to_string(),
            PropertyType::TamperedLastChanged,
            true,
            None,
            Some("2026-09-23T15:41:08.512Z".parse().unwrap()),
        ));

        mock.assert();
        assert_eq!(response.devices.len(), 4);
        assert_eq!(
            response.devices[0],
            Device {
                id: "079e0321-7e18-46bc-bc16-fcbc3dd09e30".to_string(),
                r#type: DeviceType::Light,
                manufacturer: "Signify Netherlands B.V.".to_string(),
                model_id: "LWA004".to_string(),
                product_name: "Hue filament bulb".to_string(),
                software_version: Some("1.122.2".to_string()),
                name: "Woonkamer".to_string(),
                claimable: true,
                properties: HashMap::from([
                    (on_property.name().to_string(), on_property),
                    (effect_property.name().to_string(), effect_property),
                    (effect_speed_property.name().to_string(), effect_speed_property),
                    ("connectivity".to_string(), connectivity_property("connected")),
                    ("batteryLevel".to_string(), battery_level_property(Some(2))),
                    ("batteryState".to_string(), battery_state_property(Some("low"))),
                ]),
                last_seen: Some(last_seen),
                external_id: None,
                address: None,
                controller_id: Some("hue"),
            }
        );
        assert_eq!(
            response.devices[1],
            Device {
                id: "dbe91174-8fe5-4309-b7d7-3f15ec1e57d3".to_string(),
                r#type: DeviceType::MotionSensor,
                manufacturer: "Signify Netherlands B.V.".to_string(),
                model_id: "SML004".to_string(),
                product_name: "Hue outdoor motion sensor".to_string(),
                software_version: Some("2.85.1".to_string()),
                name: "Schuur sensor".to_string(),
                claimable: false,
                properties: HashMap::from([
                    (enabled_property.name().to_string(), enabled_property),
                    (motion_property.name().to_string(), motion_property),
                    (motion_last_changed_property.name().to_string(), motion_last_changed_property),
                    (sensitivity_property.name().to_string(), sensitivity_property),
                    (illuminance_property.name().to_string(), illuminance_property),
                    (illuminance_last_changed_property.name().to_string(), illuminance_last_changed_property),
                    (temperature_property.name().to_string(), temperature_property),
                    (temperature_last_changed_property.name().to_string(), temperature_last_changed_property),
                    ("connectivity".to_string(), connectivity_property("issues")),
                    ("batteryLevel".to_string(), battery_level_property(Some(30))),
                    ("batteryState".to_string(), battery_state_property(Some("normal"))),
                ]),
                last_seen: Some(last_seen),
                external_id: None,
                address: None,
                controller_id: Some("hue"),
            }
        );
        assert_eq!(
            response.devices[2],
            Device {
                id: "3a3225cb-dcda-46fb-8f21-00a8c76024bc".to_string(),
                r#type: DeviceType::Remote,
                manufacturer: "Signify Netherlands B.V.".to_string(),
                model_id: "RWL021".to_string(),
                product_name: "Hue dimmer switch".to_string(),
                software_version: Some("1.1.28573".to_string()),
                name: "Dimmer".to_string(),
                claimable: false,
                properties: HashMap::from([
                    (button_property.name().to_string(), button_property),
                    (button_last_changed_property.name().to_string(), button_last_changed_property),
                    ("connectivity".to_string(), connectivity_property("unknown")),
                    ("batteryLevel".to_string(), battery_level_property(Some(1))),
                    ("batteryState".to_string(), battery_state_property(Some("critical"))),
                ]),
                last_seen: None,
                external_id: None,
                address: None,
                controller_id: Some("hue"),
            }
        );
        assert_eq!(
            response.devices[3],
            Device {
                id: "c0a5a9b4-1b0a-4d6f-8d3a-2f4d6c1e9b77".to_string(),
                r#type: DeviceType::ContactSensor,
                manufacturer: "Signify Netherlands B.V.".to_string(),
                model_id: "SOC001".to_string(),
                product_name: "Hue secure contact sensor".to_string(),
                software_version: Some("2.67.9".to_string()),
                name: "Voordeur".to_string(),
                claimable: false,
                properties: HashMap::from([
                    (contact_property.name().to_string(), contact_property),
                    (contact_last_changed_property.name().to_string(), contact_last_changed_property),
                    (tampered_property.name().to_string(), tampered_property),
                    (tampered_last_changed_property.name().to_string(), tampered_last_changed_property),
                    ("connectivity".to_string(), connectivity_property("unknown")),
                ]),
                last_seen: None,
                external_id: None,
                address: None,
                controller_id: Some("hue"),
            }
        );
        assert_eq!(
            response.groups,
            vec![Group {
                id: "064e61aa-b077-4665-9bea-0ca4c332a331".to_string(),
                name: "Eetkamer".to_string(),
                device_ids: BTreeSet::from(["079e0321-7e18-46bc-bc16-fcbc3dd09e30".to_string()]),
                revision: 0,
                owner: Owner::Integration(ID),
                external_id: Some("6c1524d8-1fd7-40fc-a6f4-77e5a4146d89".to_string()),
            }]
        );
        assert_eq!(
            response.zones,
            vec![Zone {
                id: "5c0b6f1e-3a64-4d2b-9a55-7d1c2f8e4b10".to_string(),
                name: "Beneden".to_string(),
                group_ids: BTreeSet::new(),
                device_ids: BTreeSet::from(["079e0321-7e18-46bc-bc16-fcbc3dd09e30".to_string()]),
                revision: 0,
                owner: Owner::Integration(ID),
                external_id: Some("e2b6a1c4-8f0d-4c39-b7a2-1d9f5e3c6a88".to_string()),
            }]
        );

        Ok(())
    }

    #[tokio::test]
    async fn discover_returns_an_error_for_an_unexpected_response() -> Result<(), DiscoverError> {
        let mut server = mockito::Server::new_async().await;

        let mock = server.mock("GET", "/clip/v2/resource/device").with_status(400).create_async().await;

        let client = Client::new();

        let app_config = AppConfigBuilder::new().hue_url(server.url()).build();

        let response = discover(&client, &app_config).await;
        assert!(response.is_err());

        match response {
            Err(DiscoverError::UnexpectedResponse(StatusCode::BAD_REQUEST, url)) => {
                assert_eq!(url, format!("{}/clip/v2/resource/device", server.url()))
            }
            _ => panic!("unexpected response"),
        }

        mock.assert();
        Ok(())
    }

    fn device_get(id: &str, product_archetype: &str) -> DeviceGet {
        DeviceGet {
            id: id.to_string(),
            product_data: ProductData {
                model_id: "BSB002".to_string(),
                manufacturer_name: "Signify Netherlands B.V.".to_string(),
                product_name: "Hue Bridge".to_string(),
                product_archetype: product_archetype.to_string(),
                certified: true,
                software_version: "1.68.1968096020".to_string(),
                hardware_platform_type: None,
            },
            metadata: Metadata { name: "Bridge".to_string(), archetype: product_archetype.to_string() },
        }
    }

    fn device_map(devices: Vec<DeviceGet>) -> HashMap<String, DeviceGet> {
        devices.into_iter().map(|device| (device.id.clone(), device)).collect()
    }

    #[rstest]
    #[case::bridge_v2("bridge_v2")]
    #[case::bridge_v3("bridge_v3")]
    fn map_bridge_maps_the_bridge_and_removes_it_from_the_devices(#[case] product_archetype: &str) {
        let mut devices = device_map(vec![device_get("bridge", product_archetype), device_get("light", "sultan_bulb")]);

        let gateway = map_bridge(&mut devices, "https://192.168.1.150");

        assert_eq!(
            gateway,
            Some(Gateway {
                id: "bridge".to_string(),
                name: "Bridge".to_string(),
                manufacturer: "Signify Netherlands B.V.".to_string(),
                model_id: "BSB002".to_string(),
                product_name: "Hue Bridge".to_string(),
                software_version: Some("1.68.1968096020".to_string()),
                address: Some("192.168.1.150".to_string()),
            })
        );
        assert_eq!(devices.keys().collect::<Vec<_>>(), ["light"]);
    }

    #[test]
    fn map_bridge_returns_none_without_a_bridge() {
        let mut devices = device_map(vec![device_get("light", "sultan_bulb")]);

        let gateway = map_bridge(&mut devices, "https://192.168.1.150");

        assert_eq!(gateway, None);
        assert_eq!(devices.keys().collect::<Vec<_>>(), ["light"]);
    }

    #[test]
    fn map_bridge_maps_the_bridge_without_an_address_when_the_url_is_invalid() {
        let mut devices = device_map(vec![device_get("bridge", "bridge_v2")]);

        let gateway = map_bridge(&mut devices, "not a url").expect("expected the bridge");

        assert_eq!(gateway.address, None);
    }
}
