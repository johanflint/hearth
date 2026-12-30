mod attention;
mod auth;
mod claim_view;
mod claims;
mod color_view;
mod devices;
mod error;
mod event_log;
mod flows;
mod gateway_view;
mod groups;
mod health;
mod integrations;
mod metrics;
mod number_view;
mod owner_view;
mod parse_request;
mod presets;
mod state;
#[cfg(test)]
mod test_support;
mod zones;

use crate::api::auth::Access;
use crate::domain::Permission;
use axum::Router;
use axum::middleware::from_fn_with_state;
pub use state::ApiState;

pub fn router(state: ApiState) -> Router {
    let public = Router::new().merge(health::router()).merge(metrics::router());

    let protected = Router::new()
        .merge(with_access(devices::router(), Permission::ReadDevices, Permission::WriteDevices))
        .merge(with_permission(claims::router(), Permission::ReadDevices))
        .merge(with_access(flows::router(), Permission::ReadFlows, Permission::WriteFlows))
        .merge(with_access(groups::router(), Permission::ReadLayout, Permission::WriteLayout))
        .merge(with_access(zones::router(), Permission::ReadLayout, Permission::WriteLayout))
        .merge(with_access(presets::router(), Permission::ReadPresets, Permission::WritePresets))
        .merge(with_permission(integrations::router(), Permission::ReadDevices))
        .merge(with_permission(attention::router(), Permission::ReadAttention))
        .merge(with_permission(event_log::router(), Permission::ReadEventLog))
        .route_layer(from_fn_with_state(state.clone(), auth::authenticate));

    public.merge(protected).with_state(state)
}

fn with_access(router: Router<ApiState>, read: Permission, write: Permission) -> Router<ApiState> {
    router.route_layer(from_fn_with_state(Access { write, read }, auth::require_access))
}

fn with_permission(router: Router<ApiState>, permission: Permission) -> Router<ApiState> {
    router.route_layer(from_fn_with_state(permission, auth::require_permission))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::test_support::{create_state_with_database, insert_user_with_token};
    use crate::flow_registry::FlowRegistry;
    use axum::body::Body;
    use axum::http::{Method, Request, StatusCode, header};
    use rstest::rstest;
    use tower::ServiceExt;

    async fn get(uri: &str, permissions: Option<&[Permission]>) -> StatusCode {
        send(Method::GET, uri, permissions).await
    }

    async fn send(method: Method, uri: &str, permissions: Option<&[Permission]>) -> StatusCode {
        let (fixture, database) = create_state_with_database(FlowRegistry::new(vec![]));
        let mut request = Request::builder().method(method).uri(uri);
        if let Some(permissions) = permissions {
            request = request.header(header::AUTHORIZATION, insert_user_with_token(&database, permissions).await);
        }
        router(fixture.state).oneshot(request.body(Body::empty()).unwrap()).await.unwrap().status()
    }

    #[rstest]
    #[case::health("/health")]
    #[case::metrics("/metrics")]
    #[tokio::test]
    async fn public_routes_need_no_token(#[case] uri: &str) {
        assert_eq!(get(uri, None).await, StatusCode::OK);
    }

    #[rstest]
    #[case::devices("/api/devices")]
    #[case::claims("/api/claims")]
    #[case::flows("/api/flows")]
    #[case::groups("/api/groups")]
    #[case::zones("/api/zones")]
    #[case::presets("/api/presets")]
    #[case::attention("/api/attention")]
    #[tokio::test]
    async fn protected_routes_need_a_token(#[case] uri: &str) {
        assert_eq!(get(uri, None).await, StatusCode::UNAUTHORIZED);
    }

    #[rstest]
    #[case::devices("/api/devices", Permission::ReadDevices)]
    #[case::claims("/api/claims", Permission::ReadDevices)]
    #[case::flows("/api/flows", Permission::ReadFlows)]
    #[case::groups("/api/groups", Permission::ReadLayout)]
    #[case::zones("/api/zones", Permission::ReadLayout)]
    #[case::presets("/api/presets", Permission::ReadPresets)]
    #[case::attention("/api/attention", Permission::ReadAttention)]
    #[case::event_log("/api/eventlog", Permission::ReadEventLog)]
    #[case::event_log_stream("/api/eventlog/events", Permission::ReadEventLog)]
    #[tokio::test]
    async fn protected_routes_need_their_read_permission(#[case] uri: &str, #[case] permission: Permission) {
        assert_eq!(get(uri, Some(&[permission])).await, StatusCode::OK);
        assert_eq!(get(uri, Some(&[])).await, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn releasing_a_claim_needs_the_write_devices_permission() {
        let uri = "/api/devices/lamp/claim";

        // Not found instead of forbidden, as the request passed the permission check without a device
        assert_eq!(send(Method::DELETE, uri, Some(&[Permission::WriteDevices])).await, StatusCode::NOT_FOUND);
        assert_eq!(send(Method::DELETE, uri, Some(&[Permission::ReadDevices])).await, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn controlling_a_device_needs_the_write_devices_permission() {
        let uri = "/api/devices/lamp";

        // Unsupported media type instead of forbidden, as the request passed the permission check without a body
        assert_eq!(
            send(Method::PATCH, uri, Some(&[Permission::WriteDevices])).await,
            StatusCode::UNSUPPORTED_MEDIA_TYPE
        );
        assert_eq!(send(Method::PATCH, uri, Some(&[Permission::ReadDevices])).await, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn an_unknown_route_is_not_found() {
        assert_eq!(get("/api/nothing", None).await, StatusCode::NOT_FOUND);
    }
}
