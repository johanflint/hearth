use crate::api::ApiState;
use crate::api::error::ErrorResponse;
use crate::domain::{User, Value};
use crate::services::ControlDeviceError;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde::Deserialize;
use std::collections::HashMap;
use std::time::Duration;
use tracing::info;

pub(super) async fn control_device(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    Extension(user): Extension<User>,
    Json(request): Json<ControlDeviceRequest>,
) -> Result<Response, Response> {
    info!(device_id = id, user_id = user.id, "📥 Received request to control device '{id}': {:?}", request.properties);
    state
        .device_service
        .control_device(&user, &id, request.properties, request.transition)
        .await
        .map_err(control_error_response)?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

fn control_error_response(err: ControlDeviceError) -> Response {
    match &err {
        ControlDeviceError::NotFound => StatusCode::NOT_FOUND.into_response(),
        ControlDeviceError::UnknownProperty(_) => {
            (StatusCode::UNPROCESSABLE_ENTITY, Json(ErrorResponse::new("unknownProperty", err.to_string())))
                .into_response()
        }
        ControlDeviceError::ReadonlyProperty(_) => {
            (StatusCode::UNPROCESSABLE_ENTITY, Json(ErrorResponse::new("readonlyProperty", err.to_string())))
                .into_response()
        }
        ControlDeviceError::InvalidValue { .. } => {
            (StatusCode::UNPROCESSABLE_ENTITY, Json(ErrorResponse::new("invalidValue", err.to_string())))
                .into_response()
        }
        ControlDeviceError::NotClaimable => {
            (StatusCode::CONFLICT, Json(ErrorResponse::new_code_only("deviceNotClaimable"))).into_response()
        }
        ControlDeviceError::MissingIntegration => {
            (StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse::new_code_only("deviceWithoutIntegration")))
                .into_response()
        }
        ControlDeviceError::Failed(_) => {
            (StatusCode::BAD_GATEWAY, Json(ErrorResponse::new("controlFailed", err.to_string()))).into_response()
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ControlDeviceRequest {
    properties: HashMap<String, Value>,
    #[serde(default, with = "humantime_serde")]
    transition: Option<Duration>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::devices::router;
    use crate::api::devices::test_support::state_with_devices;
    use crate::api::test_support::body_json;
    use crate::claim_registry::ClaimOrigin;
    use crate::domain::property::{BooleanProperty, PropertyType};
    use crate::domain::{Command, CommandFailure, Controller, Device, DispatchId, FailureReason, controller_registry};
    use crate::test_support::{DeviceBuilder, user};
    use async_trait::async_trait;
    use axum::body::Body;
    use axum::http::{Request, header};
    use http_body_util::BodyExt;
    use rstest::rstest;
    use serde_json::json;
    use std::sync::Arc;
    use tower::ServiceExt;

    // The controller registry is global, so these tests use controller ids that no other test uses
    const STUB_CONTROLLER_ID: &str = "control_device_stub";
    const FAILING_CONTROLLER_ID: &str = "control_device_failing";

    async fn call_control_device(state: ApiState, id: &str, body: serde_json::Value) -> Response {
        call_control_device_with_content_type(state, id, "application/merge-patch+json", body).await
    }

    async fn call_control_device_with_content_type(
        state: ApiState,
        id: &str,
        content_type: &str,
        body: serde_json::Value,
    ) -> Response {
        let request = Request::builder()
            .method("PATCH")
            .uri(format!("/api/devices/{id}"))
            .header(header::CONTENT_TYPE, content_type)
            .body(Body::from(body.to_string()))
            .unwrap();

        router().layer(Extension(user())).with_state(state).oneshot(request).await.unwrap()
    }

    /// A lamp with a writable `on` and a readonly `reachable` property
    fn lamp(controller_id: Option<&'static str>) -> Device {
        controller_registry::register_controller(STUB_CONTROLLER_ID, Arc::new(StubController));
        controller_registry::register_controller(FAILING_CONTROLLER_ID, Arc::new(FailingController));

        let on = BooleanProperty::new("on".to_string(), PropertyType::On, false, None, false);
        let reachable = BooleanProperty::new("reachable".to_string(), PropertyType::On, true, None, true);
        let mut lamp = DeviceBuilder::new("lamp").with_properties(vec![Box::new(on), Box::new(reachable)]).build();
        lamp.controller_id = controller_id;
        lamp
    }

    #[tokio::test]
    async fn control_device_returns_no_content_and_claims_the_device() {
        let state = state_with_devices(vec![lamp(Some(STUB_CONTROLLER_ID))]);
        let claim_registry = Arc::clone(&state.claim_registry);

        let response = call_control_device(state, "lamp", json!({ "properties": { "on": true } })).await;

        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        assert_eq!(claim_registry.claimed_by("lamp").map(|claim| claim.origin), Some(ClaimOrigin::External));
    }

    #[tokio::test]
    async fn control_device_accepts_plain_json() {
        let state = state_with_devices(vec![lamp(Some(STUB_CONTROLLER_ID))]);

        let response = call_control_device_with_content_type(
            state,
            "lamp",
            "application/json",
            json!({ "properties": { "on": true } }),
        )
        .await;

        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    }

    #[rstest]
    #[case::without_a_transition(json!({ "properties": {} }), None)]
    #[case::with_a_transition(json!({ "properties": {}, "transition": "1m 30s" }), Some(Duration::from_secs(90)))]
    fn control_device_request_reads_the_transition_as_a_duration(
        #[case] body: serde_json::Value,
        #[case] expected: Option<Duration>,
    ) {
        let request: ControlDeviceRequest = serde_json::from_value(body).unwrap();

        assert_eq!(request.transition, expected);
    }

    #[tokio::test]
    async fn control_device_returns_unprocessable_entity_without_claiming_for_an_invalid_transition() {
        let state = state_with_devices(vec![lamp(Some(STUB_CONTROLLER_ID))]);
        let claim_registry = Arc::clone(&state.claim_registry);

        let response =
            call_control_device(state, "lamp", json!({ "properties": { "on": true }, "transition": "soon" })).await;

        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(claim_registry.claimed_by("lamp"), None);
    }

    #[tokio::test]
    async fn control_device_returns_not_found_without_a_body_for_an_unknown_device() {
        let state = state_with_devices(vec![]);

        let response = call_control_device(state, "lamp", json!({ "properties": { "on": true } })).await;

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert!(response.into_body().collect().await.unwrap().to_bytes().is_empty());
    }

    #[tokio::test]
    async fn control_device_returns_unprocessable_entity_for_an_unknown_property() {
        let state = state_with_devices(vec![lamp(Some(STUB_CONTROLLER_ID))]);

        let response = call_control_device(state, "lamp", json!({ "properties": { "brightness": 50 } })).await;

        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            body_json(response).await,
            json!({ "code": "unknownProperty", "message": "device has no property 'brightness'" })
        );
    }

    #[tokio::test]
    async fn control_device_returns_unprocessable_entity_for_a_readonly_property() {
        let state = state_with_devices(vec![lamp(Some(STUB_CONTROLLER_ID))]);

        let response = call_control_device(state, "lamp", json!({ "properties": { "reachable": false } })).await;

        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            body_json(response).await,
            json!({ "code": "readonlyProperty", "message": "property 'reachable' is readonly" })
        );
    }

    #[tokio::test]
    async fn control_device_returns_unprocessable_entity_for_a_value_of_another_kind() {
        let state = state_with_devices(vec![lamp(Some(STUB_CONTROLLER_ID))]);

        let response = call_control_device(state, "lamp", json!({ "properties": { "on": 1 } })).await;

        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            body_json(response).await,
            json!({ "code": "invalidValue", "message": "property 'on' expects a boolean value, not a number value" })
        );
    }

    #[tokio::test]
    async fn control_device_rejects_null_as_a_property_cannot_be_removed() {
        let state = state_with_devices(vec![lamp(Some(STUB_CONTROLLER_ID))]);

        let response = call_control_device(state, "lamp", json!({ "properties": { "on": null } })).await;

        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn control_device_returns_conflict_for_a_device_that_is_not_claimable() {
        let state = state_with_devices(vec![Device { claimable: false, ..lamp(Some(STUB_CONTROLLER_ID)) }]);

        let response = call_control_device(state, "lamp", json!({ "properties": { "on": true } })).await;

        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert_eq!(body_json(response).await, json!({ "code": "deviceNotClaimable" }));
    }

    #[tokio::test]
    async fn control_device_returns_internal_server_error_for_a_device_without_an_integration() {
        let state = state_with_devices(vec![lamp(None)]);

        let response = call_control_device(state, "lamp", json!({ "properties": { "on": true } })).await;

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body_json(response).await, json!({ "code": "deviceWithoutIntegration" }));
    }

    #[tokio::test]
    async fn control_device_returns_bad_gateway_when_the_integration_fails() {
        let state = state_with_devices(vec![lamp(Some(FAILING_CONTROLLER_ID))]);

        let response = call_control_device(state, "lamp", json!({ "properties": { "on": true } })).await;

        assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
        assert_eq!(
            body_json(response).await,
            json!({ "code": "controlFailed", "message": "integration failed to control the device" })
        );
    }

    #[derive(Debug)]
    struct StubController;

    #[async_trait]
    impl Controller for StubController {
        async fn execute(&self, _dispatch_id: DispatchId, _command: Command) -> Result<(), Vec<CommandFailure>> {
            Ok(())
        }
    }

    #[derive(Debug)]
    struct FailingController;

    #[async_trait]
    impl Controller for FailingController {
        async fn execute(&self, _dispatch_id: DispatchId, command: Command) -> Result<(), Vec<CommandFailure>> {
            let Command::ControlDevice { device, .. } = command else { return Ok(()) };
            Err(vec![CommandFailure {
                device_id: device.id.clone(),
                reason: FailureReason::Unreachable,
                detail: "timed out".to_string(),
            }])
        }
    }
}
