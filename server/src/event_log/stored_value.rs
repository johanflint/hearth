use crate::domain::Number;
use crate::domain::property::{CartesianCoordinate, PropertyValue};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// How a property value is stored as JSON in the event log; changing it makes the stored events unreadable
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum StoredValue {
    Boolean { value: bool },
    Color { x: f64, y: f64 },
    DateTime { value: DateTime<Utc> },
    Enum { value: String },
    Number { value: StoredNumber },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum StoredNumber {
    PositiveInt(u64),
    NegativeInt(i64),
    Float(f64),
}

impl From<PropertyValue> for StoredValue {
    fn from(value: PropertyValue) -> Self {
        match value {
            PropertyValue::Boolean(value) => StoredValue::Boolean { value },
            PropertyValue::Color(xy) => StoredValue::Color { x: xy.x(), y: xy.y() },
            PropertyValue::DateTime(value) => StoredValue::DateTime { value },
            PropertyValue::Enum(value) => StoredValue::Enum { value },
            PropertyValue::Number(value) => StoredValue::Number { value: value.into() },
        }
    }
}

impl From<StoredValue> for PropertyValue {
    fn from(value: StoredValue) -> Self {
        match value {
            StoredValue::Boolean { value } => PropertyValue::Boolean(value),
            StoredValue::Color { x, y } => PropertyValue::Color(CartesianCoordinate::new(x, y)),
            StoredValue::DateTime { value } => PropertyValue::DateTime(value),
            StoredValue::Enum { value } => PropertyValue::Enum(value),
            StoredValue::Number { value } => PropertyValue::Number(value.into()),
        }
    }
}

impl From<Number> for StoredNumber {
    fn from(number: Number) -> Self {
        match number {
            Number::PositiveInt(n) => StoredNumber::PositiveInt(n),
            Number::NegativeInt(n) => StoredNumber::NegativeInt(n),
            Number::Float(n) => StoredNumber::Float(n),
        }
    }
}

impl From<StoredNumber> for Number {
    fn from(number: StoredNumber) -> Self {
        match number {
            StoredNumber::PositiveInt(n) => Number::PositiveInt(n),
            StoredNumber::NegativeInt(n) => Number::NegativeInt(n),
            StoredNumber::Float(n) => Number::Float(n),
        }
    }
}
