use crate::repositories::{EventFilter, EventLogRepository, EventLogRepositoryError, StoredEvent};
use std::sync::Arc;
use thiserror::Error;
use tokio::sync::watch;

#[derive(Debug)]
pub struct EventLogService {
    event_log_repository: Arc<EventLogRepository>,
    latest_event_id_rx: watch::Receiver<i64>,
}

impl EventLogService {
    pub fn new(event_log_repository: Arc<EventLogRepository>, latest_event_id_rx: watch::Receiver<i64>) -> Self {
        EventLogService { event_log_repository, latest_event_id_rx }
    }

    /// Holds the id of the latest event and changes after every written event
    pub fn subscribe(&self) -> watch::Receiver<i64> {
        self.latest_event_id_rx.clone()
    }

    /// Returns at most `limit` events matching the filter before the given id, or the latest when there is none,
    /// newest first
    pub async fn list(
        &self,
        before: Option<i64>,
        limit: u32,
        filter: &EventFilter,
    ) -> Result<Vec<StoredEvent>, ListEventsError> {
        Ok(self.event_log_repository.list_before(before, limit, filter).await?)
    }

    /// Returns at most `limit` events matching the filter after the given id, oldest first
    pub async fn list_after(
        &self,
        after: i64,
        limit: u32,
        filter: &EventFilter,
    ) -> Result<Vec<StoredEvent>, ListEventsError> {
        Ok(self.event_log_repository.list_after(after, limit, filter).await?)
    }
}

#[derive(Debug, Error)]
pub enum ListEventsError {
    #[error(transparent)]
    Internal(#[from] EventLogRepositoryError),
}
