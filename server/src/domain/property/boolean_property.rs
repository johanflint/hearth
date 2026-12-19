use crate::domain::property::property::ValueKind;
use crate::domain::property::{Property, PropertyError, PropertyType, PropertyValue};
use chrono::{DateTime, Utc};
use std::any::Any;

#[derive(Clone, PartialEq, Debug)]
pub struct BooleanProperty {
    name: String,
    property_type: PropertyType,
    readonly: bool,
    changed_at: Option<DateTime<Utc>>,
    external_id: Option<String>,
    value: bool,
}

impl BooleanProperty {
    pub fn new(
        name: String,
        property_type: PropertyType,
        readonly: bool,
        external_id: Option<String>,
        value: bool,
    ) -> Self {
        BooleanProperty { name, property_type, readonly, changed_at: None, external_id, value }
    }

    pub fn value(&self) -> bool {
        self.value
    }

    // This function does not check the readonly value as the value comes from an observer and the system
    // must be in sync with the observed system.
    pub fn set_value(&mut self, value: bool) -> Result<(), PropertyError> {
        self.value = value;
        Ok(())
    }
}

impl Property for BooleanProperty {
    fn name(&self) -> &str {
        &self.name
    }

    fn property_type(&self) -> PropertyType {
        self.property_type
    }

    fn value_kind(&self) -> ValueKind {
        ValueKind::Boolean
    }

    fn readonly(&self) -> bool {
        self.readonly
    }

    fn changed_at(&self) -> Option<DateTime<Utc>> {
        self.changed_at
    }

    fn set_changed_at(&mut self, at: DateTime<Utc>) {
        self.changed_at = Some(at);
    }

    fn external_id(&self) -> Option<&str> {
        self.external_id.as_deref()
    }

    fn property_value(&self) -> Option<PropertyValue> {
        Some(PropertyValue::Boolean(self.value))
    }

    fn value_string(&self) -> String {
        self.value.to_string()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn eq_dyn(&self, other: &dyn Property) -> bool {
        other.as_any().downcast_ref::<BooleanProperty>().map_or(false, |o| self == o)
    }

    fn clone_box(&self) -> Box<dyn Property> {
        Box::new(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn set_value_updates_the_value_if_the_property_is_editable() {
        let mut property = BooleanProperty {
            name: "on".to_string(),
            property_type: PropertyType::On,
            readonly: false,
            changed_at: None,
            external_id: None,
            value: false,
        };

        let result = property.set_value(true);

        assert!(result.is_ok());
        assert_eq!(result.unwrap(), ());
        assert_eq!(property.value, true);
    }

    #[test]
    fn set_value_updates_the_value_even_if_the_property_is_readonly() {
        let mut property = BooleanProperty {
            name: "on".to_string(),
            property_type: PropertyType::On,
            readonly: true,
            changed_at: None,
            external_id: None,
            value: false,
        };

        let result = property.set_value(true);

        assert!(result.is_ok());
        assert_eq!(result.unwrap(), ());
        assert_eq!(property.value, true);
    }
}
