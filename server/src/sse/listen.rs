use crate::metrics::{Metric, ResultOutcomeLabel};
use crate::sse::server_sent_event::ServerSentEvent;
use futures::StreamExt;
use metrics::counter;
use reqwest::{Client, Response};
use serde::de::DeserializeOwned;
use std::convert::Infallible;
use std::error::Error;
use std::fmt::Debug;
use std::time::Duration;
use tokio::sync::mpsc::Sender;
use tokio::sync::mpsc::error::SendTimeoutError;
use tokio::time::{sleep, timeout};
use tokio_retry::Retry;
use tokio_retry::strategy::FibonacciBackoff;
use tracing::{debug, error, info, instrument, warn};

#[derive(Debug, Clone)]
pub struct Config {
    pub url: String,
    pub retry_ms: u64,
    pub retry_max_delay: Duration,
    pub stale_connection_timeout_ms: Duration,
    pub send_timeout_ms: Duration,
}

/// Listens to the SSE stream and reconnects with backoff when it drops.
/// `on_connection_change` is called with `true` once connected and with `false` when the connection is lost or fails.
#[instrument(skip_all)]
pub async fn listen<T>(
    tx: Sender<ServerSentEvent<T>>,
    client: &Client,
    config: &Config,
    on_connection_change: impl Fn(bool) + Send + Sync,
) -> Result<(), Box<dyn Error>>
where
    T: DeserializeOwned + Debug + 'static,
{
    info!("Connecting to SSE stream {}...", config.url);
    let mut last_event_id = None;
    let on_connection_change = &on_connection_change;
    loop {
        // A new strategy per connection, so only consecutive failures back off. Skips the first delay as the sequence
        // starts with it twice
        let strategy = FibonacciBackoff::from_millis(config.retry_ms).max_delay(config.retry_max_delay).skip(1);
        let id = last_event_id.as_deref();
        let response = Retry::start(strategy, || async move {
            connect_sse_stream(client, config, id).await.inspect_err(|e| {
                on_connection_change(false);
                warn!("⚠️ Unable to connect to the SSE stream: {e}. Retrying...");
            })
        })
        .await?;

        on_connection_change(true);
        info!(status = %response.status(), "Connecting to SSE stream {}... OK", config.url);
        let Err(e) = read_events(response, &tx, config, &mut last_event_id).await;
        on_connection_change(false);
        warn!("⚠️ SSE stream dropped: {e}. Reconnecting...");
        sleep(Duration::from_millis(config.retry_ms)).await; // Avoids a tight loop when the stream drops right away
    }
}

async fn connect_sse_stream(
    client: &Client,
    config: &Config,
    last_event_id: Option<&str>,
) -> reqwest::Result<Response> {
    let url = format!("{}/eventstream/clip/v2", config.url);
    let mut request = client
        .get(&url)
        .timeout(Duration::MAX) // Overrides the client_request_timeout_ms config
        .header("Accept", "text/event-stream");

    if let Some(id) = last_event_id {
        request = request.header("Last-Event-ID", id);
    }
    let result = request.send().await.and_then(|r| r.error_for_status());
    counter!(Metric::SseConnectionAttempts.name(), "result" => result.metric_label()).increment(1);
    result
}

/// Reads events until the connection drops, which always ends with an error
async fn read_events<T>(
    response: Response,
    tx: &Sender<ServerSentEvent<T>>,
    config: &Config,
    last_event_id: &mut Option<String>,
) -> Result<Infallible, Box<dyn Error + Send + Sync>>
where
    T: DeserializeOwned + Debug + 'static,
{
    let mut stream = response.bytes_stream();
    let mut buffer: Vec<u8> = Vec::new();

    loop {
        let event = timeout(config.stale_connection_timeout_ms, stream.next()).await;
        match event {
            Ok(Some(Ok(chunk))) => {
                buffer.extend_from_slice(&chunk);

                while let Some((idx, separator_length)) = find_separator(&buffer) {
                    // Drain including separator, then strip it
                    let mut event = buffer.drain(..idx + separator_length).collect::<Vec<u8>>();
                    event.truncate(event.len() - separator_length);

                    let raw = match String::from_utf8(event) {
                        Ok(string) => string,
                        Err(e) => {
                            error!("❌ SSE UTF-8 decode error: {}", e);
                            continue;
                        }
                    };

                    debug!("🔸 Received event: {:?}", raw.trim());
                    let event = match ServerSentEvent::<T>::from_str(&raw) {
                        Ok(event) => event,
                        Err(e) => {
                            warn!("⚠️ Failed to parse SSE event, skipping it: {}", e);
                            continue;
                        }
                    };

                    let event_id = event.id.clone();
                    match tx.send_timeout(event, config.send_timeout_ms).await {
                        Ok(()) => {
                            // Track last event id for resume support
                            if event_id.is_some() {
                                *last_event_id = event_id;
                            }
                        }
                        Err(SendTimeoutError::Timeout(_)) => {
                            warn!(
                                "⏳ SSE listener stalled for {}ms while forwarding event. Reconnecting...",
                                config.send_timeout_ms.as_millis()
                            );
                            return Err("SSE listener stalled".into());
                        }
                        Err(SendTimeoutError::Closed(_)) => {
                            error!("❌ SSE forwarding channel closed. Reconnecting...");
                            return Err("SSE forwarding channel closed".into());
                        }
                    }
                }
            }
            Ok(Some(Err(e))) => {
                // SSE stream error
                return Err(Box::new(e));
            }
            Ok(None) => {
                warn!("🔴 SSE stream ended");
                return Err("Stream closed".into());
            }
            Err(_) => {
                warn!("⏳ No data for {} seconds. Reconnecting...", config.stale_connection_timeout_ms.as_secs());
                return Err("Timeout".into());
            }
        }
    }
}

fn find_separator(buf: &[u8]) -> Option<(usize, usize)> {
    if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
        return Some((i, 4));
    }

    if let Some(i) = buf.windows(2).position(|w| w == b"\n\n") {
        return Some((i, 2));
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::time::Instant;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio::sync::mpsc;
    use tokio::task::JoinHandle;

    const SERVER_ERROR: &str = "HTTP/1.1 500 Internal Server Error\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
    const ONE_EVENT: &str =
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\nid: 1\ndata: []\n\n";

    fn config(url: String) -> Config {
        Config {
            url,
            retry_ms: 1,
            retry_max_delay: Duration::from_millis(10),
            stale_connection_timeout_ms: Duration::from_secs(5),
            send_timeout_ms: Duration::from_secs(1),
        }
    }

    /// Spawns `listen` and returns the connection changes it reports, in order. It retries forever, so abort it.
    fn spawn_listen(config: Config) -> (JoinHandle<()>, mpsc::UnboundedReceiver<bool>) {
        let (event_tx, event_rx) = mpsc::channel::<ServerSentEvent<Value>>(8);
        let (change_tx, change_rx) = mpsc::unbounded_channel();
        let handle = tokio::spawn(async move {
            let _event_rx = event_rx; // Keeps the channel open
            let _ = listen(event_tx, &Client::new(), &config, move |connected| {
                let _ = change_tx.send(connected);
            })
            .await;
        });
        (handle, change_rx)
    }

    /// Serves the responses in order, one per connection. Returns the url and when and what was requested.
    async fn serve(responses: Vec<&'static str>) -> (String, mpsc::UnboundedReceiver<(Instant, String)>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (request_tx, request_rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            for response in responses {
                let (mut socket, _) = listener.accept().await.unwrap();
                let requested_at = Instant::now();
                let mut request = [0; 1024];
                let length = socket.read(&mut request).await.unwrap();
                socket.write_all(response.as_bytes()).await.unwrap();
                let _ = request_tx.send((requested_at, String::from_utf8_lossy(&request[..length]).to_lowercase()));
            }
        });
        (url, request_rx)
    }

    async fn next<T>(rx: &mut mpsc::UnboundedReceiver<T>) -> T {
        timeout(Duration::from_secs(5), rx.recv()).await.expect("timed out").expect("channel closed")
    }

    #[tokio::test]
    async fn listen_reports_connected_and_then_disconnected_when_the_stream_ends() {
        let mut server = mockito::Server::new_async().await;
        server
            .mock("GET", "/eventstream/clip/v2")
            .with_status(200)
            .with_header("content-type", "text/event-stream")
            .with_body("id: 1\ndata: []\n\n")
            .create_async()
            .await;
        let (handle, mut changes) = spawn_listen(config(server.url()));

        assert!(next(&mut changes).await);
        assert!(!next(&mut changes).await);
        handle.abort();
    }

    #[tokio::test]
    async fn listen_keeps_reporting_disconnected_when_the_server_responds_with_an_error() {
        let mut server = mockito::Server::new_async().await;
        server.mock("GET", "/eventstream/clip/v2").with_status(500).expect_at_least(2).create_async().await;
        let (handle, mut changes) = spawn_listen(config(server.url()));

        assert!(!next(&mut changes).await);
        assert!(!next(&mut changes).await);
        handle.abort();
    }

    #[tokio::test]
    async fn listen_resets_the_backoff_after_a_successful_connection() {
        let responses =
            vec![SERVER_ERROR, SERVER_ERROR, SERVER_ERROR, SERVER_ERROR, ONE_EVENT, SERVER_ERROR, SERVER_ERROR];
        let (url, mut requests) = serve(responses).await;
        let (handle, _changes) =
            spawn_listen(Config { retry_ms: 50, retry_max_delay: Duration::from_secs(1), ..config(url) });

        let mut requested_at = Vec::new();
        for _ in 0..7 {
            requested_at.push(next(&mut requests).await.0);
        }
        handle.abort();

        // The delays are 50, 100, 150 and 250 ms before connecting, so 50 ms after it, or 400 ms without a reset
        let last_delay_before = requested_at[4] - requested_at[3];
        let first_delay_after = requested_at[6] - requested_at[5];
        assert!(
            first_delay_after < last_delay_before,
            "first delay after connecting {first_delay_after:?} should be shorter than {last_delay_before:?}"
        );
    }

    #[tokio::test]
    async fn listen_waits_before_reconnecting_when_the_stream_drops() {
        let (url, mut requests) = serve(vec![ONE_EVENT, SERVER_ERROR]).await;
        let (handle, _changes) = spawn_listen(Config { retry_ms: 50, ..config(url) });

        let (connected_at, _) = next(&mut requests).await;
        let (reconnected_at, _) = next(&mut requests).await;
        handle.abort();

        assert!(reconnected_at - connected_at >= Duration::from_millis(50));
    }

    #[tokio::test]
    async fn listen_resumes_from_the_last_event_id_after_a_reconnect() {
        let (url, mut requests) = serve(vec![ONE_EVENT, SERVER_ERROR]).await;
        let (handle, _changes) = spawn_listen(config(url));

        let (_, first_request) = next(&mut requests).await;
        let (_, second_request) = next(&mut requests).await;
        handle.abort();

        assert!(!first_request.contains("last-event-id"));
        assert!(second_request.contains("last-event-id: 1\r\n"));
    }
}
