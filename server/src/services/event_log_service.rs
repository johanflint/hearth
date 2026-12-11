use crate::repositories::{EventFilter, EventLogRepository, EventLogRepositoryError, StoredEvent};
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug)]
pub struct EventLogService {
    event_log_repository: Arc<EventLogRepository>,
}

impl EventLogService {
    pub fn new(event_log_repository: Arc<EventLogRepository>) -> Self {
        EventLogService { event_log_repository }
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
}

#[derive(Debug, Error)]
pub enum ListEventsError {
    #[error(transparent)]
    Internal(#[from] EventLogRepositoryError),
}
