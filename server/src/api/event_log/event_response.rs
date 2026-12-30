use crate::api::color_view::CartesianCoordinateView;
use crate::api::number_view::NumberView;
use crate::domain::FailureReason;
use crate::domain::property::PropertyValue;
use crate::repositories::{ChangedProperty, StoredEvent, StoredEventKind, StoredInitiatedBy, StoredTrigger};
use chrono::{DateTime, Utc};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub(super) struct EventResponse {
    id: i64,
    at: DateTime<Utc>,
    #[serde(flatten)]
    event: EventView,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum EventView {
    PropertyChanged {
        device_id: String,
        property_id: String,
        old_value: Option<EventValueView>,
        new_value: Option<EventValueView>,
        initiated_by: InitiatedByView,
    },
    CommandFailed {
        device_id: String,
        dispatch_id: String,
        user_id: Option<String>,
        integration: String,
        reason: ReasonView,
        detail: String,
    },
    FlowFailed {
        flow_id: String,
        trigger: TriggerView,
        detail: String,
    },
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum EventValueView {
    Boolean { value: bool },
    Color { xy: CartesianCoordinateView },
    DateTime { value: DateTime<Utc> },
    Enum { value: String },
    Number { value: NumberView },
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum InitiatedByView {
    Hearth { dispatch_id: String, user_id: Option<String> },
    External,
    Device,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
enum ReasonView {
    Timeout,
    Unreachable,
    RateLimited,
    Rejected,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum TriggerView {
    Schedule,
    StoreChange { changed: Option<ChangedPropertyView> },
    Wake { node_id: String },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ChangedPropertyView {
    device_id: String,
    property_id: String,
}

impl From<StoredEvent> for EventResponse {
    fn from(event: StoredEvent) -> Self {
        EventResponse { id: event.id, at: event.at, event: event.kind.into() }
    }
}

impl From<StoredEventKind> for EventView {
    fn from(kind: StoredEventKind) -> Self {
        match kind {
            StoredEventKind::PropertyChanged { device_id, property_id, old_value, new_value, initiated_by } => {
                EventView::PropertyChanged {
                    device_id,
                    property_id,
                    old_value: old_value.map(Into::into),
                    new_value: new_value.map(Into::into),
                    initiated_by: initiated_by.into(),
                }
            }
            StoredEventKind::CommandFailed { device_id, dispatch_id, user_id, integration, reason, detail } => {
                EventView::CommandFailed {
                    device_id,
                    dispatch_id: dispatch_id.to_string(),
                    user_id,
                    integration,
                    reason: reason.into(),
                    detail,
                }
            }
            StoredEventKind::FlowFailed { flow_id, trigger, detail } => {
                EventView::FlowFailed { flow_id, trigger: trigger.into(), detail }
            }
        }
    }
}

impl From<PropertyValue> for EventValueView {
    fn from(value: PropertyValue) -> Self {
        match value {
            PropertyValue::Boolean(value) => EventValueView::Boolean { value },
            PropertyValue::Color(xy) => EventValueView::Color { xy: (&xy).into() },
            PropertyValue::DateTime(value) => EventValueView::DateTime { value },
            PropertyValue::Enum(value) => EventValueView::Enum { value },
            PropertyValue::Number(value) => EventValueView::Number { value: value.into() },
        }
    }
}

impl From<StoredInitiatedBy> for InitiatedByView {
    fn from(initiated_by: StoredInitiatedBy) -> Self {
        match initiated_by {
            StoredInitiatedBy::Hearth { dispatch_id, user_id } => {
                InitiatedByView::Hearth { dispatch_id: dispatch_id.to_string(), user_id }
            }
            StoredInitiatedBy::External => InitiatedByView::External,
            StoredInitiatedBy::Device => InitiatedByView::Device,
        }
    }
}

impl From<FailureReason> for ReasonView {
    fn from(reason: FailureReason) -> Self {
        match reason {
            FailureReason::Timeout => ReasonView::Timeout,
            FailureReason::Unreachable => ReasonView::Unreachable,
            FailureReason::RateLimited => ReasonView::RateLimited,
            FailureReason::Rejected => ReasonView::Rejected,
        }
    }
}

impl From<StoredTrigger> for TriggerView {
    fn from(trigger: StoredTrigger) -> Self {
        match trigger {
            StoredTrigger::Schedule => TriggerView::Schedule,
            StoredTrigger::StoreChange(changed) => TriggerView::StoreChange { changed: changed.map(Into::into) },
            StoredTrigger::Wake { node_id } => TriggerView::Wake { node_id },
        }
    }
}

impl From<ChangedProperty> for ChangedPropertyView {
    fn from(changed: ChangedProperty) -> Self {
        ChangedPropertyView { device_id: changed.device_id, property_id: changed.property_id }
    }
}
