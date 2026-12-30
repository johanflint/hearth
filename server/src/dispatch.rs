use crate::domain::controller_registry::RegisteredController;
use crate::domain::{Command, CommandFailure, DispatchId};
use crate::event_log;
use crate::event_log::{EventLogMessage, EventLogSender, Origins};
use chrono::Utc;

/// Sends a command to its controller, and records the dispatch and any failures in the event log
pub async fn dispatch(
    controller: &RegisteredController,
    command: Command,
    origins: Origins,
    user_id: Option<String>,
    event_log: &EventLogSender,
) -> Result<(), Vec<CommandFailure>> {
    let dispatch_id = DispatchId::new();
    event_log::send(event_log, EventLogMessage::Dispatched { id: dispatch_id, at: Utc::now(), origins, user_id });
    controller.execute(dispatch_id, command).await.inspect_err(|failures| {
        for failure in failures {
            event_log::send(
                event_log,
                EventLogMessage::CommandFailed {
                    at: Utc::now(),
                    dispatch_id,
                    integration: controller.id(),
                    device_id: failure.device_id.clone(),
                    reason: failure.reason,
                    detail: failure.detail.clone(),
                },
            );
        }
    })
}
