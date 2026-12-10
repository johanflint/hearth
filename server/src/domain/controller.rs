use crate::domain::DispatchId;
use crate::domain::commands::Command;
use async_trait::async_trait;
use std::fmt::Debug;

#[async_trait]
pub trait Controller: Debug + Send + Sync {
    fn id(&self) -> &'static str;

    /// Fails with the writes that the integration didn't accept, the other writes may have succeeded.
    async fn execute(&self, dispatch_id: DispatchId, command: Command) -> Result<(), Vec<CommandFailure>>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct CommandFailure {
    pub device_id: String,
    pub reason: FailureReason,
    pub detail: String, // Untranslated detail string for debugging purposes
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FailureReason {
    /// The integration didn't answer in time
    Timeout,
    /// The request didn't reach the integration
    Unreachable,
    /// The integration refused the command because it received too many
    RateLimited,
    /// The integration answered with an error
    Rejected,
}
