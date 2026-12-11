use crate::repositories::EventKind;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum EventKindFilter {
    PropertyChanged,
    CommandFailed,
    FlowFailed,
}

impl From<EventKindFilter> for EventKind {
    fn from(filter: EventKindFilter) -> Self {
        match filter {
            EventKindFilter::PropertyChanged => EventKind::PropertyChanged,
            EventKindFilter::CommandFailed => EventKind::CommandFailed,
            EventKindFilter::FlowFailed => EventKind::FlowFailed,
        }
    }
}
