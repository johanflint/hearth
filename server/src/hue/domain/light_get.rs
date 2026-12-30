use crate::domain::property::{CartesianCoordinate, Gamut};
use crate::hue::domain::hue_response::HueOwner;
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const NO_EFFECT: &str = "no_effect";

// API: https://developers.meethue.com/develop/hue-api-v2/api-reference/#resource_light_get
#[derive(Debug, Deserialize)]
pub struct LightGet {
    pub id: String,
    pub owner: HueOwner,
    pub on: On,
    pub dimming: Option<Dimming>,
    pub color_temperature: Option<ColorTemperature>,
    pub color: Option<Color>,
    pub effects_v2: Option<Effects>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct LightRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on: Option<On>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dimming: Option<SetDimming>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_temperature: Option<SetColorTemperature>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<SetColor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dynamics: Option<SetDynamics>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effects_v2: Option<SetEffects>,
}

impl LightRequest {
    pub fn new(
        on: Option<On>,
        dimming: Option<f64>,
        color_temperature: Option<u64>,
        color: Option<CartesianCoordinate>,
        effect: Option<String>,
        effect_speed: Option<f64>,
        transition: Option<Duration>,
    ) -> Self {
        let color_temperature = color_temperature.map(|c| SetColorTemperature { mirek: c });
        let color = color.map(SetColor::new);
        // Setting the color stops a playing effect, so the colo of an effect is one of its parameters
        let (color_temperature, color, effects_v2) = match effect {
            Some(effect) if effect != NO_EFFECT => {
                let parameters = SetEffectParameters { color, color_temperature, speed: effect_speed };
                (None, None, Some(SetEffects::new(effect, parameters)))
            }
            effect => {
                (color_temperature, color, effect.map(|effect| SetEffects::new(effect, SetEffectParameters::default())))
            }
        };

        LightRequest {
            on,
            dimming: dimming.map(|brightness| SetDimming { brightness }),
            color_temperature,
            color,
            dynamics: transition.map(|t| SetDynamics { duration: u64::try_from(t.as_millis()).unwrap_or(u64::MAX) }),
            effects_v2,
        }
    }
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct On {
    pub on: bool,
}

#[derive(Debug, Deserialize)]
pub struct Dimming {
    pub brightness: f64,
    pub min_dim_level: Option<f64>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct SetDimming {
    pub brightness: f64,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct SetColorTemperature {
    pub mirek: u64,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct SetColor {
    pub xy: Xy,
}

impl SetColor {
    fn new(color: CartesianCoordinate) -> Self {
        SetColor { xy: Xy { x: color.x(), y: color.y() } }
    }
}

#[derive(Debug, PartialEq, Serialize)]
pub struct SetDynamics {
    pub duration: u64, // milliseconds
}

#[derive(Debug, PartialEq, Serialize)]
pub struct SetEffects {
    pub action: SetEffectAction,
}

impl SetEffects {
    pub fn new(effect: String, parameters: SetEffectParameters) -> Self {
        let parameters = (parameters != SetEffectParameters::default()).then_some(parameters);
        SetEffects { action: SetEffectAction { effect, parameters } }
    }
}

#[derive(Debug, PartialEq, Serialize)]
pub struct SetEffectAction {
    pub effect: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parameters: Option<SetEffectParameters>,
}

// Hue resets the parameters that are left out to the defaults of the effect
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct SetEffectParameters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<SetColor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_temperature: Option<SetColorTemperature>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>, // >= 0 && <= 1
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
pub struct ColorTemperature {
    pub mirek: Option<u64>, // >= 153 && <= 500, color temperature in mirek or null when the light color is not in the ct spectrum
    pub mirek_valid: bool,
    pub mirek_schema: MirekSchema,
}

#[derive(Debug, Deserialize)]
pub struct MirekSchema {
    pub mirek_minimum: u64,
    pub mirek_maximum: u64,
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
pub struct Color {
    pub xy: Xy,
    pub gamut: Option<ColorGamut>,
    pub gamut_type: GamutType,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
pub struct Xy {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Deserialize)]
pub struct ColorGamut {
    pub red: Xy,
    pub green: Xy,
    pub blue: Xy,
}

impl ColorGamut {
    pub fn take_gamut(&mut self) -> Gamut {
        Gamut::new(
            CartesianCoordinate::new(self.red.x, self.red.y),
            CartesianCoordinate::new(self.green.x, self.green.y),
            CartesianCoordinate::new(self.blue.x, self.blue.y),
        )
    }
}

#[derive(Debug, Deserialize)]
pub enum GamutType {
    A,
    B,
    C,
}

// Effect names are strings, so an effect added by a newer bridge doesn't fail parsing all lights
#[derive(Debug, Deserialize)]
pub struct Effects {
    pub status: EffectsStatus,
}

#[derive(Debug, Deserialize)]
pub struct EffectsStatus {
    pub effect: String,
    pub effect_values: Vec<String>, // the effects that can be reported
    pub parameters: Option<EffectParameters>,
}

// The color and color temperature of an effect are left out, the top-level ones follow them
#[derive(Debug, Deserialize)]
pub struct EffectParameters {
    pub speed: f64, // >= 0 && <= 1
}

#[derive(Debug, Deserialize)]
pub struct LightChanged {
    #[allow(dead_code)]
    pub id: String,
    pub owner: HueOwner,
    pub on: Option<On>,
    pub dimming: Option<Dimming>,
    pub color_temperature: Option<ChangedColorTemperature>,
    pub color: Option<ChangedColor>,
    pub effects_v2: Option<ChangedEffects>,
}

// Events only carry what changed, so everything is optional. The bridge sends the effect and its parameters in
// separate events, and a stopped effect as `no_effect` with `null` parameters.
#[derive(Debug, Deserialize)]
pub struct ChangedEffects {
    pub status: Option<ChangedEffectsStatus>,
}

#[derive(Debug, Deserialize)]
pub struct ChangedEffectsStatus {
    pub effect: Option<String>,
    pub parameters: Option<ChangedEffectParameters>,
}

#[derive(Debug, Deserialize)]
pub struct ChangedEffectParameters {
    pub speed: Option<f64>, // >= 0 && <= 1, absent when only the color of the effect changed
}

#[derive(Debug, Deserialize)]
pub struct ChangedColorTemperature {
    pub mirek: Option<u64>, // >= 153 && <= 500, color temperature in mirek or null when the light color is not in the ct spectrum
    pub mirek_valid: bool,
}

#[derive(Debug, Deserialize)]
pub struct ChangedColor {
    pub xy: Xy,
    pub gamut: Option<ColorGamut>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn light_request_serializes_the_transition_as_dynamics_duration_in_milliseconds() {
        let request =
            LightRequest::new(Some(On { on: false }), None, None, None, None, None, Some(Duration::from_secs(600)));

        assert_eq!(
            serde_json::to_value(request).unwrap(),
            json!({ "on": { "on": false }, "dynamics": { "duration": 600000 } })
        );
    }

    #[test]
    fn light_request_omits_dynamics_without_a_transition() {
        let request = LightRequest::new(Some(On { on: false }), None, None, None, None, None, None);

        assert_eq!(serde_json::to_value(request).unwrap(), json!({ "on": { "on": false } }));
    }

    #[test]
    fn effects_deserialize_the_current_effect() {
        let effects: Effects = serde_json::from_value(json!({
            "action": { "effect_values": ["no_effect", "candle", "fire"] },
            "status": {
                "effect": "fire",
                "effect_values": ["no_effect", "candle", "fire"],
                "parameters": {
                    "color": { "xy": { "x": 0.58, "y": 0.38 } },
                    "color_temperature": { "mirek": 50, "mirek_valid": false },
                    "speed": 0.5
                }
            }
        }))
        .unwrap();

        assert_eq!(effects.status.effect, "fire");
        assert_eq!(effects.status.effect_values, ["no_effect", "candle", "fire"]);
        assert_eq!(effects.status.parameters.unwrap().speed, 0.5);
    }

    #[test]
    fn effects_deserialize_a_status_without_parameters() {
        let effects: Effects = serde_json::from_value(json!({
            "action": { "effect_values": ["no_effect"] },
            "status": { "effect": "no_effect", "effect_values": ["no_effect"] }
        }))
        .unwrap();

        assert!(effects.status.parameters.is_none());
    }
}
