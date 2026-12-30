use crate::domain::DispatchId;
use crate::hue::domain::{LightChanged, LightRequest};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const ECHO_TIMEOUT: Duration = Duration::from_secs(5);
const BRIGHTNESS_TOLERANCE: f64 = 0.5;
const MIREK_TOLERANCE: u64 = 1;
const XY_TOLERANCE: f64 = 0.002;
const SPEED_TOLERANCE: f64 = 0.005;

#[derive(Default, Debug)]
pub struct PendingWrites {
    writes: Mutex<HashMap<String, Vec<PendingWrite>>>,
}

impl PendingWrites {
    pub fn record(&self, dispatch_id: DispatchId, light_id: &str, request: &LightRequest, now: Instant) {
        let write = PendingWrite::from_request(request, dispatch_id, now + ECHO_TIMEOUT);
        if write.is_empty() {
            return;
        }

        let mut writes = self.writes.lock().unwrap();
        let pending = writes.entry(light_id.to_string()).or_default();
        // Hue sends no event for a no-op write, prune here too so its expectation doesn't linger
        pending.retain(|w| w.expires_at > now);
        pending.push(write);
    }

    /// Returns the dispatch of the write that the change confirms
    pub fn confirm(&self, change: &LightChanged, now: Instant) -> Option<DispatchId> {
        let mut writes = self.writes.lock().unwrap();
        let pending = writes.get_mut(&change.id)?;

        pending.retain(|w| w.expires_at > now);
        let dispatch_id = pending.iter_mut().find_map(|w| w.confirm(change).then_some(w.dispatch_id));
        pending.retain(|w| !w.is_empty());
        if pending.is_empty() {
            writes.remove(&change.id);
        }

        dispatch_id
    }
}

// Values a request sent in Hue units, after clamping, conversion and gamut clipping
// Lights are the only ones that can be claimed
#[derive(Debug)]
struct PendingWrite {
    dispatch_id: DispatchId,
    on: Option<bool>,
    brightness: Option<f64>,
    mirek: Option<u64>,
    xy: Option<(f64, f64)>,
    effect: Option<String>,
    effect_speed: Option<f64>,
    expires_at: Instant,
}

impl PendingWrite {
    fn from_request(request: &LightRequest, dispatch_id: DispatchId, expires_at: Instant) -> Self {
        let effect = request.effects_v2.as_ref().map(|effects| &effects.action);
        // Hue echoes the color and color temperature of an effect as the light's own
        let parameters = effect.and_then(|effect| effect.parameters.as_ref());
        let color_temperature =
            request.color_temperature.as_ref().or(parameters.and_then(|p| p.color_temperature.as_ref()));
        let color = request.color.as_ref().or(parameters.and_then(|p| p.color.as_ref()));

        PendingWrite {
            dispatch_id,
            on: request.on.as_ref().map(|on| on.on),
            brightness: request.dimming.as_ref().map(|dimming| dimming.brightness),
            mirek: color_temperature.map(|color_temperature| color_temperature.mirek),
            xy: color.map(|color| (color.xy.x, color.xy.y)),
            effect: effect.map(|effect| effect.effect.clone()),
            effect_speed: parameters.and_then(|parameters| parameters.speed),
            expires_at,
        }
    }

    fn is_empty(&self) -> bool {
        self.on.is_none()
            && self.brightness.is_none()
            && self.mirek.is_none()
            && self.xy.is_none()
            && self.effect.is_none()
            && self.effect_speed.is_none()
    }

    fn confirm(&mut self, change: &LightChanged) -> bool {
        let on =
            take_if_matches(&mut self.on, change.on.as_ref().map(|on| on.on), |expected, actual| *expected == actual);
        let brightness = take_if_matches(
            &mut self.brightness,
            change.dimming.as_ref().map(|dimming| dimming.brightness),
            |expected, actual| (expected - actual).abs() <= BRIGHTNESS_TOLERANCE,
        );
        let mirek = take_if_matches(
            &mut self.mirek,
            change.color_temperature.as_ref().and_then(|color_temperature| color_temperature.mirek),
            |expected, actual| expected.abs_diff(actual) <= MIREK_TOLERANCE,
        );
        let xy = take_if_matches(
            &mut self.xy,
            change.color.as_ref().map(|color| (color.xy.x, color.xy.y)),
            |expected, actual| {
                (expected.0 - actual.0).abs() <= XY_TOLERANCE && (expected.1 - actual.1).abs() <= XY_TOLERANCE
            },
        );

        let status = change.effects_v2.as_ref().and_then(|effects| effects.status.as_ref());
        let effect = take_if_matches(
            &mut self.effect,
            status.and_then(|status| status.effect.as_deref()),
            |expected, actual| expected == actual,
        );
        let effect_speed = take_if_matches(
            &mut self.effect_speed,
            status.and_then(|status| status.parameters.as_ref()).and_then(|parameters| parameters.speed),
            |expected, actual| (expected - actual).abs() <= SPEED_TOLERANCE,
        );

        on || brightness || mirek || xy || effect || effect_speed
    }
}

// Clears the expected value if the actual value matches it
fn take_if_matches<T, A: Copy>(expected: &mut Option<T>, actual: Option<A>, matches: impl Fn(&T, A) -> bool) -> bool {
    let matched = matches!((expected.as_ref(), actual), (Some(expected), Some(actual)) if matches(expected, actual));
    if matched {
        *expected = None;
    }
    matched
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::property::CartesianCoordinate;
    use crate::hue::domain::On;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    const LIGHT_ID: &str = "light_id";

    fn request(on: Option<bool>, brightness: Option<f64>, mirek: Option<u64>) -> LightRequest {
        LightRequest::new(on.map(|on| On { on }), brightness, mirek, None, None, None, None)
    }

    fn effect_request(effect: &str, speed: Option<f64>, color: Option<CartesianCoordinate>) -> LightRequest {
        LightRequest::new(None, None, None, color, Some(effect.to_string()), speed, None)
    }

    fn change(data: serde_json::Value) -> LightChanged {
        let mut value = json!({ "id": LIGHT_ID, "owner": { "rid": "device_id", "rtype": "device" } });
        value.as_object_mut().unwrap().extend(data.as_object().unwrap().clone());
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn confirm_matches_a_brightness_within_the_tolerance() {
        let pending_writes = PendingWrites::default();
        let now = Instant::now();
        pending_writes.record(DispatchId::new(), LIGHT_ID, &request(None, Some(40.0), None), now);

        assert!(pending_writes.confirm(&change(json!({ "dimming": { "brightness": 39.92 } })), now).is_some());
    }

    #[test]
    fn confirm_rejects_a_brightness_outside_the_tolerance() {
        let pending_writes = PendingWrites::default();
        let now = Instant::now();
        pending_writes.record(DispatchId::new(), LIGHT_ID, &request(None, Some(40.0), None), now);

        assert!(pending_writes.confirm(&change(json!({ "dimming": { "brightness": 80.0 } })), now).is_none());
    }

    #[test]
    fn confirm_rejects_an_unknown_light() {
        let pending_writes = PendingWrites::default();

        assert!(
            pending_writes.confirm(&change(json!({ "dimming": { "brightness": 40.0 } })), Instant::now()).is_none()
        );
    }

    #[test]
    fn confirm_rejects_an_expired_write() {
        let pending_writes = PendingWrites::default();
        let now = Instant::now();
        pending_writes.record(DispatchId::new(), LIGHT_ID, &request(None, Some(40.0), None), now);

        assert!(
            pending_writes.confirm(&change(json!({ "dimming": { "brightness": 40.0 } })), now + ECHO_TIMEOUT).is_none()
        );
    }

    #[test]
    fn confirm_matches_a_mirek_with_its_linked_color() {
        let pending_writes = PendingWrites::default();
        let now = Instant::now();
        pending_writes.record(DispatchId::new(), LIGHT_ID, &request(None, None, Some(366)), now);

        let change = change(
            json!({ "color": { "xy": { "x": 0.4584, "y": 0.41 } }, "color_temperature": { "mirek": 367, "mirek_valid": true } }),
        );
        assert!(pending_writes.confirm(&change, now).is_some());
    }

    #[test]
    fn confirm_matches_fields_reported_in_separate_updates() {
        let pending_writes = PendingWrites::default();
        let now = Instant::now();
        let dispatch_id = DispatchId::new();
        pending_writes.record(dispatch_id, LIGHT_ID, &request(Some(true), Some(40.0), None), now);

        assert_eq!(pending_writes.confirm(&change(json!({ "on": { "on": true } })), now), Some(dispatch_id));
        assert_eq!(
            pending_writes.confirm(&change(json!({ "dimming": { "brightness": 40.0 } })), now),
            Some(dispatch_id)
        );
    }

    #[test]
    fn confirm_consumes_the_matched_field() {
        let pending_writes = PendingWrites::default();
        let now = Instant::now();
        pending_writes.record(DispatchId::new(), LIGHT_ID, &request(None, Some(40.0), None), now);
        pending_writes.confirm(&change(json!({ "dimming": { "brightness": 40.0 } })), now);

        assert!(pending_writes.confirm(&change(json!({ "dimming": { "brightness": 40.0 } })), now).is_none());
    }

    #[test]
    fn confirm_matches_the_echoes_of_consecutive_writes() {
        let pending_writes = PendingWrites::default();
        let now = Instant::now();
        let (first, second) = (DispatchId::new(), DispatchId::new());
        pending_writes.record(first, LIGHT_ID, &request(None, Some(40.0), None), now);
        pending_writes.record(second, LIGHT_ID, &request(None, Some(60.0), None), now);

        assert_eq!(pending_writes.confirm(&change(json!({ "dimming": { "brightness": 60.0 } })), now), Some(second));
        assert_eq!(pending_writes.confirm(&change(json!({ "dimming": { "brightness": 40.0 } })), now), Some(first));
    }

    #[test]
    fn confirm_matches_an_effect() {
        let pending_writes = PendingWrites::default();
        let now = Instant::now();
        let dispatch_id = DispatchId::new();
        pending_writes.record(dispatch_id, LIGHT_ID, &effect_request("candle", None, None), now);

        let change = change(json!({ "effects_v2": { "status": { "effect": "candle" } } }));
        assert_eq!(pending_writes.confirm(&change, now), Some(dispatch_id));
    }

    #[test]
    fn confirm_rejects_another_effect() {
        let pending_writes = PendingWrites::default();
        let now = Instant::now();
        pending_writes.record(DispatchId::new(), LIGHT_ID, &effect_request("candle", None, None), now);

        let change = change(json!({ "effects_v2": { "status": { "effect": "fire" } } }));
        assert!(pending_writes.confirm(&change, now).is_none());
    }

    #[test]
    fn confirm_matches_an_effect_speed_within_the_tolerance() {
        let pending_writes = PendingWrites::default();
        let now = Instant::now();
        pending_writes.record(DispatchId::new(), LIGHT_ID, &effect_request("candle", Some(0.7), None), now);

        let change = change(json!({ "effects_v2": { "status": { "parameters": { "speed": 0.6984 } } } }));
        assert!(pending_writes.confirm(&change, now).is_some());
    }

    #[test]
    fn confirm_rejects_an_effect_speed_outside_the_tolerance() {
        let pending_writes = PendingWrites::default();
        let now = Instant::now();
        pending_writes.record(DispatchId::new(), LIGHT_ID, &effect_request("candle", Some(0.7), None), now);

        let change = change(json!({ "effects_v2": { "status": { "parameters": { "speed": 0.5 } } } }));
        assert!(pending_writes.confirm(&change, now).is_none());
    }

    #[test]
    fn confirm_matches_the_color_of_an_effect_reported_as_the_light_color() {
        let pending_writes = PendingWrites::default();
        let now = Instant::now();
        let request = effect_request("candle", None, Some(CartesianCoordinate::new(0.2, 0.1)));
        pending_writes.record(DispatchId::new(), LIGHT_ID, &request, now);

        assert!(pending_writes.confirm(&change(json!({ "color": { "xy": { "x": 0.2, "y": 0.1 } } })), now).is_some());
    }

    #[test]
    fn record_prunes_expired_writes() {
        let pending_writes = PendingWrites::default();
        let now = Instant::now();
        pending_writes.record(DispatchId::new(), LIGHT_ID, &request(None, Some(40.0), None), now);
        pending_writes.record(DispatchId::new(), LIGHT_ID, &request(None, Some(60.0), None), now + ECHO_TIMEOUT);

        assert_eq!(pending_writes.writes.lock().unwrap()[LIGHT_ID].len(), 1);
    }
}
