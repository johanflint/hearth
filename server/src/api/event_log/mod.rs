mod event_kind_filter;
mod event_response;
mod list_event_log;
mod non_empty;
mod stream_event_log;

use crate::api::ApiState;
use crate::api::event_log::list_event_log::list_event_log;
use crate::api::event_log::stream_event_log::stream_event_log;
use axum::Router;
use axum::routing::get;

pub fn router() -> Router<ApiState> {
    Router::new().route("/api/eventlog", get(list_event_log)).route("/api/eventlog/events", get(stream_event_log))
}
