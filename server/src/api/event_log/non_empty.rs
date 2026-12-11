use serde::de::{Error, Unexpected};
use serde::{Deserialize, Deserializer};

/// Rejects an empty string, so `?deviceId=` is a bad request instead of a filter that matches nothing
pub(super) fn non_empty<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let value = String::deserialize(deserializer)?;
    if value.is_empty() {
        return Err(Error::invalid_value(Unexpected::Str(""), &"a non-empty string"));
    }
    Ok(Some(value))
}
