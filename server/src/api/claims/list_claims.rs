use crate::api::ApiState;
use crate::api::claim_view::ClaimView;
use axum::Json;
use axum::extract::State;
use serde::Serialize;

pub(super) async fn list_claims(State(state): State<ApiState>) -> Json<ClaimsResponse> {
    let mut claims: Vec<_> = state
        .claim_registry
        .claims()
        .into_iter()
        .map(|(device_id, held_claim)| DeviceClaimView { device_id, claim: ClaimView::from(held_claim) })
        .collect();
    // The map has no order, and the list must not change without a change in the claims
    claims.sort_by(|a, b| a.device_id.cmp(&b.device_id));

    Json(ClaimsResponse { claims })
}

#[derive(Debug, Serialize)]
pub(super) struct ClaimsResponse {
    claims: Vec<DeviceClaimView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceClaimView {
    device_id: String,
    #[serde(flatten)]
    claim: ClaimView,
}

#[cfg(test)]
mod tests {
    use crate::api::ApiState;
    use crate::api::claims::router;
    use crate::api::test_support::{body_json, create_state};
    use crate::claim_registry::ClaimOrigin;
    use crate::flow_registry::FlowRegistry;
    use crate::test_support::DeviceBuilder;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use axum::response::Response;
    use serde_json::json;
    use tower::ServiceExt;

    async fn call_list_claims(state: ApiState) -> Response {
        let request = Request::builder().uri("/api/claims").body(Body::empty()).unwrap();

        router().with_state(state).oneshot(request).await.unwrap()
    }

    #[tokio::test]
    async fn list_claims_returns_an_empty_list_without_claims() {
        let state = create_state(FlowRegistry::new(vec![])).state;

        let response = call_list_claims(state).await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(body_json(response).await, json!({ "claims": [] }));
    }

    #[tokio::test]
    async fn list_claims_returns_the_claims_ordered_by_device_id() {
        let state = create_state(FlowRegistry::new(vec![])).state;
        let claim_registry = &state.claim_registry;
        claim_registry.claim(&DeviceBuilder::new("lamp").build(), ClaimOrigin::External).unwrap();
        claim_registry
            .claim(&DeviceBuilder::new("ceiling").build(), ClaimOrigin::Flows(vec!["evening".to_string()]))
            .unwrap();
        let ceiling_claimed_at = claim_registry.claimed_by("ceiling").unwrap().claimed_at;
        let lamp_claimed_at = claim_registry.claimed_by("lamp").unwrap().claimed_at;

        let response = call_list_claims(state).await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            body_json(response).await,
            json!({
                "claims": [
                    {
                        "deviceId": "ceiling",
                        "origin": { "type": "flows", "flowIds": ["evening"] },
                        "claimedAt": ceiling_claimed_at,
                    },
                    {
                        "deviceId": "lamp",
                        "origin": { "type": "external" },
                        "claimedAt": lamp_claimed_at,
                    },
                ]
            })
        );
    }
}
