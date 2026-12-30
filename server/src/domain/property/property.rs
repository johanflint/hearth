use crate::domain::property::property_value::PropertyValue;
use chrono::{DateTime, Utc};
use std::any::Any;
use std::fmt;
use std::fmt::{Debug, Formatter};
use thiserror::Error;

#[allow(dead_code)]
pub trait Property: Debug + Send + Sync {
    fn name(&self) -> &str;
    fn property_type(&self) -> PropertyType;
    fn value_kind(&self) -> ValueKind;
    /// Determines if the property may be set from a flow
    fn readonly(&self) -> bool;
    /// When the property was last changed
    fn changed_at(&self) -> Option<DateTime<Utc>>;
    /// Records when the value changed
    fn set_changed_at(&mut self, at: DateTime<Utc>);
    fn external_id(&self) -> Option<&str>;

    /// Returns the value of the property, or None when it has none
    fn property_value(&self) -> Option<PropertyValue>;
    /// Returns a string representation of the value of the property
    fn value_string(&self) -> String;

    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn eq_dyn(&self, other: &dyn Property) -> bool;
    fn clone_box(&self) -> Box<dyn Property>;
}

impl Clone for Box<dyn Property> {
    fn clone(&self) -> Box<dyn Property> {
        self.clone_box()
    }
}

impl PartialEq for dyn Property {
    fn eq(&self, other: &Self) -> bool {
        self.eq_dyn(other)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ValueKind {
    Boolean,
    Color,
    DateTime,
    Enum,
    None,
    Number,
}

impl fmt::Display for ValueKind {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let kind = match self {
            ValueKind::Boolean => "boolean",
            ValueKind::Color => "color",
            ValueKind::DateTime => "datetime",
            ValueKind::Enum => "enum",
            ValueKind::None => "none",
            ValueKind::Number => "number",
        };
        f.write_str(kind)
    }
}

// Semantic property type
#[derive(PartialEq, Debug, Clone, Copy)]
pub enum PropertyType {
    BatteryLevel,
    BatteryState,
    Brightness,
    Button,
    ButtonLastChanged,
    Color,
    ColorTemperature,
    ContactSensor,
    ContactSensorLastChanged,
    Connectivity,
    Effect,
    EffectSpeed,
    Enabled,
    Illuminance,
    IlluminanceLastChanged,
    Motion,
    MotionLastChanged,
    MotionSensitivity,
    On,
    Presence,
    SignalStrength,
    Tampered,
    TamperedLastChanged,
    Temperature,
    TemperatureLastChanged,
}

// Identifies aproperty either by its well-known name or by the controller-owned
// external_id resource.
#[derive(PartialEq, Debug)]
pub enum PropertyLocator {
    Name(String),
    ExternalId(String),
}

#[derive(Error, PartialEq, Debug)]
pub enum PropertyError {
    #[error("unable to modify readonly property")]
    ReadOnly,
    #[error("value is smaller than the minimum value")]
    ValueTooSmall,
    #[error("value is larger than the maximum value")]
    ValueTooLarge,
    #[error("enum property must have at least oe allowed value")]
    EmptyAllowedValues,
    #[error("unknown value '{value}', allowed values: '{}'", allowed_values.join(", "))]
    UnknownValue { value: String, allowed_values: Vec<String> },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Number;
    use crate::domain::property::{
        BooleanProperty, CartesianCoordinate, ColorProperty, DateTimeProperty, EnumProperty, NumberProperty,
    };
    use rstest::rstest;

    #[rstest]
    #[case::boolean(ValueKind::Boolean, "boolean")]
    #[case::color(ValueKind::Color, "color")]
    #[case::datetime(ValueKind::DateTime, "datetime")]
    #[case::enumeration(ValueKind::Enum, "enum")]
    #[case::number(ValueKind::Number, "number")]
    fn value_kind_displays_in_lowercase(#[case] kind: ValueKind, #[case] expected: &str) {
        assert_eq!(kind.to_string(), expected);
    }

    #[rstest]
    #[case::boolean(Box::new(BooleanProperty::new("on".to_string(), PropertyType::On, false, None, true)), ValueKind::Boolean)]
    #[case::color(Box::new(ColorProperty::new("color".to_string(), PropertyType::Color, false, None, CartesianCoordinate::new(0.3, 0.3), None)), ValueKind::Color)]
    #[case::datetime(Box::new(DateTimeProperty::new("motion_last_changed".to_string(), PropertyType::MotionLastChanged, true, None, None)), ValueKind::DateTime)]
    #[case::enumeration(Box::new(EnumProperty::new("button".to_string(), PropertyType::Button, true, None, None, vec!["pressed".to_string()]).unwrap()), ValueKind::Enum)]
    #[case::number(Box::new(NumberProperty::builder("brightness".to_string(), PropertyType::Brightness, false).build()), ValueKind::Number)]
    fn property_value_kind_matches_its_value(#[case] property: Box<dyn Property>, #[case] expected: ValueKind) {
        assert_eq!(property.value_kind(), expected);
    }

    #[rstest]
    #[case::boolean(Box::new(BooleanProperty::new("on".to_string(), PropertyType::On, false, None, true)), Some(PropertyValue::Boolean(true)))]
    #[case::color(Box::new(ColorProperty::new("color".to_string(), PropertyType::Color, false, None, CartesianCoordinate::new(0.3, 0.4), None)), Some(PropertyValue::Color(CartesianCoordinate::new(0.3, 0.4))))]
    #[case::datetime(Box::new(DateTimeProperty::new("motion_last_changed".to_string(), PropertyType::MotionLastChanged, true, None, Some(changed_at()))), Some(PropertyValue::DateTime(changed_at())))]
    #[case::datetime_without_value(Box::new(DateTimeProperty::new("motion_last_changed".to_string(), PropertyType::MotionLastChanged, true, None, None)), None)]
    #[case::enumeration(Box::new(EnumProperty::new("button".to_string(), PropertyType::Button, true, None, Some("pressed".to_string()), vec!["pressed".to_string()]).unwrap()), Some(PropertyValue::Enum("pressed".to_string())))]
    #[case::enumeration_without_value(Box::new(EnumProperty::new("button".to_string(), PropertyType::Button, true, None, None, vec!["pressed".to_string()]).unwrap()), None)]
    #[case::number(Box::new(NumberProperty::builder("brightness".to_string(), PropertyType::Brightness, false).float(Some(21.5), None, None).build()), Some(PropertyValue::Number(Number::Float(21.5))))]
    #[case::number_without_value(Box::new(NumberProperty::builder("brightness".to_string(), PropertyType::Brightness, false).float(None, None, None).build()), None)]
    fn property_value_returns_its_value(#[case] property: Box<dyn Property>, #[case] expected: Option<PropertyValue>) {
        assert_eq!(property.property_value(), expected);
    }

    fn changed_at() -> DateTime<Utc> {
        "2026-12-18T19:00:00Z".parse().unwrap()
    }
}
