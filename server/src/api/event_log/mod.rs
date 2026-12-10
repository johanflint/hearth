mod event_response;
mod list_event_log;

use crate::api::ApiState;
use crate::api::event_log::list_event_log::list_event_log;
use axum::Router;
use axum::routing::get;

pub fn router() -> Router<ApiState> {
    Router::new().route("/api/eventlog", get(list_event_log))
}
