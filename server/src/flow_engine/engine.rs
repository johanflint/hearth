use crate::domain::Value;
use crate::flow_engine::SchedulerCommand;
use crate::flow_engine::context::Context;
use crate::flow_engine::expression::{ExpressionError, evaluate};
use crate::flow_engine::flow::{Flow, FlowNode, FlowNodeKind, SleepMode};
use crate::flow_engine::scope::Scope;
use crate::metrics::{Metric, MetricReason};
use ExecuteNodeResult::*;
use action_macros::track_failures;
use std::any::Any;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use tokio::sync::mpsc::Sender;
use tokio::sync::mpsc::error::SendError;
use tokio::time::Instant;
use tracing::{debug, error, info, instrument, trace, warn};

#[track_failures(Metric::FlowExecutionFailures.name())]
#[instrument(skip_all, fields(flow = flow.name(), metric_name = Metric::FlowExecutionDuration.name()))]
pub async fn execute(
    flow: Arc<Flow>,
    node_id: Option<String>,
    context: &Context,
    tx: Sender<SchedulerCommand>,
) -> Result<FlowExecutionReport, FlowEngineError> {
    // Only check the trigger for a fresh run, not when resuming after a Sleep node (node_id is Some).
    // The trigger already passed before the sleep was scheduled, re-checking it could incorrectly kill the
    // continuation for edge-trigged expressions like PropertyChanged, whose "changed" fact is only true for
    // the original event.
    if node_id.is_none() {
        debug!(trigger = %flow.trigger(), "⚖️ Evaluating trigger condition for flow...");
        let result = evaluate(flow.trigger(), context);
        match result {
            Ok(Value::Boolean(true)) => debug!("⚖️ Evaluating trigger condition for flow... true"),
            Ok(result) => {
                debug!(%result, "⚖️ Evaluating trigger condition for flow... false, skipping execution");
                return Ok(FlowExecutionReport::empty());
            }
            Err(error) => {
                warn!("⚖️ Evaluating trigger condition for flow... failed, {}", error);
                return Err(FlowEngineError::FailedTriggerEvaluation(error));
            }
        }
    }

    info!("▶️ Executing flow...");
    let start = Instant::now();

    let mut scope = Scope::new();

    let start_node = if let Some(node_id) = node_id {
        let node = flow.node_by_id(&node_id).ok_or_else(|| FlowEngineError::MissingProvidedStartNode(node_id))?;
        // Passed node_id may point to an end node if it follows a sleep node
        if matches!(node.kind(), FlowNodeKind::End) { None } else { Some(node) }
    } else {
        Some(flow.start_node())
    };

    let mut next_node = start_node;
    while let Some(node) = next_node {
        next_node = match execute_node(node, context, &mut scope).await? {
            Next(node) => Some(node),
            End => None,
            Sleep { duration, mode, sleep_node_id, next } => {
                tx.send(SchedulerCommand::ScheduleOnce {
                    flow: flow.clone(),
                    sleep_node_id: sleep_node_id.to_string(),
                    node_id: next.id().to_string(),
                    delay: duration,
                    mode,
                })
                .await?;
                None
            }
        }
    }

    let duration = Instant::now() - start;
    info!(duration = ?duration, "▶️ Executing flow... OK");

    Ok(FlowExecutionReport { scope: scope.take(), duration })
}

#[instrument(fields(node = node.id()), skip_all)]
async fn execute_node<'a>(
    node: &'a FlowNode,
    context: &Context,
    scope: &mut Scope,
) -> Result<ExecuteNodeResult<'a>, FlowEngineError> {
    trace!("{:?}", node);

    let next_flow_link = match node.kind() {
        FlowNodeKind::Action(action_flow_node) => {
            info!("Executing action {}", action_flow_node.action().kind());
            action_flow_node.action().execute(context, scope).await;
            node.outgoing_nodes().first()
        }
        FlowNodeKind::Conditional(expression) => {
            debug!(%expression, "⚖️ Evaluating conditional node '{}'...", node.id());
            let result = evaluate(expression, context);
            match result {
                Ok(value) => {
                    let flow_link = node.outgoing_nodes().iter().find(|link| *link.value() == value);
                    if flow_link.is_none() {
                        error!(expression_result = %value, "⚖️ Evaluating conditional node '{}'... failed, next node not found", node.id());
                        return Err(FlowEngineError::NoMatchingFlowLink {
                            node_id: node.id().to_string(),
                            evaluated_value: value,
                        });
                    }

                    info!(result = %value, "⚖️ Evaluating conditional node '{}'... OK, link found", node.id());
                    flow_link
                }
                Err(error) => {
                    warn!("⚖️ Evaluating conditional node '{}'... failed, {}", node.id(), error);
                    return Err(FlowEngineError::FailedConditionalExpressionEvaluation {
                        node_id: node.id().to_string(),
                        error,
                    });
                }
            }
        }
        _ => node.outgoing_nodes().first(),
    };

    let next_node = next_flow_link.ok_or_else(|| FlowEngineError::MissingOutgoingNode(node.id().to_owned()))?.node();

    debug!("Next node: {}", next_node.id());

    if let FlowNodeKind::Sleep(duration, mode) = node.kind() {
        return Ok(Sleep { duration: *duration, mode: *mode, sleep_node_id: node.id(), next: next_node });
    }

    match next_node.kind() {
        FlowNodeKind::End => Ok(End),
        _ => Ok(Next(next_node)),
    }
}

enum ExecuteNodeResult<'a> {
    Next(&'a FlowNode),
    End,
    Sleep { duration: Duration, mode: SleepMode, sleep_node_id: &'a str, next: &'a FlowNode },
}

#[derive(Error, Debug)]
pub enum FlowEngineError {
    #[error("missing outgoing node for node '{0}'")]
    MissingOutgoingNode(String),
    #[error("evaluation of the flow trigger failed: {0}")]
    FailedTriggerEvaluation(ExpressionError),
    #[error("evaluation of the expression in the conditional node '{node_id}' failed: {error}")]
    FailedConditionalExpressionEvaluation { node_id: String, error: ExpressionError },
    #[error("node '{node_id}' evaluated to '{:?}', but no matching outgoing link was found", evaluated_value)]
    NoMatchingFlowLink { node_id: String, evaluated_value: Value },
    #[error(transparent)]
    FailedScheduleSleepCommand(#[from] SendError<SchedulerCommand>),
    #[error("missing provided start node '{0}'")]
    MissingProvidedStartNode(String),
}

impl MetricReason for FlowEngineError {
    fn metric_reason(&self) -> &'static str {
        match self {
            FlowEngineError::MissingOutgoingNode(_) => "missing_outgoing_node",
            FlowEngineError::FailedTriggerEvaluation(_) => "trigger_evaluation_failed",
            FlowEngineError::FailedConditionalExpressionEvaluation { .. } => "conditional_evaluation_failed",
            FlowEngineError::NoMatchingFlowLink { .. } => "no_matching_flow_link",
            FlowEngineError::FailedScheduleSleepCommand(_) => "schedule_sleep_command_failed",
            FlowEngineError::MissingProvidedStartNode(_) => "missing_provided_start_node",
        }
    }
}

#[derive(Debug)]
pub struct FlowExecutionReport {
    scope: HashMap<String, Box<dyn Any + Send + Sync>>,
    #[allow(dead_code)]
    duration: Duration,
}

impl FlowExecutionReport {
    #[cfg(test)]
    pub fn new(scope: HashMap<String, Box<dyn Any + Send + Sync>>, duration: Duration) -> Self {
        FlowExecutionReport { scope, duration }
    }

    pub fn empty() -> Self {
        FlowExecutionReport { scope: HashMap::with_capacity(0), duration: Duration::ZERO }
    }

    #[allow(dead_code)]
    pub fn scope(&self) -> &HashMap<String, Box<dyn Any + Send + Sync>> {
        &self.scope
    }

    pub fn take_from_scope<T: 'static + Send + Sync>(mut self, k: &str) -> Option<T> {
        self.scope.remove(k).and_then(|v| v.downcast::<T>().ok().map(|boxed| *boxed))
    }

    #[allow(dead_code)]
    pub fn duration(&self) -> Duration {
        self.duration
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::DispatchId;
    use crate::domain::{InitiatedBy, Number};
    use crate::flow_engine::Expression::Literal;
    use crate::flow_engine::action::LogAction;
    use crate::flow_engine::flow::{ActionFlowNode, FlowLink, FlowNodeKind};
    use chrono_tz::Tz;
    use std::sync::Arc;
    use test_log::test;
    use tokio::sync::mpsc;

    #[test(tokio::test)]
    async fn executes_a_flow_with_one_action_node() {
        let end_node = FlowNode::new("end_node".to_string(), vec![], FlowNodeKind::End);

        let action = LogAction::new("Hello".to_string());
        let log_node = FlowNode::new(
            "log_node".to_string(),
            vec![FlowLink::new(Arc::new(end_node), Value::None)],
            FlowNodeKind::Action(ActionFlowNode::new(Box::new(action))),
        );

        let start_node = FlowNode::new(
            "startNode".to_string(),
            vec![FlowLink::new(Arc::new(log_node), Value::None)],
            FlowNodeKind::Start,
        );
        let flow =
            Flow::new("id".to_string(), "flow".to_string(), None, None, Arc::new(start_node), HashMap::new()).unwrap();

        let (scheduler_tx, _scheduler_rx) = mpsc::channel::<SchedulerCommand>(32);
        let result = execute(Arc::new(flow), None, &Context::default(), scheduler_tx).await;
        assert!(result.is_ok());
    }

    #[test(tokio::test)]
    async fn skips_execution_if_the_trigger_returns_false() {
        let start_node = FlowNode::new("startNode".to_string(), vec![], FlowNodeKind::Start);
        let flow = Flow::new(
            "id".to_string(),
            "flow".to_string(),
            None,
            Some(Literal { value: Value::Boolean(false) }),
            Arc::new(start_node),
            HashMap::new(),
        )
        .unwrap();

        let (scheduler_tx, _scheduler_rx) = mpsc::channel::<SchedulerCommand>(32);
        let result = execute(Arc::new(flow), None, &Context::default(), scheduler_tx).await;
        assert!(result.is_ok());
        let result = result.unwrap();
        assert!(result.scope.is_empty());
        assert_eq!(result.duration, Duration::ZERO);
    }

    #[test(tokio::test)]
    async fn does_not_re_evaluate_the_trigger_when_resuming_after_a_sleep() {
        let dispatch_id = DispatchId::new();
        use crate::flow_engine::Expression::PropertyChanged;
        use crate::store::PropertyChange;

        let end_node = Arc::new(FlowNode::new("endNode".to_string(), vec![], FlowNodeKind::End));
        // A witness node: resuming straight into endNode would look identical
        // (an empty, successful report) whether resumption actually happened
        // or the trigger re-check wrongly short-circuited it. A second sleep
        // gives us an observable side effect - another ScheduleOnce command -
        // only if execution genuinely continued past the resume point.
        let witness_sleep_node = Arc::new(FlowNode::new(
            "witnessSleepNode".to_string(),
            vec![FlowLink::new(end_node.clone(), Value::None)],
            FlowNodeKind::Sleep(Duration::from_secs(1), SleepMode::Parallel),
        ));
        let mid_node = Arc::new(FlowNode::new(
            "midNode".to_string(),
            vec![FlowLink::new(witness_sleep_node.clone(), Value::None)],
            FlowNodeKind::Action(ActionFlowNode::new(Box::new(LogAction::new("resumed".to_string())))),
        ));
        let sleep_node = Arc::new(FlowNode::new(
            "sleepNode".to_string(),
            vec![FlowLink::new(mid_node.clone(), Value::None)],
            FlowNodeKind::Sleep(Duration::from_secs(1), SleepMode::Parallel),
        ));
        let start_node = Arc::new(FlowNode::new(
            "startNode".to_string(),
            vec![FlowLink::new(sleep_node.clone(), Value::None)],
            FlowNodeKind::Start,
        ));
        let nodes_by_id = HashMap::from([
            (start_node.id().to_string(), start_node.clone()),
            (sleep_node.id().to_string(), sleep_node.clone()),
            (mid_node.id().to_string(), mid_node.clone()),
            (witness_sleep_node.id().to_string(), witness_sleep_node.clone()),
            (end_node.id().to_string(), end_node.clone()),
        ]);
        let trigger = PropertyChanged { device_id: "device".to_string(), property_id: "on".to_string() };
        let flow = Arc::new(
            Flow::new("id".to_string(), "flow".to_string(), None, Some(trigger), start_node, nodes_by_id).unwrap(),
        );

        let (scheduler_tx, mut scheduler_rx) = mpsc::channel::<SchedulerCommand>(32);

        // The property change that fires the flow - only true for this event's context
        let triggering_context = Context::builder(Tz::UTC)
            .changed(Some(PropertyChange {
                device_id: "device".to_string(),
                property_id: "on".to_string(),
                initiated_by: InitiatedBy::Hearth(dispatch_id),
            }))
            .build();
        execute(flow.clone(), None, &triggering_context, scheduler_tx.clone()).await.unwrap();
        assert!(
            matches!(scheduler_rx.recv().await, Some(SchedulerCommand::ScheduleOnce { node_id, .. }) if node_id == "midNode")
        );

        // The scheduler resumes later with a fresh, "nothing changed" context
        let resume_context = Context::default();
        execute(flow, Some("midNode".to_string()), &resume_context, scheduler_tx).await.unwrap();

        // The continuation must still run (and reach the witness sleep) even though
        // the trigger would evaluate to false against this context
        assert!(
            matches!(scheduler_rx.recv().await, Some(SchedulerCommand::ScheduleOnce { node_id, .. }) if node_id == "endNode"),
            "expected the flow to resume past midNode instead of being killed by trigger re-evaluation"
        );
    }

    #[test(tokio::test)]
    async fn fails_if_the_start_node_id_cannot_be_found() {
        let start_node = FlowNode::new("startNode".to_string(), vec![], FlowNodeKind::Start);
        let flow =
            Flow::new("id".to_string(), "flow".to_string(), None, None, Arc::new(start_node), HashMap::new()).unwrap();

        let (scheduler_tx, _scheduler_rx) = mpsc::channel::<SchedulerCommand>(32);
        let result = execute(Arc::new(flow), Some("unknown".to_string()), &Context::default(), scheduler_tx).await;
        assert!(matches!(result, Err(FlowEngineError::MissingProvidedStartNode(_))));
    }

    #[test(tokio::test)]
    async fn fails_if_an_outgoing_node_is_missing() {
        let start_node = FlowNode::new("startNode".to_string(), vec![], FlowNodeKind::Start);
        let flow =
            Flow::new("id".to_string(), "flow".to_string(), None, None, Arc::new(start_node), HashMap::new()).unwrap();

        let (scheduler_tx, _scheduler_rx) = mpsc::channel::<SchedulerCommand>(32);
        let result = execute(Arc::new(flow), None, &Context::default(), scheduler_tx).await;
        assert!(matches!(result, Err(FlowEngineError::MissingOutgoingNode(_))));
    }

    #[test(tokio::test)]
    async fn sends_a_schedule_once_command_for_a_sleep_node() {
        let end_node = FlowNode::new("end_node".to_string(), vec![], FlowNodeKind::End);

        let sleep_node = FlowNode::new(
            "sleep_node".to_string(),
            vec![FlowLink::new(Arc::new(end_node), Value::None)],
            FlowNodeKind::Sleep(Duration::from_secs(42), SleepMode::Restart),
        );

        let start_node = FlowNode::new(
            "startNode".to_string(),
            vec![FlowLink::new(Arc::new(sleep_node), Value::None)],
            FlowNodeKind::Start,
        );
        let original_flow = Arc::new(
            Flow::new("id".to_string(), "flow".to_string(), None, None, Arc::new(start_node), HashMap::new()).unwrap(),
        );

        let (scheduler_tx, mut scheduler_rx) = mpsc::channel::<SchedulerCommand>(32);

        execute(original_flow.clone(), None, &Context::default(), scheduler_tx).await.unwrap();
        let received_command = scheduler_rx.recv().await;
        if let Some(SchedulerCommand::ScheduleOnce { flow: scheduled_flow, sleep_node_id, node_id, delay, mode }) =
            received_command
        {
            // The id should not just match, the exact `Arc<Flow>` that started the sleep must match, so a later
            // reload can't swap it out
            assert!(Arc::ptr_eq(&original_flow, &scheduled_flow));
            // The sleep node identifies the sleep for its mode, the next node is where the run resumes
            assert_eq!(sleep_node_id, "sleep_node");
            assert_eq!(node_id, "end_node");
            assert_eq!(delay, Duration::from_secs(42));
            assert_eq!(mode, SleepMode::Restart);
        } else {
            panic!("Expected ScheduleOnce command");
        }
    }

    #[test(tokio::test)]
    async fn resumes_execution_at_the_specified_node_id() {
        let end_node = Arc::new(FlowNode::new("end_node".to_string(), vec![], FlowNodeKind::End));

        let sleep_node = Arc::new(FlowNode::new(
            "sleepNode".to_string(),
            vec![FlowLink::new(end_node.clone(), Value::None)],
            FlowNodeKind::Sleep(Duration::from_secs(42), SleepMode::Parallel),
        ));

        let start_node = Arc::new(FlowNode::new(
            "startNode".to_string(),
            vec![FlowLink::new(sleep_node.clone(), Value::None)],
            FlowNodeKind::Start,
        ));
        let nodes_by_id = HashMap::from([
            (start_node.id().to_string(), start_node.clone()),
            (sleep_node.id().to_string(), sleep_node.clone()),
            (end_node.id().to_string(), end_node.clone()),
        ]);
        let flow = Flow::new("id".to_string(), "flow".to_string(), None, None, start_node, nodes_by_id).unwrap();

        let (scheduler_tx, mut scheduler_rx) = mpsc::channel::<SchedulerCommand>(32);
        let result =
            execute(Arc::new(flow), Some("end_node".to_string()), &Context::default(), scheduler_tx).await.unwrap();

        // Ensure that nothing was scheduled
        assert!(scheduler_rx.try_recv().is_err(), "Expected no scheduler commands to be sent");
        assert!(result.scope.is_empty());
    }

    #[test(tokio::test)]
    async fn executes_a_conditional_node() {
        let end_node_true = Arc::new(FlowNode::new("end_node_true".to_string(), vec![], FlowNodeKind::End));
        let end_node_false = Arc::new(FlowNode::new("end_node_false".to_string(), vec![], FlowNodeKind::End));

        let conditional_node = Arc::new(FlowNode::new(
            "conditionalNode".to_string(),
            vec![
                FlowLink::new(end_node_true.clone(), Value::Boolean(true)),
                FlowLink::new(end_node_false.clone(), Value::Boolean(false)),
            ],
            FlowNodeKind::Conditional(Literal { value: Value::Boolean(true) }),
        ));

        let start_node = Arc::new(FlowNode::new(
            "startNode".to_string(),
            vec![FlowLink::new(conditional_node.clone(), Value::None)],
            FlowNodeKind::Start,
        ));
        let nodes_by_id = HashMap::from([
            (start_node.id().to_string(), start_node.clone()),
            (conditional_node.id().to_string(), conditional_node.clone()),
            (end_node_true.id().to_string(), end_node_true.clone()),
            (end_node_false.id().to_string(), end_node_false.clone()),
        ]);
        let flow = Flow::new("id".to_string(), "flow".to_string(), None, None, start_node, nodes_by_id).unwrap();

        let (scheduler_tx, mut scheduler_rx) = mpsc::channel::<SchedulerCommand>(32);
        let result = execute(Arc::new(flow), None, &Context::default(), scheduler_tx).await.unwrap();

        assert!(scheduler_rx.try_recv().is_err(), "Expected no scheduler commands to be sent");
        assert!(result.scope.is_empty());
        println!("{:?}", result);
    }

    #[test(tokio::test)]
    async fn fails_if_a_conditional_node_has_no_matching_link() {
        let end_node_true = Arc::new(FlowNode::new("end_node_true".to_string(), vec![], FlowNodeKind::End));
        let end_node_false = Arc::new(FlowNode::new("end_node_false".to_string(), vec![], FlowNodeKind::End));

        let conditional_node = Arc::new(FlowNode::new(
            "conditionalNode".to_string(),
            vec![
                FlowLink::new(end_node_true.clone(), Value::Number(Number::PositiveInt(42))),
                FlowLink::new(end_node_false.clone(), Value::Boolean(false)),
            ],
            FlowNodeKind::Conditional(Literal { value: Value::Number(Number::Float(0.1)) }),
        ));

        let start_node = Arc::new(FlowNode::new(
            "startNode".to_string(),
            vec![FlowLink::new(conditional_node.clone(), Value::None)],
            FlowNodeKind::Start,
        ));
        let nodes_by_id = HashMap::from([
            (start_node.id().to_string(), start_node.clone()),
            (conditional_node.id().to_string(), conditional_node.clone()),
            (end_node_true.id().to_string(), end_node_true.clone()),
            (end_node_false.id().to_string(), end_node_false.clone()),
        ]);
        let flow = Flow::new("id".to_string(), "flow".to_string(), None, None, start_node, nodes_by_id).unwrap();

        let (scheduler_tx, mut scheduler_rx) = mpsc::channel::<SchedulerCommand>(32);
        let result = execute(Arc::new(flow), None, &Context::default(), scheduler_tx).await;

        assert!(scheduler_rx.try_recv().is_err(), "Expected no scheduler commands to be sent");
        assert!(matches!(result, Err(FlowEngineError::NoMatchingFlowLink { .. })));
    }
}
