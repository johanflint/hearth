use crate::api::ApiState;
use crate::api::error::ErrorResponse;
use crate::api::event_log::event_kind_filter::EventKindFilter;
use crate::api::event_log::event_response::EventResponse;
use crate::api::event_log::non_empty::non_empty;
use crate::repositories::{EventFilter, EventKind};
use crate::services::ListEventsError;
use axum::Json;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use tracing::error;

const DEFAULT_LIMIT: u32 = 100;
const MAX_LIMIT: u32 = 500;

pub(super) async fn list_event_log(
    query: Result<Query<ListEventLogQuery>, QueryRejection>,
    State(state): State<ApiState>,
) -> Result<Response, Response> {
    let Query(ListEventLogQuery { before, limit, device_id, flow_id, kind }) = query.map_err(invalid_query)?;
    let limit = limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(invalid_limit(limit));
    }

    let filter = EventFilter { device_id, flow_id, kind: kind.map(EventKind::from) };
    // Fetch one extra event to know whether an older page exists without a second request
    let mut stored_events =
        state.event_log_service.list(before, limit + 1, &filter).await.map_err(list_error_response)?;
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
    /// Also matches the flow failures that a change of the device triggered
    #[serde(default, deserialize_with = "non_empty")]
    device_id: Option<String>,
    /// Only matches the failures of the flow, not the changes it dispatched
    #[serde(default, deserialize_with = "non_empty")]
    flow_id: Option<String>,
    #[serde(rename = "type")]
    kind: Option<EventKindFilter>,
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
    async fn execute(database: &Database, sql: &str) {
        let sql = sql.to_string();
        database.call(move |conn| conn.execute_batch(&sql).map_err(DatabaseError::from)).await.expect("execute");
    }

    // Writes the events with ids 1 to 5
    async fn insert_five_events(database: &Database) {
        execute(
            database,
            "INSERT INTO events (id, at, kind, device_id, property_id, initiated_by) VALUES
                (1, '2026-12-07T21:00:01+00:00', 'property_changed', 'lamp', 'on', 'device'),
                (2, '2026-12-07T21:00:02+00:00', 'property_changed', 'lamp', 'on', 'device'),
                (3, '2026-12-07T21:00:03+00:00', 'property_changed', 'lamp', 'on', 'device'),
                (4, '2026-12-07T21:00:04+00:00', 'property_changed', 'lamp', 'on', 'device'),
                (5, '2026-12-07T21:00:05+00:00', 'property_changed', 'lamp', 'on', 'device');",
        )
        .await;
    }

    // Writes an event of every kind, with flow failure 4 triggered by a change of the lamp
    async fn insert_events_of_every_kind(database: &Database) {
        execute(
            database,
            "INSERT INTO events (id, at, kind, device_id, property_id, initiated_by)
             VALUES (1, '2026-12-07T21:00:01+00:00', 'property_changed', 'lamp', 'on', 'device');
             INSERT INTO events (id, at, kind, device_id, initiated_by, dispatch_id, integration, reason, detail)
             VALUES (2, '2026-12-07T21:00:02+00:00', 'command_failed', 'lamp', 'hearth',
                     '01939e6a-0000-7000-8000-000000000000', 'hue', 'timeout', 'no answer');
             INSERT INTO events (id, at, kind, device_id, property_id, initiated_by)
             VALUES (3, '2026-12-07T21:00:03+00:00', 'property_changed', 'sensor', 'motion', 'device');
             INSERT INTO events (id, at, kind, device_id, property_id, initiated_by, flow_id, triggered_by, detail)
             VALUES (4, '2026-12-07T21:00:04+00:00', 'flow_failed', 'lamp', 'on', 'hearth', 'night', 'store_change',
                     'broken');
             INSERT INTO events (id, at, kind, initiated_by, flow_id, triggered_by, detail)
             VALUES (5, '2026-12-07T21:00:05+00:00', 'flow_failed', 'hearth', 'morning', 'schedule', 'broken');",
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

    #[rstest]
    #[case::property_changed_by_hearth(
        r#"INSERT INTO events (id, at, kind, device_id, property_id, old_value, new_value, initiated_by, dispatch_id)
           VALUES (1, '2026-12-07T21:00:00+00:00', 'property_changed', 'lamp', 'on',
                   '{"kind":"boolean","value":false}', '{"kind":"boolean","value":true}', 'hearth',
                   '01939e6a-0000-7000-8000-000000000000');"#,
        json!({
            "id": 1, "at": "2026-12-07T21:00:00Z", "type": "propertyChanged", "deviceId": "lamp", "propertyId": "on",
            "oldValue": { "kind": "boolean", "value": false }, "newValue": { "kind": "boolean", "value": true },
            "initiatedBy": { "type": "hearth", "dispatchId": "01939e6a-0000-7000-8000-000000000000", "userId": null }
        })
    )]
    #[case::property_changed_by_a_user(
        r#"INSERT INTO dispatches (id, at, origins, user_id)
           VALUES ('01939e6a-0000-7000-8000-000000000000', '2026-12-07T21:00:00+00:00', '{}', 'johan-id');
           INSERT INTO events (id, at, kind, device_id, property_id, new_value, initiated_by, dispatch_id)
           VALUES (1, '2026-12-07T21:00:00+00:00', 'property_changed', 'lamp', 'on',
                   '{"kind":"boolean","value":true}', 'hearth', '01939e6a-0000-7000-8000-000000000000');"#,
        json!({
            "id": 1, "at": "2026-12-07T21:00:00Z", "type": "propertyChanged", "deviceId": "lamp", "propertyId": "on",
            "oldValue": null, "newValue": { "kind": "boolean", "value": true },
            "initiatedBy": { "type": "hearth", "dispatchId": "01939e6a-0000-7000-8000-000000000000", "userId": "johan-id" }
        })
    )]
    #[case::property_changed_externally(
        r#"INSERT INTO events (id, at, kind, device_id, property_id, new_value, initiated_by)
           VALUES (1, '2026-12-07T21:00:00+00:00', 'property_changed', 'lamp', 'on',
                   '{"kind":"boolean","value":true}', 'external');"#,
        json!({
            "id": 1, "at": "2026-12-07T21:00:00Z", "type": "propertyChanged", "deviceId": "lamp", "propertyId": "on",
            "oldValue": null, "newValue": { "kind": "boolean", "value": true },
            "initiatedBy": { "type": "external" }
        })
    )]
    #[case::property_changed_by_the_device(
        r#"INSERT INTO events (id, at, kind, device_id, property_id, old_value, new_value, initiated_by)
           VALUES (1, '2026-12-07T21:00:00+00:00', 'property_changed', 'lamp', 'on',
                   '{"kind":"boolean","value":false}', '{"kind":"boolean","value":true}', 'device');"#,
        json!({
            "id": 1, "at": "2026-12-07T21:00:00Z", "type": "propertyChanged", "deviceId": "lamp", "propertyId": "on",
            "oldValue": { "kind": "boolean", "value": false }, "newValue": { "kind": "boolean", "value": true },
            "initiatedBy": { "type": "device" }
        })
    )]
    #[case::command_failed(
        "INSERT INTO events (id, at, kind, device_id, initiated_by, dispatch_id, integration, reason, detail)
         VALUES (1, '2026-12-07T21:00:00+00:00', 'command_failed', 'lamp', 'hearth',
                 '01939e6a-0000-7000-8000-000000000000', 'hue', 'timeout', 'no answer');",
        json!({
            "id": 1, "at": "2026-12-07T21:00:00Z", "type": "commandFailed",
            "deviceId": "lamp", "dispatchId": "01939e6a-0000-7000-8000-000000000000", "userId": null,
            "integration": "hue", "reason": "timeout", "detail": "no answer"
        })
    )]
    #[case::command_failed_for_a_user(
        "INSERT INTO dispatches (id, at, origins, user_id)
         VALUES ('01939e6a-0000-7000-8000-000000000000', '2026-12-07T21:00:00+00:00', '{}', 'johan-id');
         INSERT INTO events (id, at, kind, device_id, initiated_by, dispatch_id, integration, reason, detail)
         VALUES (1, '2026-12-07T21:00:00+00:00', 'command_failed', 'lamp', 'hearth',
                 '01939e6a-0000-7000-8000-000000000000', 'hue', 'timeout', 'no answer');",
        json!({
            "id": 1, "at": "2026-12-07T21:00:00Z", "type": "commandFailed",
            "deviceId": "lamp", "dispatchId": "01939e6a-0000-7000-8000-000000000000", "userId": "johan-id",
            "integration": "hue", "reason": "timeout", "detail": "no answer"
        })
    )]
    #[case::flow_failed_on_its_schedule(
        "INSERT INTO events (id, at, kind, initiated_by, flow_id, triggered_by, detail)
         VALUES (1, '2026-12-07T21:00:00+00:00', 'flow_failed', 'hearth', 'night', 'schedule', 'broken');",
        json!({
            "id": 1, "at": "2026-12-07T21:00:00Z", "type": "flowFailed",
            "flowId": "night", "trigger": { "type": "schedule" }, "detail": "broken"
        })
    )]
    #[case::flow_failed_on_a_property_change(
        "INSERT INTO events (id, at, kind, device_id, property_id, initiated_by, flow_id, triggered_by, detail)
         VALUES (1, '2026-12-07T21:00:00+00:00', 'flow_failed', 'lamp', 'on', 'hearth', 'night', 'store_change',
                 'broken');",
        json!({
            "id": 1, "at": "2026-12-07T21:00:00Z", "type": "flowFailed", "flowId": "night",
            "trigger": { "type": "storeChange", "changed": { "deviceId": "lamp", "propertyId": "on" } },
            "detail": "broken"
        })
    )]
    #[case::flow_failed_on_a_store_change_without_a_property(
        "INSERT INTO events (id, at, kind, initiated_by, flow_id, triggered_by, detail)
         VALUES (1, '2026-12-07T21:00:00+00:00', 'flow_failed', 'hearth', 'night', 'store_change', 'broken');",
        json!({
            "id": 1, "at": "2026-12-07T21:00:00Z", "type": "flowFailed",
            "flowId": "night", "trigger": { "type": "storeChange", "changed": null }, "detail": "broken"
        })
    )]
    #[case::flow_failed_after_waking(
        "INSERT INTO events (id, at, kind, initiated_by, flow_id, triggered_by, node_id, detail)
         VALUES (1, '2026-12-07T21:00:00+00:00', 'flow_failed', 'hearth', 'night', 'wake', 'n3', 'broken');",
        json!({
            "id": 1, "at": "2026-12-07T21:00:00Z", "type": "flowFailed",
            "flowId": "night", "trigger": { "type": "wake", "nodeId": "n3" }, "detail": "broken"
        })
    )]
    #[tokio::test]
    async fn list_event_log_returns_the_fields_of_the_event_type(#[case] sql: &'static str, #[case] expected: Value) {
        let (state, event_log_database) = create_state_with_event_log();
        execute(&event_log_database, sql).await;

        let response = call_list_event_log(state, "").await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(body_json(response).await, json!({ "events": [expected], "nextBefore": null }));
    }

    #[rstest]
    #[case::boolean(r#"{"kind":"boolean","value":true}"#, json!({ "kind": "boolean", "value": true }))]
    #[case::color(r#"{"kind":"color","x":0.3,"y":0.4}"#, json!({ "kind": "color", "xy": { "x": 0.3, "y": 0.4 } }))]
    #[case::datetime(
        r#"{"kind":"dateTime","value":"2026-12-07T21:00:00Z"}"#,
        json!({ "kind": "dateTime", "value": "2026-12-07T21:00:00Z" })
    )]
    #[case::enumeration(r#"{"kind":"enum","value":"pressed"}"#, json!({ "kind": "enum", "value": "pressed" }))]
    #[case::whole_number(r#"{"kind":"number","value":17}"#, json!({ "kind": "number", "value": 17 }))]
    #[case::negative_number(r#"{"kind":"number","value":-17}"#, json!({ "kind": "number", "value": -17 }))]
    #[case::fractional_number(r#"{"kind":"number","value":17.5}"#, json!({ "kind": "number", "value": 17.5 }))]
    #[tokio::test]
    async fn list_event_log_returns_the_value_of_a_property_change(#[case] stored: &str, #[case] expected: Value) {
        let (state, event_log_database) = create_state_with_event_log();
        let sql = format!(
            "INSERT INTO events (at, kind, device_id, property_id, new_value, initiated_by)
             VALUES ('2026-12-07T21:00:00+00:00', 'property_changed', 'lamp', 'on', '{stored}', 'device');"
        );
        execute(&event_log_database, &sql).await;

        let response = call_list_event_log(state, "").await;

        assert_eq!(body_json(response).await["events"][0]["newValue"], expected);
    }

    #[rstest]
    #[case::timeout("timeout", "timeout")]
    #[case::unreachable("unreachable", "unreachable")]
    #[case::rate_limited("rate_limited", "rateLimited")]
    #[case::rejected("rejected", "rejected")]
    #[tokio::test]
    async fn list_event_log_returns_the_reason_of_a_failed_command(#[case] stored: &str, #[case] expected: &str) {
        let (state, event_log_database) = create_state_with_event_log();
        let sql = format!(
            "INSERT INTO events (at, kind, device_id, initiated_by, dispatch_id, integration, reason, detail)
             VALUES ('2026-12-07T21:00:00+00:00', 'command_failed', 'lamp', 'hearth',
                     '01939e6a-0000-7000-8000-000000000000', 'hue', '{stored}', 'detail');"
        );
        execute(&event_log_database, &sql).await;

        let response = call_list_event_log(state, "").await;

        assert_eq!(body_json(response).await["events"][0]["reason"], expected);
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

    #[rstest]
    #[case::device("?deviceId=lamp", vec![4, 2, 1])]
    #[case::flow("?flowId=night", vec![4])]
    #[case::property_changed("?type=propertyChanged", vec![3, 1])]
    #[case::command_failed("?type=commandFailed", vec![2])]
    #[case::flow_failed("?type=flowFailed", vec![5, 4])]
    #[case::device_and_type("?deviceId=lamp&type=propertyChanged", vec![1])]
    #[tokio::test]
    async fn list_event_log_returns_the_events_matching_the_filter(#[case] query: &str, #[case] expected: Vec<i64>) {
        let (state, event_log_database) = create_state_with_event_log();
        insert_events_of_every_kind(&event_log_database).await;

        let response = call_list_event_log(state, query).await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(ids(&body_json(response).await), expected);
    }

    #[tokio::test]
    async fn list_event_log_returns_a_cursor_to_the_next_page_matching_the_filter() {
        let (state, event_log_database) = create_state_with_event_log();
        insert_events_of_every_kind(&event_log_database).await;

        let response = call_list_event_log(state, "?deviceId=lamp&limit=2").await;

        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(ids(&body), vec![4, 2]);
        assert_eq!(body["nextBefore"], 2);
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
    #[case::unknown_type("?type=unknown")]
    #[case::stored_type("?type=property_changed")]
    #[case::empty_device("?deviceId=")]
    #[case::empty_flow("?flowId=")]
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
