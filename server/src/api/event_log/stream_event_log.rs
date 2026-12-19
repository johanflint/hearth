use crate::api::ApiState;
use crate::api::error::ErrorResponse;
use crate::api::event_log::event_kind_filter::EventKindFilter;
use crate::api::event_log::event_response::EventResponse;
use crate::api::event_log::non_empty::non_empty;
use crate::repositories::{EventFilter, EventKind};
use crate::services::EventLogService;
use axum::Json;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event, KeepAlive};
use axum::response::{IntoResponse, Response, Sse};
use futures::Stream;
use serde::Deserialize;
use std::convert::Infallible;
use std::sync::Arc;
use tokio::sync::{mpsc, watch};
use tokio::task;
use tokio_stream::wrappers::ReceiverStream;
use tracing::error;

const BATCH_SIZE: u32 = 100;
const CLIENT_BUFFER_SIZE: usize = 16;

pub(super) async fn stream_event_log(
    query: Result<Query<StreamEventLogQuery>, QueryRejection>,
    headers: HeaderMap,
    State(state): State<ApiState>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, Response> {
    let Query(StreamEventLogQuery { device_id, flow_id, kind }) = query.map_err(invalid_query)?;
    let filter = EventFilter { device_id, flow_id, kind: kind.map(EventKind::from) };
    let mut latest_event_id_rx = state.event_log_service.subscribe();
    // A reconnecting client continues after the last event it received, a new one starts now
    let after = last_event_id(&headers).unwrap_or_else(|| *latest_event_id_rx.borrow_and_update());

    let (tx, rx) = mpsc::channel(CLIENT_BUFFER_SIZE);
    task::spawn(forward_events(Arc::clone(&state.event_log_service), filter, latest_event_id_rx, after, tx));
    Ok(Sse::new(ReceiverStream::new(rx)).keep_alive(KeepAlive::default()))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamEventLogQuery {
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

fn last_event_id(headers: &HeaderMap) -> Option<i64> {
    headers.get("Last-Event-ID")?.to_str().ok()?.parse().ok()
}

async fn forward_events(
    service: Arc<EventLogService>,
    filter: EventFilter,
    mut latest_event_id_rx: watch::Receiver<i64>,
    mut after: i64,
    tx: mpsc::Sender<Result<Event, Infallible>>,
) {
    loop {
        let events = match service.list_after(after, BATCH_SIZE, &filter).await {
            Ok(events) => events,
            Err(e) => return error!("⚠️ Failed to stream the event log from the repository: {e}"),
        };
        let caught_up = events.len() < BATCH_SIZE as usize;
        for event in events {
            after = event.id;
            let sse_event = Event::default()
                .id(after.to_string())
                .json_data(EventResponse::from(event))
                .expect("an event serializes");
            if tx.send(Ok(sse_event)).await.is_err() {
                return; // The client disconnected
            }
        }
        if caught_up {
            tokio::select! {
                changed = latest_event_id_rx.changed() => if changed.is_err() { return }, // The writer stopped
                _ = tx.closed() => return,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::event_log::router;
    use crate::api::test_support::{body_json, create_state_with_event_log, create_state_with_event_log_writer};
    use crate::domain::property::PropertyValue;
    use crate::domain::{DispatchId, FailureReason, InitiatedBy};
    use crate::event_log::{self, EventLogMessage, EventLogSender};
    use crate::flow_engine::FlowTrigger;
    use axum::body::Body;
    use axum::http::{HeaderValue, Request};
    use chrono::DateTime;
    use http_body_util::BodyExt;
    use rstest::rstest;
    use serde_json::{Value, json};
    use std::time::Duration;
    use tokio::time::timeout;
    use tower::ServiceExt;

    async fn call_stream_event_log(state: ApiState, query: &str, last_event_id: Option<&str>) -> Response {
        let mut request = Request::builder().method("GET").uri(format!("/api/eventlog/events{query}"));
        if let Some(last_event_id) = last_event_id {
            request = request.header("Last-Event-ID", last_event_id);
        }

        router().with_state(state).oneshot(request.body(Body::empty()).unwrap()).await.unwrap()
    }

    fn property_changed(device_id: &str) -> EventLogMessage {
        EventLogMessage::PropertyChanged {
            at: DateTime::parse_from_rfc3339("2026-12-07T21:00:00Z").unwrap().to_utc(),
            device_id: device_id.to_string(),
            property_id: "on".to_string(),
            old_value: Some(PropertyValue::Boolean(false)),
            new_value: Some(PropertyValue::Boolean(true)),
            initiated_by: InitiatedBy::Device,
        }
    }

    fn command_failed(device_id: &str) -> EventLogMessage {
        EventLogMessage::CommandFailed {
            at: DateTime::parse_from_rfc3339("2026-12-07T21:00:00Z").unwrap().to_utc(),
            dispatch_id: DispatchId::new(),
            integration: "hue",
            device_id: device_id.to_string(),
            reason: FailureReason::Timeout,
            detail: "no answer".to_string(),
        }
    }

    fn flow_failed(flow_id: &str) -> EventLogMessage {
        EventLogMessage::FlowFailed {
            at: DateTime::parse_from_rfc3339("2026-12-07T21:00:00Z").unwrap().to_utc(),
            flow_id: flow_id.to_string(),
            trigger: FlowTrigger::Schedule,
            detail: "broken".to_string(),
        }
    }

    // Writes the given number of events and waits until the event log wrote them
    async fn write_events(state: &ApiState, event_log: &EventLogSender, count: i64) {
        let mut latest_event_id_rx = state.event_log_service.subscribe();
        let target = *latest_event_id_rx.borrow() + count;
        for _ in 0..count {
            event_log::send(event_log, property_changed("lamp"));
        }
        latest_event_id_rx.wait_for(|id| *id == target).await.expect("event log is running");
    }

    // Reads the next events from the stream as their id and data
    async fn next_events(response: &mut Response, count: usize) -> Vec<(i64, Value)> {
        let mut events = Vec::new();
        while events.len() < count {
            let frame = timeout(Duration::from_secs(1), response.body_mut().frame())
                .await
                .expect("an event within a second")
                .expect("the stream is open")
                .expect("a frame");
            let text = String::from_utf8(frame.into_data().unwrap().to_vec()).unwrap();
            let field =
                |name: &str| text.lines().find_map(|line| line.strip_prefix(name)).expect("the field").to_string();
            events.push((field("id: ").parse().unwrap(), serde_json::from_str(&field("data: ")).unwrap()));
        }
        events
    }

    async fn next_event_ids(response: &mut Response, count: usize) -> Vec<i64> {
        next_events(response, count).await.into_iter().map(|(id, _)| id).collect()
    }

    #[tokio::test]
    async fn stream_event_log_streams_an_event_with_its_id() {
        let (state, event_log) = create_state_with_event_log_writer().await;
        let mut response = call_stream_event_log(state, "", None).await;

        event_log::send(&event_log, property_changed("lamp"));

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["content-type"], "text/event-stream");
        let expected = json!({
            "id": 1, "at": "2026-12-07T21:00:00Z", "type": "propertyChanged", "deviceId": "lamp", "propertyId": "on",
            "oldValue": { "kind": "boolean", "value": false }, "newValue": { "kind": "boolean", "value": true },
            "initiatedBy": { "type": "device" }
        });
        assert_eq!(next_events(&mut response, 1).await, vec![(1, expected)]);
    }

    #[tokio::test]
    async fn stream_event_log_streams_the_events_written_after_connecting() {
        let (state, event_log) = create_state_with_event_log_writer().await;
        write_events(&state, &event_log, 2).await;
        let mut response = call_stream_event_log(state.clone(), "", None).await;

        write_events(&state, &event_log, 2).await;

        assert_eq!(next_event_ids(&mut response, 2).await, vec![3, 4]);
    }

    #[tokio::test]
    async fn stream_event_log_continues_after_the_last_event_id() {
        let (state, event_log) = create_state_with_event_log_writer().await;
        write_events(&state, &event_log, 3).await;

        let mut response = call_stream_event_log(state, "", Some("1")).await;

        assert_eq!(next_event_ids(&mut response, 2).await, vec![2, 3]);
    }

    #[tokio::test]
    async fn stream_event_log_catches_up_on_more_events_than_one_batch() {
        let (state, event_log) = create_state_with_event_log_writer().await;
        write_events(&state, &event_log, BATCH_SIZE as i64 + 1).await;

        let mut response = call_stream_event_log(state, "", Some("0")).await;

        let expected: Vec<i64> = (1..=BATCH_SIZE as i64 + 1).collect();
        assert_eq!(next_event_ids(&mut response, expected.len()).await, expected);
    }

    #[rstest]
    #[case::device("?deviceId=lamp", vec![2, 3])]
    #[case::flow("?flowId=night", vec![4])]
    #[case::type_("?type=commandFailed", vec![3])]
    #[tokio::test]
    async fn stream_event_log_streams_the_events_matching_the_filter(#[case] query: &str, #[case] expected: Vec<i64>) {
        let (state, event_log) = create_state_with_event_log_writer().await;
        let mut response = call_stream_event_log(state, query, None).await;

        event_log::send(&event_log, property_changed("sensor"));
        event_log::send(&event_log, property_changed("lamp"));
        event_log::send(&event_log, command_failed("lamp"));
        event_log::send(&event_log, flow_failed("night"));

        assert_eq!(next_event_ids(&mut response, expected.len()).await, expected);
    }

    #[tokio::test]
    async fn stream_event_log_stops_reading_when_the_client_disconnects() {
        let (state, _event_log) = create_state_with_event_log_writer().await;
        let service = Arc::clone(&state.event_log_service);
        let response = call_stream_event_log(state, "", None).await;

        drop(response);

        // The task reading the event log holds the only other reference to the service
        let stopped = async {
            while Arc::strong_count(&service) > 1 {
                task::yield_now().await;
            }
        };
        timeout(Duration::from_secs(1), stopped).await.expect("the task stopped");
    }

    #[tokio::test]
    async fn stream_event_log_ends_when_the_event_log_stops() {
        let (state, _) = create_state_with_event_log();

        let response = call_stream_event_log(state, "", None).await;

        let body = timeout(Duration::from_secs(1), response.into_body().collect()).await.expect("the stream ended");
        assert!(body.unwrap().to_bytes().is_empty());
    }

    #[rstest]
    #[case::unknown_type("?type=unknown")]
    #[case::stored_type("?type=property_changed")]
    #[case::empty_device("?deviceId=")]
    #[case::empty_flow("?flowId=")]
    #[tokio::test]
    async fn stream_event_log_rejects_an_invalid_query(#[case] query: &str) {
        let (state, _) = create_state_with_event_log();

        let response = call_stream_event_log(state, query, None).await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_json(response).await["code"], "invalidQuery");
    }

    #[rstest]
    #[case::id(Some("42"), Some(42))]
    #[case::missing(None, None)]
    #[case::not_a_number(Some("abc"), None)]
    #[case::empty(Some(""), None)]
    fn last_event_id_parses_the_header(#[case] header: Option<&str>, #[case] expected: Option<i64>) {
        let mut headers = HeaderMap::new();
        if let Some(header) = header {
            headers.insert("last-event-id", HeaderValue::from_str(header).unwrap());
        }

        assert_eq!(last_event_id(&headers), expected);
    }
}
