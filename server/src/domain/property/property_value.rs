use crate::domain::Number;
use crate::domain::property::CartesianCoordinate;
use chrono::{DateTime, Utc};

/// The bare value of a property, without its unit or gamut
#[derive(Clone, Debug, PartialEq)]
pub enum PropertyValue {
    Boolean(bool),
    Color(CartesianCoordinate),
    DateTime(DateTime<Utc>),
    Enum(String),
    Number(Number),
}
