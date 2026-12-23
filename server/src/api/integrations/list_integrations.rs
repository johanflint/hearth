use crate::api::ApiState;
use crate::api::gateway_view::GatewayView;
use axum::Json;
use axum::extract::State;
use serde::Serialize;

pub(super) async fn list_integrations(State(state): State<ApiState>) -> Json<IntegrationsResponse> {
    let gateways = state.device_service.gateways();
    let integrations = state
        .integrations
        .iter()
        .map(|integration| IntegrationView {
            id: integration.id(),
            name: integration.name(),
            status: integration.status().to_string(),
            gateways: gateways
                .get(integration.id())
                .into_iter()
                .flatten()
                .map(|gateway| GatewayView::from(gateway.as_ref()))
                .collect(),
        })
        .collect();

    Json(IntegrationsResponse { integrations })
}

#[derive(Debug, Serialize)]
pub(super) struct IntegrationsResponse {
    integrations: Vec<IntegrationView>,
}

#[derive(Debug, Serialize)]
struct IntegrationView {
    id: &'static str,
    name: &'static str,
    status: String,
    gateways: Vec<GatewayView>,
}

#[cfg(test)]
mod tests {
    use crate::api::integrations::router;
    use crate::api::test_support::{body_json, create_state_with_snapshot, stub_integration};
    use crate::domain::{Gateway, IntegrationStatus};
    use crate::store::StoreSnapshot;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use serde_json::json;
    use std::collections::HashMap;
    use std::sync::Arc;
    use tower::ServiceExt;

    #[tokio::test]
    async fn list_integrations_returns_each_integration_with_its_status_and_gateways() {
        let bridge = Gateway {
            id: "bridge".to_string(),
            name: "Hue Bridge".to_string(),
            manufacturer: "Signify Netherlands B.V.".to_string(),
            model_id: "BSB002".to_string(),
            product_name: "Hue Bridge".to_string(),
            software_version: None,
            address: Some("192.168.1.150".to_string()),
        };
        let gateways = HashMap::from([("hue", vec![Arc::new(bridge)]), ("shelly", vec![])]);
        let mut state =
            create_state_with_snapshot(StoreSnapshot { gateways: Arc::new(gateways), ..Default::default() });
        state.integrations = Arc::new([
            stub_integration("hue", "Hue", IntegrationStatus::Degraded),
            stub_integration("shelly", "Shelly", IntegrationStatus::Up),
        ]);

        let request = Request::builder().uri("/api/integrations").body(Body::empty()).unwrap();
        let response = router().with_state(state).oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            body_json(response).await,
            json!({
                "integrations": [
                    {
                        "id": "hue",
                        "name": "Hue",
                        "status": "degraded",
                        "gateways": [{
                            "id": "bridge",
                            "name": "Hue Bridge",
                            "manufacturer": "Signify Netherlands B.V.",
                            "modelId": "BSB002",
                            "productName": "Hue Bridge",
                            "softwareVersion": null,
                            "address": "192.168.1.150"
                        }]
                    },
                    { "id": "shelly", "name": "Shelly", "status": "up", "gateways": [] }
                ]
            })
        );
    }

    #[tokio::test]
    async fn list_integrations_returns_no_gateways_for_an_integration_that_has_not_discovered_yet() {
        let mut state = create_state_with_snapshot(StoreSnapshot::default());
        state.integrations = Arc::new([stub_integration("hue", "Hue", IntegrationStatus::Down)]);

        let request = Request::builder().uri("/api/integrations").body(Body::empty()).unwrap();
        let response = router().with_state(state).oneshot(request).await.unwrap();

        assert_eq!(body_json(response).await["integrations"][0]["gateways"], json!([]));
    }
}
