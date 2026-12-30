use crate::app_config::AppConfig;
use crate::domain::property::{
    BooleanProperty, ColorProperty, EnumProperty, NumberProperty, Property, PropertyError, PropertyType, ValidatedValue,
};
use crate::domain::{
    Color, Command, CommandFailure, Controller, Device, DeviceType, DispatchId, FailureReason, Group, Zone,
};
use crate::domain::{Number, Value};
use crate::extensions::unsigned_ints_ext::MirekConversions;
use crate::flow_engine::property_command::ResolvedPropertyCommand;
use crate::hue::clip_to_gamut::clip_to_gamut;
use crate::hue::domain::{HueResponse, LightRequest, MotionRequest, NO_EFFECT, On, SetSensitivity};
use crate::hue::pending_writes::PendingWrites;
use crate::metrics::Metric;
use async_trait::async_trait;
use humantime_serde::re::humantime::format_duration;
use metrics::counter;
use reqwest::{Client, StatusCode};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::{info, instrument, warn};

#[derive(Debug)]
pub struct HueController {
    client: Client,
    pending_writes: Arc<PendingWrites>,
    config: Arc<AppConfig>,
}

const MAX_TRANSITION: Duration = Duration::from_secs(3600);

#[async_trait]
impl Controller for HueController {
    #[instrument(skip_all)]
    async fn execute(&self, dispatch_id: DispatchId, command: Command) -> Result<(), Vec<CommandFailure>> {
        match command {
            Command::ControlDevice { device, property } => match device.r#type {
                DeviceType::Light => self.control_device_light(device, property, dispatch_id).await,
                DeviceType::MotionSensor => self.control_device_motion_sensor(device, property).await,
                DeviceType::Remote => Ok(()),
                DeviceType::ContactSensor => Ok(()),
                DeviceType::Switch => Ok(()), // Doesn't exist for Hue
                DeviceType::PresenceSensor => Ok(()),
            },
            Command::ControlGroup { group, devices, property } => {
                self.control_group(&group, &devices, &property, dispatch_id).await
            }
            Command::ControlZone { zone, devices, property } => {
                self.control_zone(&zone, &devices, &property, dispatch_id).await
            }
        }
    }
}

impl HueController {
    pub fn new(client: Client, pending_writes: Arc<PendingWrites>, config: Arc<AppConfig>) -> Self {
        HueController { client, pending_writes, config }
    }

    fn light_request(
        device: &Device,
        property: &HashMap<String, ResolvedPropertyCommand>,
    ) -> Option<(String, LightRequest)> {
        let Some(on_property) = device.get_property_of_type::<BooleanProperty>(PropertyType::On) else {
            warn!(device_id = device.id, "⚠️ Light has no on property");
            return None;
        };

        let Some(light_id) = on_property.external_id() else {
            warn!(device_id = device.id, "⚠️ Light on property has no Hue resource id");
            return None;
        };

        let transition = property
            .values()
            .filter_map(|pc| pc.transition)
            .max()
            .map(|transition| clamp_transition(&device.id, transition));

        let on = property.get(on_property.name()).and_then(|pc| match pc.value {
            Value::Boolean(value) => Some(On { on: value }),
            _ => None,
        });

        if let Some(value) = &on {
            let on_text = if value.on { "on" } else { "off" };
            let transition_text = transition.map_or("".to_string(), |t| format!(" over {}", format_duration(t)));
            info!(device_id = device.id, "🟢 Turn {} light '{}'{}", on_text, device.name, transition_text);
        }

        let brightness = device.get_property_of_type::<NumberProperty>(PropertyType::Brightness).and_then(|brightness_property| {
            property
                .get(brightness_property.name())
                .and_then(|pc| match pc.value {
                    Value::Number(value) => value.as_f64(),
                    _ => None,
                })
                .and_then(|brightness| match brightness_property.validate_value(Number::Float(brightness)) {
                    ValidatedValue::Valid(value) => value.as_f64(),
                    ValidatedValue::Clamped(value, PropertyError::ValueTooSmall) => {
                        #[rustfmt::skip]
                        warn!(device_id = device.id, ?brightness_property, "🔅 Brightness value of '{}%' is too small, clamped to the minimum valid value of '{}%'", brightness, value);
                        value.as_f64()
                    }
                    ValidatedValue::Clamped(value, PropertyError::ValueTooLarge) => {
                        #[rustfmt::skip]
                        warn!(device_id = device.id, ?brightness_property, "🔆 Brightness value of '{}%' is too large, clamped to the maximum valid value of '{}%'", brightness, value);
                        value.as_f64()
                    }
                    ValidatedValue::Clamped(value, error) => {
                        warn!("🔆 Brightness value of '{}%' is invalid, clamped to {}", error, value);
                        value.as_f64()
                    }
                    ValidatedValue::Invalid(error) => {
                        warn!("🔆 Brightness value is invalid: {}", error);
                        None
                    }
                })
        });

        let color_temperature = device
            .get_property_of_type::<NumberProperty>(PropertyType::ColorTemperature)
            .and_then(|color_temperature_property| {
                property
                    .get(color_temperature_property.name())
                    .and_then(|pc| match pc.value {
                        Value::Number(value) => Some(value),
                        _ => None,
                    })
                    .and_then(|color_temperature| match color_temperature_property.validate_value(color_temperature) {
                        ValidatedValue::Valid(value) => value.as_u64(),
                        ValidatedValue::Clamped(value, PropertyError::ValueTooSmall) => {
                            #[rustfmt::skip]
                            warn!(device_id = device.id, ?color_temperature_property, "🌈 Color temperature value of '{}K' is too small, clamped to the minimum valid value of '{}K'", color_temperature, value);
                            value.as_u64()
                        }
                        ValidatedValue::Clamped(value, PropertyError::ValueTooLarge) => {
                            #[rustfmt::skip]
                            warn!(device_id = device.id, ?color_temperature_property, "🌈 Color temperature value of '{}K' is too large, clamped to the maximum valid value of '{}K'", color_temperature, value);
                            value.as_u64()
                        }
                        ValidatedValue::Clamped(value, error) => {
                            warn!("🌈 Color temperature value of '{}K' is invalid, clamped to {}K", error, value);
                            value.as_u64()
                        }
                        ValidatedValue::Invalid(error) => {
                            warn!("🌈 Color temperature value is invalid: {}", error);
                            None
                        }
                    })
                    .map(|color_temperature| color_temperature.kelvin_to_mirek())
            });

        let color = device.get_property_of_type::<ColorProperty>(PropertyType::Color).and_then(|color_property| {
            property.get(color_property.name()).and_then(|pc| match &pc.value {
                Value::Color(color) => match color.clone().to_cie_xyY() {
                    Ok(Color::CIE_xyY { xy, brightness: _ }) => {
                        color_property.gamut().map(|gamut| clip_to_gamut(xy.clone(), gamut)).or(Some(xy))
                    }
                    Err(error) => {
                        warn!("🌈 Color value is invalid: {}", error);
                        None
                    }
                    _ => None,
                },
                _ => None,
            })
        });

        let effect_speed = device.get_property_of_type::<NumberProperty>(PropertyType::EffectSpeed).and_then(
            |effect_speed_property| {
                property
                    .get(effect_speed_property.name())
                    .and_then(|pc| match pc.value {
                        Value::Number(value) => Some(value),
                        _ => None,
                    })
                    .and_then(|effect_speed| match effect_speed_property.validate_value(effect_speed) {
                        ValidatedValue::Valid(value) => value.as_f64(),
                        ValidatedValue::Clamped(value, error) => {
                            warn!(
                                device_id = device.id,
                                "✨ Effect speed value of '{}%' is invalid ({}), clamped to '{}%'",
                                effect_speed,
                                error,
                                value
                            );
                            value.as_f64()
                        }
                        ValidatedValue::Invalid(error) => {
                            warn!(device_id = device.id, "✨ Effect speed value is invalid: {}", error);
                            None
                        }
                    })
                    .map(|effect_speed| effect_speed / 100.0)
            },
        );

        let effect = device.get_property_of_type::<EnumProperty>(PropertyType::Effect).and_then(|effect_property| {
            property
                .get(effect_property.name())
                .and_then(|pc| match &pc.value {
                    Value::String(value) if effect_property.allowed_values().contains(value) => Some(value.clone()),
                    Value::String(value) => {
                        warn!(
                            device_id = device.id,
                            "✨ Effect '{}' is not supported by light '{}'", value, device.name
                        );
                        None
                    }
                    _ => None,
                })
                // Hue only changes the speed of an effect together with the effect
                .or_else(|| {
                    effect_property
                        .value()
                        .filter(|value| effect_speed.is_some() && *value != NO_EFFECT)
                        .map(str::to_string)
                })
        });

        if effect_speed.is_some() && effect.as_deref().is_none_or(|effect| effect == NO_EFFECT) {
            warn!(device_id = device.id, "✨ Effect speed is ignored, light '{}' plays no effect", device.name);
        }

        let request = LightRequest::new(on, brightness, color_temperature, color, effect, effect_speed, transition);
        Some((light_id.to_string(), request))
    }

    async fn control_device_light(
        &self,
        device: Arc<Device>,
        property: Arc<HashMap<String, ResolvedPropertyCommand>>,
        dispatch_id: DispatchId,
    ) -> Result<(), Vec<CommandFailure>> {
        let Some((light_id, request)) = Self::light_request(&device, &property) else {
            return Ok(());
        };
        self.send_light_request(&device, &light_id, &request, dispatch_id).await.map_err(|failure| vec![failure])
    }

    async fn control_group(
        &self,
        group: &Group,
        devices: &[Arc<Device>],
        property: &HashMap<String, ResolvedPropertyCommand>,
        dispatch_id: DispatchId,
    ) -> Result<(), Vec<CommandFailure>> {
        let target = GroupedLightTarget {
            kind: "group",
            id: &group.id,
            name: &group.name,
            grouped_light_id: group.external_id.as_deref(),
        };
        self.control_grouped_light(&target, devices, property, dispatch_id).await
    }

    async fn control_zone(
        &self,
        zone: &Zone,
        devices: &[Arc<Device>],
        property: &HashMap<String, ResolvedPropertyCommand>,
        dispatch_id: DispatchId,
    ) -> Result<(), Vec<CommandFailure>> {
        let target = GroupedLightTarget {
            kind: "zone",
            id: &zone.id,
            name: &zone.name,
            grouped_light_id: zone.external_id.as_deref(),
        };
        self.control_grouped_light(&target, devices, property, dispatch_id).await
    }

    async fn control_grouped_light(
        &self,
        target: &GroupedLightTarget<'_>,
        devices: &[Arc<Device>],
        property: &HashMap<String, ResolvedPropertyCommand>,
        dispatch_id: DispatchId,
    ) -> Result<(), Vec<CommandFailure>> {
        // A light that can't be controlled is skipped, the same as when it is controlled on its own
        let mut light_writes = Vec::new();
        for device in devices {
            if let Some((light_id, request)) = Self::light_request(device, property) {
                light_writes.push(LightWrite { device: device.clone(), light_id, request });
            }
        }

        let Some(first) = light_writes.first() else { return Ok(()) };

        let Some(grouped_light_id) = target.grouped_light_id else {
            return self.control_lights_separately(&light_writes, dispatch_id).await;
        };

        // The grouped light would also control the lights that were skipped
        if light_writes.len() != devices.len() {
            return self.control_lights_separately(&light_writes, dispatch_id).await;
        }

        // Hue's grouped light has no effects
        if first.request.effects_v2.is_some() {
            return self.control_lights_separately(&light_writes, dispatch_id).await;
        }

        // Clamping and gamut are per light, so the requests can differ even though the properties are the same
        if light_writes.iter().any(|light_write| light_write.request != first.request) {
            return self.control_lights_separately(&light_writes, dispatch_id).await;
        }

        let now = Instant::now();
        for light_write in &light_writes {
            self.pending_writes.record(dispatch_id, &light_write.light_id, &first.request, now);
        }

        info!(
            id = target.id,
            kind = target.kind,
            "🏠 Control {} '{}' with {} lights",
            target.kind,
            target.name,
            devices.len()
        );
        let url = format!("{}/clip/v2/resource/grouped_light/{}", self.config.hue().url(), grouped_light_id);
        // The grouped light controls every light, so they all failed
        self.send_request(&first.request, &url, &first.device, target.kind).await.map_err(|failure| {
            light_writes
                .iter()
                .map(|light_write| CommandFailure { device_id: light_write.device.id.clone(), ..failure.clone() })
                .collect()
        })
    }

    async fn control_lights_separately(
        &self,
        light_writes: &[LightWrite],
        dispatch_id: DispatchId,
    ) -> Result<(), Vec<CommandFailure>> {
        let mut failures = Vec::new();
        for light_write in light_writes {
            let result = self
                .send_light_request(&light_write.device, &light_write.light_id, &light_write.request, dispatch_id)
                .await;
            failures.extend(result.err());
        }
        if failures.is_empty() { Ok(()) } else { Err(failures) }
    }

    async fn send_light_request(
        &self,
        device: &Device,
        light_id: &str,
        request: &LightRequest,
        dispatch_id: DispatchId,
    ) -> Result<(), CommandFailure> {
        self.pending_writes.record(dispatch_id, light_id, request, Instant::now());

        let url = format!("{}/clip/v2/resource/light/{}", self.config.hue().url(), light_id);
        self.send_request(request, &url, device, "light").await
    }

    async fn control_device_motion_sensor(
        &self,
        device: Arc<Device>,
        property: Arc<HashMap<String, ResolvedPropertyCommand>>,
    ) -> Result<(), Vec<CommandFailure>> {
        let Some(motion_property) = device.get_property_of_type::<BooleanProperty>(PropertyType::Motion) else {
            warn!(device_id = device.id, "⚠️ Motion sensor has no motion property");
            return Ok(());
        };

        let Some(motion_sensor_id) = motion_property.external_id() else {
            warn!(device_id = device.id, "⚠️ Motion sensor motion property has no Hue resource id");
            return Ok(());
        };

        let enabled_property =
            device.get_property_of_type::<BooleanProperty>(PropertyType::Enabled).and_then(|enabled_property| {
                property.get(enabled_property.name()).and_then(|pc| match pc.value {
                    Value::Boolean(value) => Some(value),
                    _ => None,
                })
            });

        let sensitivity = device.get_property_of_type::<NumberProperty>(PropertyType::MotionSensitivity).and_then(|sensitivity_property| {
            property
                .get(sensitivity_property.name())
                .and_then(|pc| match pc.value {
                    Value::Number(value) => Some(value),
                    _ => None,
                })
                .and_then(|sensitivity| match sensitivity_property.validate_value(sensitivity) {
                    ValidatedValue::Valid(value) => value.as_u64(),
                    ValidatedValue::Clamped(value, PropertyError::ValueTooSmall) => {
                        #[rustfmt::skip]
                        warn!(device_id = device.id, ?sensitivity_property, "🎚️ Motion sensor sensitivity value of '{}' is too small, clamped to the minimum valid value of '{}'",
                    sensitivity, value);
                        value.as_u64()
                    }
                    ValidatedValue::Clamped(value, PropertyError::ValueTooLarge) => {
                        #[rustfmt::skip]
                        warn!(device_id = device.id, ?sensitivity_property, "🎚️ Motion sensor sensitivity value of '{}' is too large, clamped to the maximum valid value of '{}'", sensitivity, value);
                        value.as_u64()
                    }
                    ValidatedValue::Clamped(value, error) => {
                        warn!("🎚️ Motion sensor sensitivity value of '{}' is invalid, clamped to {}", error, value);
                        value.as_u64()
                    }
                    ValidatedValue::Invalid(error) => {
                        warn!("🎚️ Motion sensor sensitivity value is invalid: {}", error);
                        None
                    }
                })
                .map(|sensitivity| SetSensitivity { sensitivity })
        });

        let request = MotionRequest::new(enabled_property, sensitivity);
        let url = format!("{}/clip/v2/resource/motion/{}", self.config.hue().url(), motion_sensor_id);
        self.send_request(&request, &url, &device, "motion sensor").await.map_err(|failure| vec![failure])
    }

    async fn send_request<T: Serialize + ?Sized>(
        &self,
        request: &T,
        url: &str,
        device: &Device,
        device_kind: &str,
    ) -> Result<(), CommandFailure> {
        let request_result = self.client.put(url).json(request).send().await;

        let response = match request_result {
            Ok(response) => response,
            Err(e) => {
                counter_command_dispatches("failure", "n/a".to_string());
                warn!(device_id = device.id, "⚠️ Unable to control the {}: {:?}", device_kind, e);
                return Err(CommandFailure {
                    device_id: device.id.clone(),
                    reason: if e.is_timeout() { FailureReason::Timeout } else { FailureReason::Unreachable },
                    detail: e.to_string(),
                });
            }
        };

        let status = response.status();
        let body = response.text().await.unwrap_or_default();

        // The bridge returns a 207 Multi-status with `errors` in the body when it accepts a request but can't reach the device
        if status.is_success() && !has_errors(&body) {
            counter_command_dispatches("success", "n/a".to_string());
            return Ok(());
        }

        counter_command_dispatches("failure", status.as_u16().to_string());
        warn!(device_id = device.id, status_code = %status, "⚠️ Unable to control the {}, request failed: {:?}", device_kind, body);
        Err(CommandFailure {
            device_id: device.id.clone(),
            reason: if status == StatusCode::TOO_MANY_REQUESTS {
                FailureReason::RateLimited
            } else {
                FailureReason::Rejected
            },
            detail: format!("{status}: {body}"),
        })
    }
}

fn counter_command_dispatches(result: &'static str, status: String) {
    counter!(Metric::DeviceCommandDispatches.name(), "system" => "hue", "result" => result, "status" => status)
        .increment(1);
}

fn has_errors(body: &str) -> bool {
    serde_json::from_str::<HueResponse<serde_json::Value>>(body).is_ok_and(|response| !response.errors.is_empty())
}

fn clamp_transition(device_id: &str, transition: Duration) -> Duration {
    if transition > MAX_TRANSITION {
        warn!(
            "⚠️ Transition of '{}' is too long for device '{}', clamped to the maximum value of '{}'",
            format_duration(transition),
            device_id,
            format_duration(MAX_TRANSITION)
        );
        return MAX_TRANSITION;
    }

    transition
}

// The identity of a Hue room or zone, which both have a `grouped_light`
struct GroupedLightTarget<'a> {
    kind: &'static str,
    id: &'a str,
    name: &'a str,
    grouped_light_id: Option<&'a str>,
}

// The request for one light of a group, so it is only built once
struct LightWrite {
    device: Arc<Device>,
    light_id: String,
    request: LightRequest,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_config::AppConfigBuilder;
    use crate::domain::Owner;
    use crate::domain::property::{CartesianCoordinate, Gamut, Unit};
    use crate::hue::client::new_client;
    use crate::hue::domain::LightChanged;
    use crate::hue::integration::ID;
    use crate::test_support::DeviceBuilder;
    use mockito::{Matcher, Mock, ServerGuard};
    use rstest::rstest;
    use serde_json::json;
    use std::collections::BTreeSet;
    use std::fmt::Debug;
    use std::sync::Mutex;
    use tracing::Subscriber;
    use tracing::field::{Field, Visit};
    use tracing_subscriber::Layer;
    use tracing_subscriber::layer::{Context, SubscriberExt};

    const GROUPED_LIGHT_ID: &str = "grouped-light";

    #[tokio::test]
    async fn control_group_sends_one_group_request_when_every_light_gets_the_same_request() {
        let mut server = mockito::Server::new_async().await;
        let group_mock = turn_on_mock(&mut server, "grouped_light", GROUPED_LIGHT_ID, 1).await;
        let light1_mock = turn_on_mock(&mut server, "light", "light1", 0).await;
        let light2_mock = turn_on_mock(&mut server, "light", "light2", 0).await;
        let (controller, pending_writes) = controller(&server);
        let devices = vec![light("device1", Some("light1"), None), light("device2", Some("light2"), None)];
        let logs = LogMessages::default();

        {
            let _guard = logs.capture();
            let result =
                controller.execute(DispatchId::new(), control_group(Some(GROUPED_LIGHT_ID), devices, turn_on())).await;
            assert_eq!(result, Ok(()));
        }

        group_mock.assert_async().await;
        light1_mock.assert_async().await;
        light2_mock.assert_async().await;
        assert_eq!(logs.count("🟢 Turn on light"), 2);
        assert_eq!(logs.count("🏠 Control group"), 1);
        assert_eq!(logs.count("Unable to control"), 0);
        assert_recorded_once(&pending_writes, "light1");
        assert_recorded_once(&pending_writes, "light2");
    }

    #[tokio::test]
    async fn control_group_sends_a_request_per_light_when_the_group_has_no_grouped_light() {
        let mut server = mockito::Server::new_async().await;
        let light1_mock = turn_on_mock(&mut server, "light", "light1", 1).await;
        let light2_mock = turn_on_mock(&mut server, "light", "light2", 1).await;
        let (controller, pending_writes) = controller(&server);
        let devices = vec![light("device1", Some("light1"), None), light("device2", Some("light2"), None)];
        let logs = LogMessages::default();

        {
            let _guard = logs.capture();
            let result = controller.execute(DispatchId::new(), control_group(None, devices, turn_on())).await;
            assert_eq!(result, Ok(()));
        }

        light1_mock.assert_async().await;
        light2_mock.assert_async().await;
        assert_eq!(logs.count("🟢 Turn on light"), 2);
        assert_eq!(logs.count("🏠 Control group"), 0);
        assert_eq!(logs.count("Unable to control"), 0);
        assert_recorded_once(&pending_writes, "light1");
        assert_recorded_once(&pending_writes, "light2");
    }

    #[tokio::test]
    async fn control_group_sends_a_request_per_light_when_the_requests_differ_per_light() {
        let mut server = mockito::Server::new_async().await;
        let group_mock = turn_on_mock(&mut server, "grouped_light", GROUPED_LIGHT_ID, 0).await;
        let light1_mock = turn_on_mock(&mut server, "light", "light1", 1).await;
        let light2_mock = turn_on_mock(&mut server, "light", "light2", 1).await;
        let (controller, pending_writes) = controller(&server);
        // The color is outside both gamuts, so it is clipped to a different color per light
        let devices =
            vec![light("device1", Some("light1"), Some(gamut_a())), light("device2", Some("light2"), Some(gamut_c()))];
        let mut property = turn_on();
        let color = Color::CIE_xyY { xy: CartesianCoordinate::new(0.1, 0.9), brightness: 1.0 };
        property.insert("color".to_string(), ResolvedPropertyCommand { value: Value::Color(color), transition: None });
        let logs = LogMessages::default();

        {
            let _guard = logs.capture();
            let result =
                controller.execute(DispatchId::new(), control_group(Some(GROUPED_LIGHT_ID), devices, property)).await;
            assert_eq!(result, Ok(()));
        }

        group_mock.assert_async().await;
        light1_mock.assert_async().await;
        light2_mock.assert_async().await;
        assert_eq!(logs.count("🟢 Turn on light"), 2);
        assert_eq!(logs.count("🏠 Control group"), 0);
        assert_eq!(logs.count("Unable to control"), 0);
        assert_recorded_once(&pending_writes, "light1");
        assert_recorded_once(&pending_writes, "light2");
    }

    #[tokio::test]
    async fn control_group_sends_a_request_per_light_when_a_light_cannot_be_controlled() {
        let mut server = mockito::Server::new_async().await;
        let group_mock = turn_on_mock(&mut server, "grouped_light", GROUPED_LIGHT_ID, 0).await;
        let light1_mock = turn_on_mock(&mut server, "light", "light1", 1).await;
        let (controller, pending_writes) = controller(&server);
        let devices = vec![light("device1", Some("light1"), None), light("device2", None, None)];
        let logs = LogMessages::default();

        {
            let _guard = logs.capture();
            let result =
                controller.execute(DispatchId::new(), control_group(Some(GROUPED_LIGHT_ID), devices, turn_on())).await;
            assert_eq!(result, Ok(()));
        }

        group_mock.assert_async().await;
        light1_mock.assert_async().await;
        assert_eq!(logs.count("🟢 Turn on light"), 1);
        assert_eq!(logs.count("⚠️ Light on property has no Hue resource id"), 1);
        assert_eq!(logs.count("🏠 Control group"), 0);
        assert_eq!(logs.count("Unable to control"), 0);
        assert_recorded_once(&pending_writes, "light1");
    }

    #[tokio::test]
    async fn control_group_sends_nothing_when_no_light_can_be_controlled() {
        let mut server = mockito::Server::new_async().await;
        let group_mock = turn_on_mock(&mut server, "grouped_light", GROUPED_LIGHT_ID, 0).await;
        let (controller, _) = controller(&server);
        let devices = vec![light("device1", None, None), light("device2", None, None)];
        let logs = LogMessages::default();

        {
            let _guard = logs.capture();
            let result =
                controller.execute(DispatchId::new(), control_group(Some(GROUPED_LIGHT_ID), devices, turn_on())).await;
            assert_eq!(result, Ok(()));
        }

        group_mock.assert_async().await;
        assert_eq!(logs.count("⚠️ Light on property has no Hue resource id"), 2);
        assert_eq!(logs.count("Unable to control"), 0);
    }

    #[tokio::test]
    async fn control_zone_sends_one_zone_request_when_every_light_gets_the_same_request() {
        let mut server = mockito::Server::new_async().await;
        let zone_mock = turn_on_mock(&mut server, "grouped_light", GROUPED_LIGHT_ID, 1).await;
        let light1_mock = turn_on_mock(&mut server, "light", "light1", 0).await;
        let light2_mock = turn_on_mock(&mut server, "light", "light2", 0).await;
        let (controller, pending_writes) = controller(&server);
        let devices = vec![light("device1", Some("light1"), None), light("device2", Some("light2"), None)];
        let logs = LogMessages::default();

        {
            let _guard = logs.capture();
            let result =
                controller.execute(DispatchId::new(), control_zone(Some(GROUPED_LIGHT_ID), devices, turn_on())).await;
            assert_eq!(result, Ok(()));
        }

        zone_mock.assert_async().await;
        light1_mock.assert_async().await;
        light2_mock.assert_async().await;
        assert_eq!(logs.count("🟢 Turn on light"), 2);
        assert_eq!(logs.count("🏠 Control zone"), 1);
        assert_eq!(logs.count("🏠 Control group"), 0);
        assert_eq!(logs.count("Unable to control"), 0);
        assert_recorded_once(&pending_writes, "light1");
        assert_recorded_once(&pending_writes, "light2");
    }

    #[tokio::test]
    async fn control_zone_sends_a_request_per_light_when_the_zone_has_no_grouped_light() {
        let mut server = mockito::Server::new_async().await;
        let light1_mock = turn_on_mock(&mut server, "light", "light1", 1).await;
        let light2_mock = turn_on_mock(&mut server, "light", "light2", 1).await;
        let (controller, pending_writes) = controller(&server);
        let devices = vec![light("device1", Some("light1"), None), light("device2", Some("light2"), None)];
        let logs = LogMessages::default();

        {
            let _guard = logs.capture();
            let result = controller.execute(DispatchId::new(), control_zone(None, devices, turn_on())).await;
            assert_eq!(result, Ok(()));
        }

        light1_mock.assert_async().await;
        light2_mock.assert_async().await;
        assert_eq!(logs.count("🟢 Turn on light"), 2);
        assert_eq!(logs.count("🏠 Control zone"), 0);
        assert_eq!(logs.count("Unable to control"), 0);
        assert_recorded_once(&pending_writes, "light1");
        assert_recorded_once(&pending_writes, "light2");
    }

    #[tokio::test]
    async fn control_zone_sends_a_request_per_light_when_a_light_cannot_be_controlled() {
        let mut server = mockito::Server::new_async().await;
        let zone_mock = turn_on_mock(&mut server, "grouped_light", GROUPED_LIGHT_ID, 0).await;
        let light1_mock = turn_on_mock(&mut server, "light", "light1", 1).await;
        let (controller, pending_writes) = controller(&server);
        let devices = vec![light("device1", Some("light1"), None), light("device2", None, None)];
        let logs = LogMessages::default();

        {
            let _guard = logs.capture();
            let result =
                controller.execute(DispatchId::new(), control_zone(Some(GROUPED_LIGHT_ID), devices, turn_on())).await;
            assert_eq!(result, Ok(()));
        }

        zone_mock.assert_async().await;
        light1_mock.assert_async().await;
        assert_eq!(logs.count("🏠 Control zone"), 0);
        assert_eq!(logs.count("Unable to control"), 0);
        assert_recorded_once(&pending_writes, "light1");
    }

    #[rstest]
    #[case::accepted(200, r#"{"data":[{"rid":"light1","rtype":"light"}],"errors":[]}"#, 0)]
    #[case::accepted_without_a_body(200, "", 0)]
    #[case::device_cannot_be_reached(
        207,
        r#"{"data":[],"errors":[{"description":"device (light) light1 has communication issues"}]}"#,
        1
    )]
    #[case::rejected(500, r#"{"errors":[{"description":"internal error"}]}"#, 1)]
    #[tokio::test]
    async fn control_group_warns_only_when_the_bridge_reports_a_failure(
        #[case] status: usize,
        #[case] body: &str,
        #[case] expected_warnings: usize,
    ) {
        let mut server = mockito::Server::new_async().await;
        let light_mock = server
            .mock("PUT", "/clip/v2/resource/light/light1")
            .with_status(status)
            .with_body(body)
            .expect(1)
            .create_async()
            .await;
        let (controller, _) = controller(&server);
        let logs = LogMessages::default();

        {
            let _guard = logs.capture();
            let _ = controller
                .execute(
                    DispatchId::new(),
                    control_group(None, vec![light("device1", Some("light1"), None)], turn_on()),
                )
                .await;
        }

        light_mock.assert_async().await;
        assert_eq!(logs.count("Unable to control the light"), expected_warnings);
    }

    #[rstest]
    #[case::accepted(200, r#"{"data":[{"rid":"light1","rtype":"light"}],"errors":[]}"#, None)]
    #[case::device_cannot_be_reached(
        207,
        r#"{"data":[],"errors":[{"description":"device (light) light1 has communication issues"}]}"#,
        Some((FailureReason::Rejected, "207 Multi-Status"))
    )]
    #[case::rate_limited(
        429,
        r#"{"errors":[{"description":"too many requests"}]}"#,
        Some((FailureReason::RateLimited, "429 Too Many Requests"))
    )]
    #[case::rejected(
        500,
        r#"{"errors":[{"description":"internal error"}]}"#,
        Some((FailureReason::Rejected, "500 Internal Server Error"))
    )]
    #[tokio::test]
    async fn execute_returns_a_failure_only_when_the_bridge_reports_one(
        #[case] status: usize,
        #[case] body: &str,
        #[case] expected_failure: Option<(FailureReason, &str)>,
    ) {
        let mut server = mockito::Server::new_async().await;
        let light_mock = server
            .mock("PUT", "/clip/v2/resource/light/light1")
            .with_status(status)
            .with_body(body)
            .expect(1)
            .create_async()
            .await;
        let (controller, _) = controller(&server);
        let command =
            Command::ControlDevice { device: light("device1", Some("light1"), None), property: Arc::new(turn_on()) };

        let result = controller.execute(DispatchId::new(), command).await;

        light_mock.assert_async().await;
        let expected = expected_failure.map_or(Ok(()), |(reason, status)| {
            Err(vec![CommandFailure { device_id: "device1".to_string(), reason, detail: format!("{status}: {body}") }])
        });
        assert_eq!(result, expected);
    }

    #[tokio::test]
    async fn execute_returns_an_unreachable_failure_when_the_bridge_cannot_be_reached() {
        let closed_address = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let config = AppConfigBuilder::new().hue_url(format!("http://{closed_address}")).build();
        let controller = HueController::new(new_client(&config).unwrap(), Arc::default(), Arc::new(config));
        let command =
            Command::ControlDevice { device: light("device1", Some("light1"), None), property: Arc::new(turn_on()) };

        let Err(failures) = controller.execute(DispatchId::new(), command).await else { panic!("expected a failure") };

        let [CommandFailure { device_id, reason, .. }] = failures.as_slice() else { panic!("expected one failure") };
        assert_eq!((device_id.as_str(), *reason), ("device1", FailureReason::Unreachable));
    }

    #[tokio::test]
    async fn execute_returns_a_timeout_failure_when_the_bridge_does_not_answer() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                std::mem::forget(socket); // Hold the connection open, never respond
            }
        });
        let config = AppConfigBuilder::new().hue_url(format!("http://{address}")).build();
        let controller = HueController::new(new_client(&config).unwrap(), Arc::default(), Arc::new(config));
        let command =
            Command::ControlDevice { device: light("device1", Some("light1"), None), property: Arc::new(turn_on()) };

        let Err(failures) = controller.execute(DispatchId::new(), command).await else { panic!("expected a failure") };

        let [CommandFailure { device_id, reason, .. }] = failures.as_slice() else { panic!("expected one failure") };
        assert_eq!((device_id.as_str(), *reason), ("device1", FailureReason::Timeout));
    }

    #[tokio::test]
    async fn control_group_returns_a_failure_for_every_light_when_the_grouped_light_fails() {
        let mut server = mockito::Server::new_async().await;
        let group_mock = server
            .mock("PUT", format!("/clip/v2/resource/grouped_light/{GROUPED_LIGHT_ID}").as_str())
            .with_status(500)
            .with_body("internal error")
            .expect(1)
            .create_async()
            .await;
        let (controller, _) = controller(&server);
        let devices = vec![light("device1", Some("light1"), None), light("device2", Some("light2"), None)];

        let result =
            controller.execute(DispatchId::new(), control_group(Some(GROUPED_LIGHT_ID), devices, turn_on())).await;

        group_mock.assert_async().await;
        let failure = |device_id: &str| CommandFailure {
            device_id: device_id.to_string(),
            reason: FailureReason::Rejected,
            detail: "500 Internal Server Error: internal error".to_string(),
        };
        assert_eq!(result, Err(vec![failure("device1"), failure("device2")]));
    }

    #[tokio::test]
    async fn control_group_returns_a_failure_only_for_the_light_that_fails_when_controlled_separately() {
        let mut server = mockito::Server::new_async().await;
        let light1_mock = turn_on_mock(&mut server, "light", "light1", 1).await;
        let light2_mock = server
            .mock("PUT", "/clip/v2/resource/light/light2")
            .with_status(500)
            .with_body("internal error")
            .expect(1)
            .create_async()
            .await;
        let (controller, _) = controller(&server);
        let devices = vec![light("device1", Some("light1"), None), light("device2", Some("light2"), None)];

        let result = controller.execute(DispatchId::new(), control_group(None, devices, turn_on())).await;

        light1_mock.assert_async().await;
        light2_mock.assert_async().await;
        assert_eq!(
            result,
            Err(vec![CommandFailure {
                device_id: "device2".to_string(),
                reason: FailureReason::Rejected,
                detail: "500 Internal Server Error: internal error".to_string(),
            }])
        );
    }

    #[rstest]
    #[case::start_an_effect("no_effect", vec![("effect", Value::String("fire".to_string()))], json!({ "effects_v2": { "action": { "effect": "fire" } } }))]
    #[case::start_an_effect_with_a_color_and_speed("no_effect", vec![("effect", Value::String("fire".to_string())), ("color", color(0.2, 0.1)), ("effectSpeed", Value::Number(Number::PositiveInt(30)))], json!({ "effects_v2": { "action": { "effect": "fire", "parameters": { "color": { "xy": { "x": 0.2, "y": 0.1 } }, "speed": 0.3 } } } }))]
    #[case::change_the_speed_of_the_playing_effect("fire", vec![("effectSpeed", Value::Number(Number::PositiveInt(30)))], json!({ "effects_v2": { "action": { "effect": "fire", "parameters": { "speed": 0.3 } } } }))]
    #[case::stop_the_effect_with_a_color("fire", vec![("effect", Value::String("no_effect".to_string())), ("color", color(0.2, 0.1))], json!({ "color": { "xy": { "x": 0.2, "y": 0.1 } }, "effects_v2": { "action": { "effect": "no_effect" } } }))]
    #[case::ignore_a_speed_when_the_effect_stops("fire", vec![("effect", Value::String("no_effect".to_string())), ("effectSpeed", Value::Number(Number::PositiveInt(30)))], json!({ "effects_v2": { "action": { "effect": "no_effect" } } }))]
    #[case::ignore_an_unsupported_effect("no_effect", vec![("effect", Value::String("prism".to_string()))], json!({}))]
    #[case::ignore_a_speed_without_a_playing_effect("no_effect", vec![("effectSpeed", Value::Number(Number::PositiveInt(30)))], json!({}))]
    #[tokio::test]
    async fn control_device_sends_the_effect_of_a_light(
        #[case] effect: &str,
        #[case] property: Vec<(&str, Value)>,
        #[case] expected: serde_json::Value,
    ) {
        let mut server = mockito::Server::new_async().await;
        let light_mock = effect_mock(&mut server, "light1", expected).await;
        let (controller, _) = controller(&server);
        let property = property
            .into_iter()
            .map(|(name, value)| (name.to_string(), ResolvedPropertyCommand { value, transition: None }))
            .collect();
        let command =
            Command::ControlDevice { device: effect_light("device1", "light1", effect), property: Arc::new(property) };

        let result = controller.execute(DispatchId::new(), command).await;

        assert_eq!(result, Ok(()));
        light_mock.assert_async().await;
    }

    #[tokio::test]
    async fn control_group_sends_a_request_per_light_when_it_sets_an_effect() {
        let mut server = mockito::Server::new_async().await;
        let expected = json!({ "effects_v2": { "action": { "effect": "fire" } } });
        let group_mock = server.mock("PUT", Matcher::Regex("grouped_light".to_string())).expect(0).create_async().await;
        let light1_mock = effect_mock(&mut server, "light1", expected.clone()).await;
        let light2_mock = effect_mock(&mut server, "light2", expected).await;
        let (controller, _) = controller(&server);
        let devices = vec![effect_light("device1", "light1", "no_effect"), effect_light("device2", "light2", "candle")];
        let property = HashMap::from([(
            "effect".to_string(),
            ResolvedPropertyCommand { value: Value::String("fire".to_string()), transition: None },
        )]);

        let result =
            controller.execute(DispatchId::new(), control_group(Some(GROUPED_LIGHT_ID), devices, property)).await;

        assert_eq!(result, Ok(()));
        group_mock.assert_async().await;
        light1_mock.assert_async().await;
        light2_mock.assert_async().await;
    }

    async fn turn_on_mock(server: &mut ServerGuard, resource: &str, id: &str, expected_requests: usize) -> Mock {
        server
            .mock("PUT", format!("/clip/v2/resource/{resource}/{id}").as_str())
            .match_body(Matcher::PartialJson(json!({ "on": { "on": true } })))
            .with_status(200)
            .expect(expected_requests)
            .create_async()
            .await
    }

    fn controller(server: &ServerGuard) -> (HueController, Arc<PendingWrites>) {
        let config = AppConfigBuilder::new().hue_url(server.url()).build();
        let client = new_client(&config).unwrap();
        let pending_writes = Arc::new(PendingWrites::default());
        (HueController::new(client, pending_writes.clone(), Arc::new(config)), pending_writes)
    }

    fn light(device_id: &str, light_id: Option<&str>, gamut: Option<Gamut>) -> Arc<Device> {
        let on = BooleanProperty::new("on".to_string(), PropertyType::On, false, light_id.map(str::to_string), false);
        let xy = CartesianCoordinate::new(0.3, 0.3);
        let color = ColorProperty::new("color".to_string(), PropertyType::Color, false, None, xy, gamut);
        Arc::new(DeviceBuilder::new(device_id).with_properties(vec![Box::new(on), Box::new(color)]).build())
    }

    fn effect_light(device_id: &str, light_id: &str, effect: &str) -> Arc<Device> {
        let on = BooleanProperty::new("on".to_string(), PropertyType::On, false, Some(light_id.to_string()), true);
        let xy = CartesianCoordinate::new(0.58, 0.38);
        let color = ColorProperty::new("color".to_string(), PropertyType::Color, false, None, xy, None);
        let effect = EnumProperty::new(
            "effect".to_string(),
            PropertyType::Effect,
            false,
            Some(light_id.to_string()),
            Some(effect.to_string()),
            vec!["no_effect".to_string(), "candle".to_string(), "fire".to_string()],
        )
        .unwrap();
        let effect_speed = NumberProperty::builder("effectSpeed".to_string(), PropertyType::EffectSpeed, false)
            .external_id(light_id.to_string())
            .unit(Unit::Percentage)
            .float(None, Some(0.0), Some(100.0))
            .build();
        let properties: Vec<Box<dyn Property>> =
            vec![Box::new(on), Box::new(color), Box::new(effect), Box::new(effect_speed)];
        Arc::new(DeviceBuilder::new(device_id).with_properties(properties).build())
    }

    async fn effect_mock(server: &mut ServerGuard, light_id: &str, expected: serde_json::Value) -> Mock {
        server
            .mock("PUT", format!("/clip/v2/resource/light/{light_id}").as_str())
            .match_body(Matcher::Json(expected))
            .with_status(200)
            .expect(1)
            .create_async()
            .await
    }

    fn color(x: f64, y: f64) -> Value {
        Value::Color(Color::CIE_xyY { xy: CartesianCoordinate::new(x, y), brightness: 1.0 })
    }

    fn gamut_a() -> Gamut {
        Gamut::new(
            CartesianCoordinate::new(0.704, 0.296),
            CartesianCoordinate::new(0.2151, 0.7106),
            CartesianCoordinate::new(0.138, 0.08),
        )
    }

    fn gamut_c() -> Gamut {
        Gamut::new(
            CartesianCoordinate::new(0.6915, 0.3083),
            CartesianCoordinate::new(0.17, 0.7),
            CartesianCoordinate::new(0.1532, 0.0475),
        )
    }

    fn turn_on() -> HashMap<String, ResolvedPropertyCommand> {
        HashMap::from([("on".to_string(), ResolvedPropertyCommand { value: Value::Boolean(true), transition: None })])
    }

    fn control_group(
        external_id: Option<&str>,
        devices: Vec<Arc<Device>>,
        property: HashMap<String, ResolvedPropertyCommand>,
    ) -> Command {
        let group = Group {
            id: "room".to_string(),
            name: "Room".to_string(),
            device_ids: devices.iter().map(|device| device.id.clone()).collect(),
            revision: 1,
            owner: Owner::Integration(ID),
            external_id: external_id.map(str::to_string),
        };
        Command::ControlGroup { group: Arc::new(group), devices, property: Arc::new(property) }
    }

    fn control_zone(
        external_id: Option<&str>,
        devices: Vec<Arc<Device>>,
        property: HashMap<String, ResolvedPropertyCommand>,
    ) -> Command {
        let zone = Zone {
            id: "zone".to_string(),
            name: "Zone".to_string(),
            group_ids: BTreeSet::new(),
            device_ids: devices.iter().map(|device| device.id.clone()).collect(),
            revision: 1,
            owner: Owner::Integration(ID),
            external_id: external_id.map(str::to_string),
        };
        Command::ControlZone { zone: Arc::new(zone), devices, property: Arc::new(property) }
    }

    // A pending write is consumed when it is confirmed, so a second confirm only succeeds if it was recorded twice
    fn assert_recorded_once(pending_writes: &PendingWrites, light_id: &str) {
        let change: LightChanged = serde_json::from_value(json!({
            "id": light_id,
            "owner": { "rid": "device", "rtype": "device" },
            "on": { "on": true },
        }))
        .unwrap();

        assert!(pending_writes.confirm(&change, Instant::now()).is_some(), "no pending write for '{light_id}'");
        assert!(
            pending_writes.confirm(&change, Instant::now()).is_none(),
            "more than one pending write for '{light_id}'"
        );
    }

    // Collects the log messages on the current thread, so a test can check that something was logged only once
    #[derive(Clone, Default)]
    struct LogMessages(Arc<Mutex<Vec<String>>>);

    impl LogMessages {
        fn capture(&self) -> tracing::subscriber::DefaultGuard {
            tracing::subscriber::set_default(tracing_subscriber::registry().with(self.clone()))
        }

        fn count(&self, text: &str) -> usize {
            self.0.lock().unwrap().iter().filter(|message| message.contains(text)).count()
        }
    }

    impl<S: Subscriber> Layer<S> for LogMessages {
        fn on_event(&self, event: &tracing::Event<'_>, _ctx: Context<'_, S>) {
            let mut visitor = MessageVisitor::default();
            event.record(&mut visitor);
            self.0.lock().unwrap().push(visitor.0);
        }
    }

    #[derive(Default)]
    struct MessageVisitor(String);

    impl Visit for MessageVisitor {
        fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
            if field.name() == "message" {
                self.0 = format!("{value:?}");
            }
        }
    }

    #[rstest]
    #[case::shorter_than_the_maximum(Duration::from_secs(600), Duration::from_secs(600))]
    #[case::equal_to_the_maximum(MAX_TRANSITION, MAX_TRANSITION)]
    #[case::longer_than_the_maximum(Duration::from_secs(3 * 60 * 60), MAX_TRANSITION)]
    fn clamp_transition_limits_the_transition_to_the_maximum(#[case] transition: Duration, #[case] expected: Duration) {
        assert_eq!(clamp_transition("device", transition), expected);
    }
}
