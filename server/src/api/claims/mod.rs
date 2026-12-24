use crate::api::ApiState;
use crate::api::claims::list_claims::list_claims;
use axum::Router;
use axum::routing::get;

mod list_claims;

pub fn router() -> Router<ApiState> {
    Router::new().route("/api/claims", get(list_claims))
}
