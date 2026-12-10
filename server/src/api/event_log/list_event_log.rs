use crate::api::ApiState;
use crate::api::error::ErrorResponse;
use crate::repositories::StoredEvent;
use crate::services::ListEventsError;
use axum::Json;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tracing::error;

const DEFAULT_LIMIT: u32 = 100;
const MAX_LIMIT: u32 = 500;

pub(super) async fn list_event_log(
    query: Result<Query<ListEventLogQuery>, QueryRejection>,
    State(state): State<ApiState>,
) -> Result<Response, Response> {
    let Query(ListEventLogQuery { before, limit }) = query.map_err(invalid_query)?;
    let limit = limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(invalid_limit(limit));
    }

    // Fetch one extra event to know whether an older page exists without a second request
    let mut stored_events = state.event_log_service.list(before, limit + 1).await.map_err(list_error_response)?;
    let has_older_events = stored_events.len() > limit as usize;
    stored_events.truncate(limit as usize);
    let next_before = if has_older_events { stored_events.last().map(|event| event.id) } else { None };
    let events = stored_events.into_iter().map(EventResponse::from).collect();

    Ok((StatusCode::OK, Json(ListEventLogResponse { events, next_before })).into_response())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListEventLogQuery {
    before: Option<i64>,
    limit: Option<u32>,
}

fn invalid_query(err: QueryRejection) -> Response {
    (StatusCode::BAD_REQUEST, Json(ErrorResponse::new("invalidQuery", err.body_text()))).into_response()
}

fn invalid_limit(limit: u32) -> Response {
    let message = format!("limit must be between 1 and {MAX_LIMIT}, got {limit}");
    (StatusCode::BAD_REQUEST, Json(ErrorResponse::new("invalidQuery", message))).into_response()
}

fn list_error_response(err: ListEventsError) -> Response {
    match err {
        ListEventsError::Internal(err) => {
            error!("❌ Failed to list the event log from the repository: {err}");
            (StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse::new_code_only("storageError"))).into_response()
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ListEventLogResponse {
    events: Vec<EventResponse>,
    next_before: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct EventResponse {
    id: i64,
    at: DateTime<Utc>,
    kind: String,
    device_id: Option<String>,
    property_id: Option<String>,
    old_value: Option<String>,
    new_value: Option<String>,
    initiated_by: String,
    dispatch_id: Option<String>,
    integration: Option<String>,
    reason: Option<String>,
    flow_id: Option<String>,
    triggered_by: Option<String>,
    node_id: Option<String>,
    detail: Option<String>,
}

impl From<StoredEvent> for EventResponse {
    fn from(event: StoredEvent) -> Self {
        EventResponse {
            id: event.id,
            at: event.at,
            kind: event.kind,
            device_id: event.device_id,
            property_id: event.property_id,
            old_value: event.old_value,
            new_value: event.new_value,
            initiated_by: event.initiated_by,
            dispatch_id: event.dispatch_id,
            integration: event.integration,
            reason: event.reason,
            flow_id: event.flow_id,
            triggered_by: event.triggered_by,
            node_id: event.node_id,
            detail: event.detail,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::event_log::router;
    use crate::api::test_support::{body_json, create_state_with_event_log};
    use crate::database::{Database, DatabaseError};
    use axum::body::Body;
    use axum::http::Request;
    use rstest::rstest;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    async fn call_list_event_log(state: ApiState, query: &str) -> Response {
        let request =
            Request::builder().method("GET").uri(format!("/api/eventlog{query}")).body(Body::empty()).unwrap();

        router().with_state(state).oneshot(request).await.unwrap()
    }

    // Bypasses the event log to write rows directly
    async fn execute(database: &Database, sql: &'static str) {
        database.call(move |conn| conn.execute_batch(sql).map_err(DatabaseError::from)).await.expect("execute");
    }

    // Writes the events with ids 1 to 5
    async fn insert_five_events(database: &Database) {
        execute(
            database,
            "INSERT INTO events (id, at, kind, initiated_by) VALUES
                (1, '2026-12-07T21:00:01+00:00', 'property_changed', 'device'),
                (2, '2026-12-07T21:00:02+00:00', 'property_changed', 'device'),
                (3, '2026-12-07T21:00:03+00:00', 'property_changed', 'device'),
                (4, '2026-12-07T21:00:04+00:00', 'property_changed', 'device'),
                (5, '2026-12-07T21:00:05+00:00', 'property_changed', 'device');",
        )
        .await;
    }

    fn ids(body: &Value) -> Vec<i64> {
        body["events"].as_array().expect("events array").iter().map(|event| event["id"].as_i64().unwrap()).collect()
    }

    #[tokio::test]
    async fn list_event_log_returns_an_empty_list_for_an_empty_event_log() {
        let (state, _) = create_state_with_event_log();

        let response = call_list_event_log(state, "").await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(body_json(response).await, json!({ "events": [], "nextBefore": null }));
    }

    #[tokio::test]
    async fn list_event_log_returns_an_event_with_camel_case_fields() {
        let (state, event_log_database) = create_state_with_event_log();
        execute(
            &event_log_database,
            "INSERT INTO events (id, at, kind, device_id, property_id, old_value, new_value, initiated_by, dispatch_id,
                                 integration, reason, flow_id, triggered_by, node_id, detail)
             VALUES (1, '2026-12-07T21:00:00+00:00', 'kind', 'device', 'property', 'old', 'new', 'hearth', 'dispatch',
                     'integration', 'reason', 'flow', 'trigger', 'node', 'detail');",
        )
        .await;

        let response = call_list_event_log(state, "").await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            body_json(response).await,
            json!({
                "events": [{
                    "id": 1,
                    "at": "2026-12-07T21:00:00Z",
                    "kind": "kind",
                    "deviceId": "device",
                    "propertyId": "property",
                    "oldValue": "old",
                    "newValue": "new",
                    "initiatedBy": "hearth",
                    "dispatchId": "dispatch",
                    "integration": "integration",
                    "reason": "reason",
                    "flowId": "flow",
                    "triggeredBy": "trigger",
                    "nodeId": "node",
                    "detail": "detail"
                }],
                "nextBefore": null
            })
        );
    }

    #[tokio::test]
    async fn list_event_log_returns_the_latest_events_newest_first() {
        let (state, event_log_database) = create_state_with_event_log();
        insert_five_events(&event_log_database).await;

        let response = call_list_event_log(state, "").await;

        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(ids(&body), vec![5, 4, 3, 2, 1]);
        assert_eq!(body["nextBefore"], Value::Null);
    }

    #[tokio::test]
    async fn list_event_log_returns_a_full_page_with_the_cursor_to_the_next_one() {
        let (state, event_log_database) = create_state_with_event_log();
        insert_five_events(&event_log_database).await;

        let response = call_list_event_log(state, "?limit=2").await;

        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(ids(&body), vec![5, 4]);
        assert_eq!(body["nextBefore"], 4);
    }

    #[tokio::test]
    async fn list_event_log_returns_the_events_before_the_cursor() {
        let (state, event_log_database) = create_state_with_event_log();
        insert_five_events(&event_log_database).await;

        let response = call_list_event_log(state, "?before=4&limit=2").await;

        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(ids(&body), vec![3, 2]);
        assert_eq!(body["nextBefore"], 2);
    }

    #[tokio::test]
    async fn list_event_log_returns_the_last_page_without_a_cursor() {
        let (state, event_log_database) = create_state_with_event_log();
        insert_five_events(&event_log_database).await;

        let response = call_list_event_log(state, "?before=2&limit=2").await;

        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(ids(&body), vec![1]);
        assert_eq!(body["nextBefore"], Value::Null);
    }

    #[tokio::test]
    async fn list_event_log_returns_an_exactly_full_last_page_without_a_cursor() {
        let (state, event_log_database) = create_state_with_event_log();
        insert_five_events(&event_log_database).await;

        let response = call_list_event_log(state, "?before=3&limit=2").await;

        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(ids(&body), vec![2, 1]);
        assert_eq!(body["nextBefore"], Value::Null);
    }

    #[tokio::test]
    async fn list_event_log_accepts_the_maximum_limit() {
        let (state, _) = create_state_with_event_log();

        let response = call_list_event_log(state, "?limit=500").await;

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[rstest]
    #[case::zero_limit("?limit=0")]
    #[case::limit_above_the_maximum("?limit=501")]
    #[case::negative_limit("?limit=-1")]
    #[case::non_numeric_before("?before=abc")]
    #[tokio::test]
    async fn list_event_log_rejects_an_invalid_query(#[case] query: &str) {
        let (state, _) = create_state_with_event_log();

        let response = call_list_event_log(state, query).await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_json(response).await["code"], "invalidQuery");
    }

    #[tokio::test]
    async fn list_event_log_returns_a_storage_error_for_an_unreadable_event() {
        let (state, event_log_database) = create_state_with_event_log();
        execute(
            &event_log_database,
            "INSERT INTO events (id, at, kind, initiated_by) VALUES (1, 'yesterday', 'property_changed', 'device');",
        )
        .await;

        let response = call_list_event_log(state, "").await;

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body_json(response).await, json!({ "code": "storageError" }));
    }
}
