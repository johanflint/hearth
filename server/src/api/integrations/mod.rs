use crate::api::ApiState;
use crate::api::integrations::list_integrations::list_integrations;
use axum::Router;
use axum::routing::get;

mod list_integrations;

pub fn router() -> Router<ApiState> {
    Router::new().route("/api/integrations", get(list_integrations))
}
