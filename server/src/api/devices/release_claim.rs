use crate::api::ApiState;
use crate::api::devices::retrieve_device::retrieve_error_response;
use crate::api::error::ErrorResponse;
use crate::claim_registry::NotClaimable;
use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use tracing::info;

pub(super) async fn release_claim(Path(id): Path<String>, State(state): State<ApiState>) -> Result<Response, Response> {
    let device = state.device_service.retrieve_device(&id).map_err(retrieve_error_response)?;
    state.claim_registry.release(&device).map_err(not_claimable_response)?;
    info!(device_id = id, "📥 Received request to release the claim of device '{}'... OK", device.name);

    Ok(StatusCode::NO_CONTENT.into_response())
}

fn not_claimable_response(_: NotClaimable) -> Response {
    (StatusCode::CONFLICT, Json(ErrorResponse::new_code_only("deviceNotClaimable"))).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::devices::router;
    use crate::api::devices::test_support::{device, state_with_devices};
    use crate::api::test_support::body_json;
    use crate::claim_registry::ClaimOrigin;
    use crate::domain::Device;
    use axum::body::Body;
    use axum::http::Request;
    use serde_json::json;
    use std::sync::Arc;
    use tower::ServiceExt;

    async fn call_release_claim(state: ApiState, id: &str) -> Response {
        let request =
            Request::builder().method("DELETE").uri(format!("/api/devices/{id}/claim")).body(Body::empty()).unwrap();

        router().with_state(state).oneshot(request).await.unwrap()
    }

    #[tokio::test]
    async fn release_claim_releases_the_claim_of_the_device() {
        let lamp = device("lamp", "Lamp");
        let state = state_with_devices(vec![lamp.clone()]);
        let claim_registry = Arc::clone(&state.claim_registry);
        claim_registry.claim(&lamp, ClaimOrigin::External).unwrap();

        let response = call_release_claim(state, "lamp").await;

        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        assert_eq!(claim_registry.claimed_by("lamp"), None);
    }

    #[tokio::test]
    async fn release_claim_of_an_unclaimed_device_succeeds() {
        let state = state_with_devices(vec![device("lamp", "Lamp")]);

        let response = call_release_claim(state, "lamp").await;

        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn release_claim_returns_not_found_for_an_unknown_device() {
        let state = state_with_devices(vec![]);

        let response = call_release_claim(state, "lamp").await;

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn release_claim_returns_conflict_for_a_device_that_is_not_claimable() {
        let state = state_with_devices(vec![Device { claimable: false, ..device("lamp", "Lamp") }]);

        let response = call_release_claim(state, "lamp").await;

        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert_eq!(body_json(response).await, json!({ "code": "deviceNotClaimable" }));
    }
}
