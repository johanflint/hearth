use crate::attention::FlowRunReporter;
use crate::claim_registry::{AuthorizeError, Claim, ClaimOrigin, ClaimRegistry};
use crate::domain::controller_registry::RegisteredController;
use crate::domain::{ClaimMode, Command, CommandFailure, Device, DispatchId, GeoLocation, controller_registry};
use crate::event_log::{EventLogMessage, EventLogSender, Origins};
use crate::flow_engine::flow::Flow;
use crate::flow_engine::property_command::ResolvedPropertyCommand;
use crate::flow_engine::{CommandMap, Context, FlowEngineError, FlowExecutionReport, FlowTrigger};
use crate::preset_registry::PresetRegistry;
use crate::scheduler::SchedulerCommand;
use crate::store::StoreSnapshot;
use crate::{event_log, flow_engine};
use chrono::Utc;
use chrono_tz::Tz;
use futures::stream::FuturesUnordered;
use futures::stream::StreamExt;
use std::collections::{BTreeSet, HashMap};
use std::fmt::Debug;
use std::sync::Arc;
use tokio::sync::mpsc::Sender;
use tracing::{info, instrument, warn};

type ZoneId = String;
type GroupId = String;
type DeviceId = String;
type PropertyId = String;
type FlowId = String;

#[derive(Debug)]
struct Proposal<T> {
    origin: Arc<Flow>,
    value: T,
}

type ProposalMap = HashMap<(DeviceId, PropertyId), Vec<Proposal<ResolvedPropertyCommand>>>;
type ClaimProposalMap = HashMap<DeviceId, Vec<Proposal<ClaimMode>>>;
type GroupProposalMap = HashMap<DeviceId, Vec<Proposal<GroupId>>>;
type ZoneProposalMap = HashMap<DeviceId, Vec<Proposal<ZoneId>>>;

// The commands for one device after merging the command maps of all flows
#[derive(Default, PartialEq, Debug)]
pub struct DispatchCommand {
    pub zone_id: Option<ZoneId>,
    pub group_id: Option<GroupId>,
    pub claim: Option<Claim>,
    pub properties: HashMap<PropertyId, ResolvedPropertyCommand>,
    pub flow_ids: HashMap<PropertyId, Vec<FlowId>>,
}

pub type DispatchMap = HashMap<DeviceId, DispatchCommand>;

#[derive(Debug, Clone)]
pub struct FlowRunEnvironment {
    pub flow_run_reporter: Arc<FlowRunReporter>,
    pub claim_registry: Arc<ClaimRegistry>,
    pub event_log: EventLogSender,
    pub geo_location: GeoLocation,
    pub timezone: Tz,
}

#[instrument(skip_all, fields(flow = flow.name(), node_id = node_id))]
pub async fn execute_flow(
    flow: Arc<Flow>,
    node_id: String,
    snapshot: StoreSnapshot,
    preset_registry: Arc<PresetRegistry>,
    tx: Sender<SchedulerCommand>,
    environment: &FlowRunEnvironment,
) {
    let context = Context::builder(environment.timezone)
        .snapshot(snapshot.clone())
        .preset_registry(preset_registry) // Passing the Arc to avoid expensive copies
        .location(environment.geo_location.clone())
        .build();
    let result = flow_engine::execute(flow.clone(), Some(node_id.clone()), &context, tx).await;
    let trigger = FlowTrigger::Wake { node_id };
    let Some(report) = report_run(&environment.flow_run_reporter, &environment.event_log, &trigger, flow, result)
    else {
        // No successful runs
        return;
    };

    let dispatch_map = merge_command_maps(vec![report]);
    dispatch_commands(&snapshot, dispatch_map, &environment.claim_registry, &environment.event_log).await;
}

#[instrument(skip_all)]
pub async fn execute_flows(
    flows: Vec<Arc<Flow>>,
    snapshot: StoreSnapshot,
    preset_registry: Arc<PresetRegistry>,
    trigger: FlowTrigger,
    tx: Sender<SchedulerCommand>,
    environment: &FlowRunEnvironment,
) {
    let context = Context::builder(environment.timezone)
        .snapshot(snapshot.clone())
        .preset_registry(preset_registry)
        .changed(trigger.changed().cloned())
        .location(environment.geo_location.clone())
        .build();
    let results = FuturesUnordered::from_iter(flows.into_iter().map(|flow| async {
        let result = flow_engine::execute(flow.clone(), None, &context, tx.clone()).await;
        report_run(&environment.flow_run_reporter, &environment.event_log, &trigger, flow, result)
    }))
    .collect::<Vec<_>>()
    .await;

    let dispatch_map = merge_command_maps(results.into_iter().flatten().collect());
    dispatch_commands(&snapshot, dispatch_map, &environment.claim_registry, &environment.event_log).await;
}

fn report_run(
    reporter: &FlowRunReporter,
    event_log: &EventLogSender,
    trigger: &FlowTrigger,
    flow: Arc<Flow>,
    result: Result<FlowExecutionReport, FlowEngineError>,
) -> Option<(Arc<Flow>, FlowExecutionReport)> {
    match result {
        Ok(report) => {
            reporter.succeeded(flow.id());
            Some((flow, report))
        }
        Err(error) => {
            let message = EventLogMessage::FlowFailed {
                at: Utc::now(),
                flow_id: flow.id().to_string(),
                trigger: trigger.clone(),
                detail: error.to_string(),
            };
            event_log::send(event_log, message);
            reporter.failed(flow.id(), error);
            None
        }
    }
}

fn merge_command_maps(reports: Vec<(Arc<Flow>, FlowExecutionReport)>) -> DispatchMap {
    let mut proposals: ProposalMap = HashMap::new();
    let mut claim_proposals: ClaimProposalMap = HashMap::new();
    let mut group_proposals: GroupProposalMap = HashMap::new();
    let mut zone_proposals: ZoneProposalMap = HashMap::new();

    for (origin, report) in reports {
        if let Some(command_map) = report.take_from_scope::<CommandMap>("command_map") {
            for (device_id, device_command) in command_map {
                if let Some(zone_id) = device_command.zone_id {
                    zone_proposals
                        .entry(device_id.clone())
                        .or_default()
                        .push(Proposal { origin: origin.clone(), value: zone_id })
                }

                if let Some(group_id) = device_command.group_id {
                    group_proposals
                        .entry(device_id.clone())
                        .or_default()
                        .push(Proposal { origin: origin.clone(), value: group_id })
                }

                if let Some(claim) = device_command.claim {
                    claim_proposals
                        .entry(device_id.clone())
                        .or_default()
                        .push(Proposal { origin: origin.clone(), value: claim })
                }

                for (property_id, command) in device_command.properties {
                    proposals
                        .entry((device_id.clone(), property_id))
                        .or_default()
                        .push(Proposal { origin: origin.clone(), value: command });
                }
            }
        }
    }

    let mut merged_map: DispatchMap = HashMap::new();
    // Disagreeing flows only lose the zone optimization, the properties are still sent per device
    for (device_id, zone_ids) in zone_proposals {
        if let Some(zone_id) = agreed_value(&zone_ids) {
            merged_map.entry(device_id).or_default().zone_id = Some(zone_id.clone());
        }
    }

    // Disagreeing flows only lose the group optimization, the properties are still sent per device
    for (device_id, group_ids) in group_proposals {
        if let Some(group_id) = agreed_value(&group_ids) {
            merged_map.entry(device_id).or_default().group_id = Some(group_id.clone());
        }
    }

    for ((device_id, property_id), writes) in proposals {
        let Some(command) = agreed_value(&writes) else {
            log_conflict(&device_id, &property_id, &writes);
            continue;
        };

        let dispatch_command = merged_map.entry(device_id).or_default();
        dispatch_command.properties.insert(property_id.clone(), command.clone());
        dispatch_command.flow_ids.insert(property_id, flow_ids(&writes));
    }

    for (device_id, claims) in claim_proposals {
        let Some(mode) = agreed_value(&claims) else {
            log_claim_conflict(&device_id, &claims);
            continue;
        };
        let origin = ClaimOrigin::Flows(flow_ids(&claims));
        merged_map.entry(device_id).or_default().claim = Some(Claim { mode: *mode, origin });
    }

    merged_map
}

fn agreed_value<T: PartialEq>(proposals: &[Proposal<T>]) -> Option<&T> {
    let first = proposals.first()?;
    proposals.iter().all(|p| p.value == first.value).then_some(&first.value)
}

fn log_conflict(device_id: &DeviceId, property_id: &PropertyId, writes: &[Proposal<ResolvedPropertyCommand>]) {
    #[rustfmt::skip]
    warn!(device_id, property_id, proposals = ?describe(writes), "⚠️ Conflicting same-precedence writes; skipping this property, no command dispatched");
}

fn log_claim_conflict(device_id: &DeviceId, claims: &[Proposal<ClaimMode>]) {
    warn!(device_id, proposals = ?describe(claims), "⚠️ Conflicting claims; leaving the claim of this device unchanged");
}

fn describe<T: Debug>(proposals: &[Proposal<T>]) -> Vec<String> {
    let mut descriptions: Vec<String> =
        proposals.iter().map(|p| format!("flow '{}' requested {:?}", p.origin.id(), p.value)).collect();
    descriptions.sort_unstable();
    descriptions
}

fn flow_ids<T>(proposals: &[Proposal<T>]) -> Vec<FlowId> {
    let mut flow_ids: Vec<FlowId> = proposals.iter().map(|p| p.origin.id().to_string()).collect();
    flow_ids.sort_unstable();
    flow_ids
}

struct DeviceDispatch {
    zone_id: Option<ZoneId>,
    group_id: Option<GroupId>,
    device: Arc<Device>,
    controller: Arc<RegisteredController>,
    properties: HashMap<PropertyId, ResolvedPropertyCommand>,
    flow_ids: HashMap<PropertyId, Vec<FlowId>>,
}

async fn dispatch_commands(
    snapshot: &StoreSnapshot,
    dispatch_map: DispatchMap,
    claim_registry: &ClaimRegistry,
    event_log: &EventLogSender,
) {
    let dispatches = authorize_dispatches(claim_registry, snapshot, dispatch_map);
    for (controller, command, origins) in controller_commands(snapshot, dispatches) {
        let dispatch_id = DispatchId::new();
        event_log::send(event_log, EventLogMessage::Dispatched { id: dispatch_id, at: Utc::now(), origins });
        if let Err(failures) = controller.execute(dispatch_id, command).await {
            let integration = controller.id();
            for CommandFailure { device_id, reason, detail } in failures {
                event_log::send(
                    event_log,
                    EventLogMessage::CommandFailed {
                        at: Utc::now(),
                        dispatch_id,
                        integration,
                        device_id,
                        reason,
                        detail,
                    },
                );
            }
        }
    }
}

fn authorize_dispatches(
    claim_registry: &ClaimRegistry,
    snapshot: &StoreSnapshot,
    dispatch_map: DispatchMap,
) -> HashMap<DeviceId, DeviceDispatch> {
    let mut dispatches: HashMap<DeviceId, DeviceDispatch> = HashMap::new();
    for (device_id, device_command) in dispatch_map {
        let Some(device) = snapshot.devices.get(&device_id) else { continue };
        match claim_registry.authorize(device, device_command.claim) {
            Ok(()) => {}
            Err(AuthorizeError::Claimed(held_claim)) => {
                info!(device_id, claimed_by = %held_claim, "Device '{}' is claimed by {}, skipping writes without a claim", device.name, held_claim);
                continue;
            }
            Err(AuthorizeError::NotClaimable(_)) => {
                warn!(device_id, "⚠️ Device '{}' is not claimable, skipping writes", device.name);
                continue;
            }
        }

        let properties = filter_flow_editable_properties(device, device_command.properties);
        if properties.is_empty() {
            continue;
        }

        let mut flow_ids = device_command.flow_ids;
        flow_ids.retain(|property_id, _| properties.contains_key(property_id));

        let Some(controller) = device.controller_id.and_then(controller_registry::get) else {
            warn!(device_id, "⚠️ Device '{}' is not tied to a controller", device.name);
            continue;
        };
        dispatches.insert(
            device_id,
            DeviceDispatch {
                zone_id: device_command.zone_id,
                group_id: device_command.group_id,
                device: device.clone(),
                controller,
                properties,
                flow_ids,
            },
        );
    }
    dispatches
}

// Drops properties that a flow is not allowed to write (unknown and marked as readonly).
fn filter_flow_editable_properties(
    device: &Device,
    properties: HashMap<PropertyId, ResolvedPropertyCommand>,
) -> HashMap<PropertyId, ResolvedPropertyCommand> {
    properties
        .into_iter()
        .filter(|(property_id, _)| match device.properties.get(property_id) {
            Some(property) if property.readonly() => {
                warn!(
                    device_id = device.id,
                    property_id,
                    "⚠️ Ignoring a command to set readonly property '{}' for device '{}'",
                    property_id,
                    device.name
                );
                false
            }
            Some(_) => true,
            None => {
                warn!(
                    device_id = device.id,
                    property_id,
                    "⚠️ Ignoring a command to set unknown property '{}' for device '{}'",
                    property_id,
                    device.name
                );
                false
            }
        })
        .collect()
}

// Determines which command to send to which controller. A zone or group command is only used for a zone or group
// that a flow targeted, and only when every member is dispatched with the same properties, otherwise it would change
// more than the flows stated.
fn controller_commands(
    snapshot: &StoreSnapshot,
    mut dispatches: HashMap<DeviceId, DeviceDispatch>,
) -> Vec<(Arc<RegisteredController>, Command, Origins)> {
    let mut commands = Vec::new();
    let zone_ids: BTreeSet<ZoneId> = dispatches.values().filter_map(|d| d.zone_id.clone()).collect();
    for zone_id in zone_ids {
        let Some(zone) = snapshot.zones.get(&zone_id) else { continue };
        let member_ids = zone.members(&snapshot.groups);
        let is_targeted = |dispatch: &DeviceDispatch| dispatch.zone_id.as_ref() == Some(&zone.id);
        if zone.external_id.is_none() || !is_exact_match(&member_ids, &dispatches, is_targeted) {
            continue;
        }

        let members: Vec<DeviceDispatch> = member_ids.iter().filter_map(|id| dispatches.remove(id)).collect();
        let origins = origins(&members);
        let mut members = members.into_iter();
        let Some(first) = members.next() else { continue };

        let controller = first.controller;
        let property = Arc::new(first.properties);
        let devices = std::iter::once(first.device).chain(members.map(|member| member.device)).collect();
        commands.push((controller, Command::ControlZone { zone: zone.clone(), devices, property }, origins));
    }
    let group_ids: BTreeSet<GroupId> = dispatches.values().filter_map(|d| d.group_id.clone()).collect();
    for group_id in group_ids {
        let Some(group) = snapshot.groups.get(&group_id) else { continue };
        let is_targeted = |dispatch: &DeviceDispatch| dispatch.group_id.as_ref() == Some(&group.id);
        if group.external_id.is_none()
            || group.device_ids.len() < 2
            || !is_exact_match(&group.device_ids, &dispatches, is_targeted)
        {
            continue;
        }

        let members: Vec<DeviceDispatch> = group.device_ids.iter().filter_map(|id| dispatches.remove(id)).collect();
        let origins = origins(&members);
        let mut members = members.into_iter();
        let Some(first) = members.next() else { continue };

        let controller = first.controller;
        let property = Arc::new(first.properties);
        let devices = std::iter::once(first.device).chain(members.map(|member| member.device)).collect();
        commands.push((controller, Command::ControlGroup { group: group.clone(), devices, property }, origins));
    }

    let device_commands = dispatches.into_values().map(|dispatch| {
        let origins = origins(std::slice::from_ref(&dispatch));
        let command = Command::ControlDevice { device: dispatch.device, property: Arc::new(dispatch.properties) };
        (dispatch.controller, command, origins)
    });

    commands.extend(device_commands);
    commands
}

fn is_exact_match(
    device_ids: &BTreeSet<DeviceId>,
    dispatches: &HashMap<DeviceId, DeviceDispatch>,
    is_targeted: impl Fn(&DeviceDispatch) -> bool,
) -> bool {
    let Some(first) = device_ids.first().and_then(|id| dispatches.get(id)) else { return false };

    for device_id in device_ids {
        let Some(member) = dispatches.get(device_id) else { return false };
        if !is_targeted(member) {
            return false;
        }
        if member.device.controller_id != first.device.controller_id {
            return false;
        }
        if member.properties != first.properties {
            return false;
        }
    }
    true
}

fn origins(dispatches: &[DeviceDispatch]) -> Origins {
    dispatches
        .iter()
        .map(|dispatch| (dispatch.device.id.clone(), dispatch.flow_ids.clone().into_iter().collect()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attention::FlowRun;
    use crate::domain::property::{BooleanProperty, PropertyType};
    use crate::domain::{Color, Controller, FailureReason, Group, Owner, Zone};
    use crate::domain::{Number, Value};
    use crate::flow_engine::action::DeviceCommand;
    use crate::flow_engine::flow::{FlowLink, FlowNode, FlowNodeKind};
    use crate::test_support::{DeviceBuilder, resolved_property_command};
    use async_trait::async_trait;
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use std::any::Any;
    use std::collections::BTreeMap;
    use std::time::Duration;
    use tokio::sync::mpsc;

    const DEVICE_ID: &str = "device_id";
    const DEVICE2_ID: &str = "device2_id";

    fn create_report(device_id: &str, properties: HashMap<String, ResolvedPropertyCommand>) -> FlowExecutionReport {
        create_report_with_claim(device_id, None, properties)
    }

    fn create_report_with_claim(
        device_id: &str,
        claim: Option<ClaimMode>,
        properties: HashMap<String, ResolvedPropertyCommand>,
    ) -> FlowExecutionReport {
        create_report_with_command(device_id, DeviceCommand { group_id: None, claim, properties, ..Default::default() })
    }

    fn create_report_with_group(
        device_id: &str,
        group_id: &str,
        properties: HashMap<String, ResolvedPropertyCommand>,
    ) -> FlowExecutionReport {
        let device_command =
            DeviceCommand { group_id: Some(group_id.to_string()), claim: None, properties, ..Default::default() };
        create_report_with_command(device_id, device_command)
    }

    fn create_report_with_zone(
        device_id: &str,
        zone_id: &str,
        properties: HashMap<String, ResolvedPropertyCommand>,
    ) -> FlowExecutionReport {
        let device_command =
            DeviceCommand { zone_id: Some(zone_id.to_string()), claim: None, properties, ..Default::default() };
        create_report_with_command(device_id, device_command)
    }

    fn create_report_with_command(device_id: &str, device_command: DeviceCommand) -> FlowExecutionReport {
        let command_map: CommandMap = HashMap::from([(device_id.to_string(), device_command)]);

        let mut scope: HashMap<String, Box<dyn Any + Send + Sync>> = HashMap::new();
        scope.insert("command_map".to_string(), Box::new(command_map));

        FlowExecutionReport::new(scope, Duration::from_millis(1))
    }

    fn create_flow(id: &str) -> Arc<Flow> {
        let end_node = FlowNode::new("end_node".to_string(), vec![], FlowNodeKind::End);
        let start_node = FlowNode::new(
            "start_node".to_string(),
            vec![FlowLink::new(Arc::new(end_node), Value::None)],
            FlowNodeKind::Start,
        );

        Arc::new(Flow::new(id.to_string(), id.to_string(), None, None, Arc::new(start_node), HashMap::new()).unwrap())
    }

    fn device_command(properties: HashMap<String, ResolvedPropertyCommand>, flow_ids: &[&str]) -> DispatchCommand {
        let flow_ids = property_flow_ids(&properties, flow_ids);
        DispatchCommand { group_id: None, claim: None, properties, flow_ids, ..Default::default() }
    }

    // Every property is proposed by the same flows
    fn property_flow_ids(
        properties: &HashMap<String, ResolvedPropertyCommand>,
        flow_ids: &[&str],
    ) -> HashMap<PropertyId, Vec<FlowId>> {
        let flow_ids: Vec<FlowId> = flow_ids.iter().map(|id| id.to_string()).collect();
        properties.keys().map(|property_id| (property_id.clone(), flow_ids.clone())).collect()
    }

    fn flow_claim(mode: ClaimMode, flow_ids: &[&str]) -> Option<Claim> {
        let flow_ids = flow_ids.iter().map(|id| id.to_string()).collect();
        Some(Claim { mode, origin: ClaimOrigin::Flows(flow_ids) })
    }

    fn on_command() -> HashMap<String, ResolvedPropertyCommand> {
        HashMap::from([("on".to_string(), resolved_property_command(Value::Boolean(true)))])
    }

    #[test]
    fn merge_command_maps_single_proposal_returns_property() {
        let report = create_report(
            DEVICE_ID,
            HashMap::from([("property_id".to_string(), resolved_property_command(Value::Boolean(true)))]),
        );
        let flow = create_flow("flow");
        let result = merge_command_maps(vec![(flow, report)]);

        assert_eq!(
            result,
            HashMap::from([(
                DEVICE_ID.to_string(),
                device_command(
                    HashMap::from([("property_id".to_string(), resolved_property_command(Value::Boolean(true)))]),
                    &["flow"]
                )
            )])
        );
    }

    #[rstest]
    #[case::boolean(Value::Boolean(true))]
    #[case::number(Value::Number(Number::PositiveInt(1)))]
    #[case::color(Value::Color(Color::Hex("#000000".to_string())))]
    fn merge_command_maps_equal_absolute_proposals_deduplicate(#[case] value: Value) {
        let flow = create_flow("flow");
        let flow2 = create_flow("other_flow");
        let report = create_report(
            DEVICE_ID,
            HashMap::from([("property_id".to_string(), resolved_property_command(value.clone()))]),
        );
        let report2 = create_report(
            DEVICE_ID,
            HashMap::from([("property_id".to_string(), resolved_property_command(value.clone()))]),
        );

        let result = merge_command_maps(vec![(flow, report), (flow2, report2)]);
        assert_eq!(
            result,
            HashMap::from([(
                DEVICE_ID.to_string(),
                device_command(
                    HashMap::from([("property_id".to_string(), resolved_property_command(value))]),
                    &["flow", "other_flow"]
                )
            )])
        );
    }

    #[test]
    fn merge_command_maps_three_equal_absolute_proposals_deduplicate() {
        let flow = create_flow("flow");
        let flow2 = create_flow("other_flow");
        let flow3 = create_flow("third_flow");
        let report = create_report(
            DEVICE_ID,
            HashMap::from([("property_id".to_string(), resolved_property_command(Value::Boolean(true)))]),
        );
        let report2 = create_report(
            DEVICE_ID,
            HashMap::from([("property_id".to_string(), resolved_property_command(Value::Boolean(true)))]),
        );
        let report3 = create_report(
            DEVICE_ID,
            HashMap::from([("property_id".to_string(), resolved_property_command(Value::Boolean(true)))]),
        );

        let result = merge_command_maps(vec![(flow, report), (flow2, report2), (flow3, report3)]);
        assert_eq!(
            result,
            HashMap::from([(
                DEVICE_ID.to_string(),
                device_command(
                    HashMap::from([("property_id".to_string(), resolved_property_command(Value::Boolean(true)))]),
                    &["flow", "other_flow", "third_flow"]
                )
            )])
        );
    }

    #[test]
    fn merge_command_maps_different_absolute_proposals_skip_property() {
        let flow = create_flow("flow");
        let flow2 = create_flow("other_flow");
        let report = create_report(
            DEVICE_ID,
            HashMap::from([("property_id".to_string(), resolved_property_command(Value::Boolean(true)))]),
        );
        let report2 = create_report(
            DEVICE_ID,
            HashMap::from([("property_id".to_string(), resolved_property_command(Value::Boolean(false)))]),
        );

        let result = merge_command_maps(vec![(flow, report), (flow2, report2)]);
        assert_eq!(result, HashMap::new());
    }

    #[test]
    fn merge_command_maps_equal_proposals_with_equal_transitions_deduplicate() {
        let flow = create_flow("flow");
        let flow2 = create_flow("other_flow");
        let command =
            ResolvedPropertyCommand { value: Value::Boolean(false), transition: Some(Duration::from_secs(600)) };
        let report = create_report(DEVICE_ID, HashMap::from([("property_id".to_string(), command.clone())]));
        let report2 = create_report(DEVICE_ID, HashMap::from([("property_id".to_string(), command.clone())]));

        let result = merge_command_maps(vec![(flow, report), (flow2, report2)]);
        assert_eq!(
            result,
            HashMap::from([(
                DEVICE_ID.to_string(),
                device_command(HashMap::from([("property_id".to_string(), command)]), &["flow", "other_flow"])
            )])
        );
    }

    #[rstest]
    #[case::different_transitions(Some(Duration::from_secs(600)), Some(Duration::from_secs(60)))]
    #[case::transition_and_no_transition(Some(Duration::from_secs(600)), None)]
    fn merge_command_maps_equal_values_with_different_transitions_skip_property(
        #[case] transition: Option<Duration>,
        #[case] transition2: Option<Duration>,
    ) {
        let flow = create_flow("flow");
        let flow2 = create_flow("other_flow");
        let report = create_report(
            DEVICE_ID,
            HashMap::from([(
                "property_id".to_string(),
                ResolvedPropertyCommand { value: Value::Boolean(false), transition },
            )]),
        );
        let report2 = create_report(
            DEVICE_ID,
            HashMap::from([(
                "property_id".to_string(),
                ResolvedPropertyCommand { value: Value::Boolean(false), transition: transition2 },
            )]),
        );

        let result = merge_command_maps(vec![(flow, report), (flow2, report2)]);
        assert_eq!(result, HashMap::new());
    }

    #[test]
    fn merge_command_maps_conflicting_property_preserves_independent_property() {
        let flow = create_flow("flow");
        let flow2 = create_flow("other_flow");
        let report = create_report(
            DEVICE_ID,
            HashMap::from([("property_id".to_string(), resolved_property_command(Value::Boolean(true)))]),
        );
        let report2 = create_report(
            DEVICE_ID,
            HashMap::from([
                ("property_id".to_string(), resolved_property_command(Value::Boolean(false))),
                ("property2_id".to_string(), resolved_property_command(Value::Boolean(false))),
            ]),
        );

        let result = merge_command_maps(vec![(flow, report), (flow2, report2)]);
        assert_eq!(
            result,
            HashMap::from([(
                DEVICE_ID.to_string(),
                device_command(
                    HashMap::from([("property2_id".to_string(), resolved_property_command(Value::Boolean(false)))]),
                    &["other_flow"]
                )
            )])
        );
    }

    #[test]
    fn merge_command_maps_different_devices_separately() {
        let flow = create_flow("flow");
        let flow2 = create_flow("other_flow");
        let report = create_report(
            DEVICE_ID,
            HashMap::from([(
                "property_id".to_string(),
                resolved_property_command(Value::Number(Number::PositiveInt(42))),
            )]),
        );
        let report2 = create_report(
            DEVICE2_ID,
            HashMap::from([(
                "property_id".to_string(),
                resolved_property_command(Value::Number(Number::PositiveInt(42))),
            )]),
        );

        let result = merge_command_maps(vec![(flow, report), (flow2, report2)]);
        assert_eq!(
            result,
            HashMap::from([
                (
                    DEVICE_ID.to_string(),
                    device_command(
                        HashMap::from([(
                            "property_id".to_string(),
                            resolved_property_command(Value::Number(Number::PositiveInt(42)))
                        )]),
                        &["flow"]
                    )
                ),
                (
                    DEVICE2_ID.to_string(),
                    device_command(
                        HashMap::from([(
                            "property_id".to_string(),
                            resolved_property_command(Value::Number(Number::PositiveInt(42)))
                        )]),
                        &["other_flow"]
                    )
                ),
            ])
        );
    }

    #[rstest]
    #[case::claim(ClaimMode::Claim)]
    #[case::release(ClaimMode::Release)]
    fn merge_command_maps_single_claim_is_kept(#[case] claim: ClaimMode) {
        let report = create_report_with_claim(DEVICE_ID, Some(claim), on_command());

        let result = merge_command_maps(vec![(create_flow("flow"), report)]);

        assert_eq!(
            result,
            HashMap::from([(
                DEVICE_ID.to_string(),
                DispatchCommand {
                    group_id: None,
                    claim: flow_claim(claim, &["flow"]),
                    properties: on_command(),
                    flow_ids: property_flow_ids(&on_command(), &["flow"]),
                    ..Default::default()
                }
            )])
        );
    }

    #[test]
    fn merge_command_maps_claim_without_properties_is_kept() {
        let report = create_report_with_claim(DEVICE_ID, Some(ClaimMode::Release), HashMap::new());

        let result = merge_command_maps(vec![(create_flow("flow"), report)]);

        assert_eq!(
            result,
            HashMap::from([(
                DEVICE_ID.to_string(),
                DispatchCommand {
                    group_id: None,
                    claim: flow_claim(ClaimMode::Release, &["flow"]),
                    properties: HashMap::new(),
                    ..Default::default()
                }
            )])
        );
    }

    #[test]
    fn merge_command_maps_equal_claims_deduplicate_and_keep_the_sorted_origins() {
        let report = create_report_with_claim(DEVICE_ID, Some(ClaimMode::Claim), on_command());
        let report2 = create_report_with_claim(DEVICE_ID, Some(ClaimMode::Claim), on_command());

        let result = merge_command_maps(vec![(create_flow("other_flow"), report), (create_flow("flow"), report2)]);

        assert_eq!(
            result,
            HashMap::from([(
                DEVICE_ID.to_string(),
                DispatchCommand {
                    group_id: None,
                    claim: flow_claim(ClaimMode::Claim, &["flow", "other_flow"]),
                    properties: on_command(),
                    flow_ids: property_flow_ids(&on_command(), &["flow", "other_flow"]),
                    ..Default::default()
                }
            )])
        );
    }

    #[test]
    fn merge_command_maps_a_flow_without_claim_does_not_conflict_with_a_claim() {
        let report = create_report_with_claim(DEVICE_ID, Some(ClaimMode::Claim), on_command());
        let report2 = create_report(DEVICE_ID, on_command());

        let result = merge_command_maps(vec![(create_flow("flow"), report), (create_flow("other_flow"), report2)]);

        assert_eq!(
            result,
            HashMap::from([(
                DEVICE_ID.to_string(),
                DispatchCommand {
                    group_id: None,
                    claim: flow_claim(ClaimMode::Claim, &["flow"]),
                    properties: on_command(),
                    flow_ids: property_flow_ids(&on_command(), &["flow", "other_flow"]),
                    ..Default::default()
                }
            )])
        );
    }

    #[test]
    fn merge_command_maps_conflicting_claims_reset_the_claim_and_keep_the_properties() {
        let report = create_report_with_claim(DEVICE_ID, Some(ClaimMode::Claim), on_command());
        let report2 = create_report_with_claim(DEVICE_ID, Some(ClaimMode::Release), on_command());

        let result = merge_command_maps(vec![(create_flow("flow"), report), (create_flow("other_flow"), report2)]);

        assert_eq!(
            result,
            HashMap::from([(DEVICE_ID.to_string(), device_command(on_command(), &["flow", "other_flow"]))])
        );
    }

    #[test]
    fn merge_command_maps_conflicting_claims_without_properties_skip_the_device() {
        let report = create_report_with_claim(DEVICE_ID, Some(ClaimMode::Claim), HashMap::new());
        let report2 = create_report_with_claim(DEVICE_ID, Some(ClaimMode::Release), HashMap::new());

        let result = merge_command_maps(vec![(create_flow("flow"), report), (create_flow("other_flow"), report2)]);

        assert_eq!(result, HashMap::new());
    }

    #[test]
    fn merge_command_maps_claims_of_different_devices_are_merged_separately() {
        let report = create_report_with_claim(DEVICE_ID, Some(ClaimMode::Claim), HashMap::new());
        let report2 = create_report_with_claim(DEVICE2_ID, Some(ClaimMode::Release), HashMap::new());

        let result = merge_command_maps(vec![(create_flow("flow"), report), (create_flow("other_flow"), report2)]);

        assert_eq!(
            result,
            HashMap::from([
                (
                    DEVICE_ID.to_string(),
                    DispatchCommand {
                        group_id: None,
                        claim: flow_claim(ClaimMode::Claim, &["flow"]),
                        properties: HashMap::new(),
                        ..Default::default()
                    }
                ),
                (
                    DEVICE2_ID.to_string(),
                    DispatchCommand {
                        group_id: None,
                        claim: flow_claim(ClaimMode::Release, &["other_flow"]),
                        properties: HashMap::new(),
                        ..Default::default()
                    }
                ),
            ])
        );
    }

    fn group_command(
        group_id: &str,
        properties: HashMap<String, ResolvedPropertyCommand>,
        flow_ids: &[&str],
    ) -> DispatchCommand {
        DispatchCommand { group_id: Some(group_id.to_string()), ..device_command(properties, flow_ids) }
    }

    fn zone_command(
        zone_id: &str,
        properties: HashMap<String, ResolvedPropertyCommand>,
        flow_ids: &[&str],
    ) -> DispatchCommand {
        DispatchCommand { zone_id: Some(zone_id.to_string()), ..device_command(properties, flow_ids) }
    }

    #[test]
    fn merge_command_maps_keeps_the_group() {
        let report = create_report_with_group(DEVICE_ID, "room", on_command());

        let result = merge_command_maps(vec![(create_flow("flow"), report)]);

        assert_eq!(result, HashMap::from([(DEVICE_ID.to_string(), group_command("room", on_command(), &["flow"]))]));
    }

    #[test]
    fn merge_command_maps_equal_groups_deduplicate() {
        let report = create_report_with_group(DEVICE_ID, "room", on_command());
        let report2 = create_report_with_group(DEVICE_ID, "room", on_command());

        let result = merge_command_maps(vec![(create_flow("flow"), report), (create_flow("other_flow"), report2)]);

        assert_eq!(
            result,
            HashMap::from([(DEVICE_ID.to_string(), group_command("room", on_command(), &["flow", "other_flow"]))])
        );
    }

    #[test]
    fn merge_command_maps_a_flow_without_group_does_not_conflict_with_a_group() {
        let report = create_report_with_group(DEVICE_ID, "room", on_command());
        let report2 = create_report(DEVICE_ID, on_command());

        let result = merge_command_maps(vec![(create_flow("flow"), report), (create_flow("other_flow"), report2)]);

        assert_eq!(
            result,
            HashMap::from([(DEVICE_ID.to_string(), group_command("room", on_command(), &["flow", "other_flow"]))])
        );
    }

    #[test]
    fn merge_command_maps_conflicting_groups_reset_the_group_and_keep_the_properties() {
        let report = create_report_with_group(DEVICE_ID, "room", on_command());
        let report2 = create_report_with_group(DEVICE_ID, "zone", on_command());

        let result = merge_command_maps(vec![(create_flow("flow"), report), (create_flow("other_flow"), report2)]);

        assert_eq!(
            result,
            HashMap::from([(DEVICE_ID.to_string(), device_command(on_command(), &["flow", "other_flow"]))])
        );
    }

    #[test]
    fn merge_command_maps_keeps_the_zone() {
        let report = create_report_with_zone(DEVICE_ID, "downstairs", on_command());

        let result = merge_command_maps(vec![(create_flow("flow"), report)]);

        assert_eq!(
            result,
            HashMap::from([(DEVICE_ID.to_string(), zone_command("downstairs", on_command(), &["flow"]))])
        );
    }

    #[test]
    fn merge_command_maps_equal_zones_deduplicate() {
        let report = create_report_with_zone(DEVICE_ID, "downstairs", on_command());
        let report2 = create_report_with_zone(DEVICE_ID, "downstairs", on_command());

        let result = merge_command_maps(vec![(create_flow("flow"), report), (create_flow("other_flow"), report2)]);

        assert_eq!(
            result,
            HashMap::from([(DEVICE_ID.to_string(), zone_command("downstairs", on_command(), &["flow", "other_flow"]))])
        );
    }

    #[test]
    fn merge_command_maps_a_flow_without_zone_does_not_conflict_with_a_zone() {
        let report = create_report_with_zone(DEVICE_ID, "downstairs", on_command());
        let report2 = create_report(DEVICE_ID, on_command());

        let result = merge_command_maps(vec![(create_flow("flow"), report), (create_flow("other_flow"), report2)]);

        assert_eq!(
            result,
            HashMap::from([(DEVICE_ID.to_string(), zone_command("downstairs", on_command(), &["flow", "other_flow"]))])
        );
    }

    #[test]
    fn merge_command_maps_conflicting_zones_reset_the_zone_and_keep_the_properties() {
        let report = create_report_with_zone(DEVICE_ID, "downstairs", on_command());
        let report2 = create_report_with_zone(DEVICE_ID, "upstairs", on_command());

        let result = merge_command_maps(vec![(create_flow("flow"), report), (create_flow("other_flow"), report2)]);

        assert_eq!(
            result,
            HashMap::from([(DEVICE_ID.to_string(), device_command(on_command(), &["flow", "other_flow"]))])
        );
    }

    #[test]
    fn merge_command_maps_keeps_a_zone_and_a_group_of_different_flows() {
        let report = create_report_with_zone(DEVICE_ID, "downstairs", on_command());
        let report2 = create_report_with_group(DEVICE_ID, "room", on_command());

        let result = merge_command_maps(vec![(create_flow("flow"), report), (create_flow("other_flow"), report2)]);

        let expected = DispatchCommand {
            zone_id: Some("downstairs".to_string()),
            group_id: Some("room".to_string()),
            properties: on_command(),
            flow_ids: property_flow_ids(&on_command(), &["flow", "other_flow"]),
            ..Default::default()
        };
        assert_eq!(result, HashMap::from([(DEVICE_ID.to_string(), expected)]));
    }

    #[test]
    fn merge_command_maps_empty_map() {
        let result = merge_command_maps(vec![]);
        assert_eq!(result, HashMap::new());
    }

    fn reporter() -> (FlowRunReporter, mpsc::Receiver<FlowRun>) {
        let (tx, rx) = mpsc::channel(4);
        (FlowRunReporter::new(tx), rx)
    }

    #[test]
    fn report_run_reports_a_success_and_returns_the_report() {
        let (reporter, mut rx) = reporter();
        let (event_log, mut event_log_rx) = mpsc::channel(4);

        let result = report_run(
            &reporter,
            &event_log,
            &FlowTrigger::Schedule,
            create_flow("flow"),
            Ok(FlowExecutionReport::empty()),
        );

        assert_eq!(result.unwrap().0.id(), "flow");
        assert!(matches!(rx.try_recv().unwrap(), FlowRun::Succeeded { flow_id } if flow_id == "flow"));
        assert!(event_log_rx.try_recv().is_err());
    }

    #[test]
    fn report_run_reports_a_failure_and_returns_nothing() {
        let (reporter, mut rx) = reporter();
        let (event_log, _event_log_rx) = mpsc::channel(4);
        let error = FlowEngineError::MissingProvidedStartNode("node".to_string());

        let result = report_run(&reporter, &event_log, &FlowTrigger::Schedule, create_flow("flow"), Err(error));

        assert!(result.is_none());
        assert!(matches!(
            rx.try_recv().unwrap(),
            FlowRun::Failed { flow_id, error: FlowEngineError::MissingProvidedStartNode(node) }
                if flow_id == "flow" && node == "node"
        ));
    }

    #[test]
    fn report_run_sends_a_failure_with_its_trigger_to_the_event_log() {
        let (reporter, _rx) = reporter();
        let (event_log, mut event_log_rx) = mpsc::channel(4);
        let trigger = FlowTrigger::Wake { node_id: "sleep".to_string() };
        let error = FlowEngineError::MissingProvidedStartNode("node".to_string());
        let detail = error.to_string();

        report_run(&reporter, &event_log, &trigger, create_flow("flow"), Err(error));

        let Ok(EventLogMessage::FlowFailed { flow_id, trigger: sent_trigger, detail: sent_detail, .. }) =
            event_log_rx.try_recv()
        else {
            panic!("expected a failed flow")
        };
        assert_eq!((flow_id.as_str(), sent_trigger, sent_detail), ("flow", trigger, detail));
    }

    #[test]
    fn filter_flow_editable_properties_keeps_a_writable_property() {
        let device = DeviceBuilder::new(DEVICE_ID)
            .with_properties(vec![Box::new(BooleanProperty::new(
                "on".to_string(),
                PropertyType::On,
                false,
                None,
                false,
            ))])
            .build();

        let properties = HashMap::from([("on".to_string(), resolved_property_command(Value::Boolean(true)))]);

        let result = filter_flow_editable_properties(&device, properties);

        assert_eq!(result, HashMap::from([("on".to_string(), resolved_property_command(Value::Boolean(true)))]));
    }

    #[test]
    fn filter_flow_editable_properties_drops_a_readonly_property() {
        let device = DeviceBuilder::new(DEVICE_ID)
            .with_properties(vec![Box::new(BooleanProperty::new(
                "on".to_string(),
                PropertyType::On,
                true,
                None,
                false,
            ))])
            .build();

        let properties = HashMap::from([("on".to_string(), resolved_property_command(Value::Boolean(true)))]);

        let result = filter_flow_editable_properties(&device, properties);

        assert_eq!(result, HashMap::new());
    }

    #[test]
    fn filter_flow_editable_properties_drops_an_unknown_property() {
        let device = DeviceBuilder::new(DEVICE_ID)
            .with_properties(vec![Box::new(BooleanProperty::new(
                "on".to_string(),
                PropertyType::On,
                true,
                None,
                false,
            ))])
            .build();

        let properties =
            HashMap::from([("does_not_exist".to_string(), resolved_property_command(Value::Boolean(true)))]);

        let result = filter_flow_editable_properties(&device, properties);

        assert_eq!(result, HashMap::new());
    }

    #[test]
    fn filter_flow_editable_properties_keeps_only_the_writable_properties_in_a_mixed_map() {
        let device = DeviceBuilder::new(DEVICE_ID)
            .with_properties(vec![
                Box::new(BooleanProperty::new("on".to_string(), PropertyType::On, false, None, false)),
                Box::new(BooleanProperty::new("brightness".to_string(), PropertyType::Brightness, true, None, false)),
            ])
            .build();
        let properties = HashMap::from([
            ("on".to_string(), resolved_property_command(Value::Boolean(true))),
            ("brightness".to_string(), resolved_property_command(Value::Boolean(true))),
        ]);

        let result = filter_flow_editable_properties(&device, properties);

        assert_eq!(result, HashMap::from([("on".to_string(), resolved_property_command(Value::Boolean(true)))]));
    }

    // The controller registry is global, so these tests use controller ids that no other test uses
    const STUB_CONTROLLER_ID: &str = "authorize_dispatches_stub";

    fn controlled_device(device_id: &str, controller_id: Option<&'static str>) -> Device {
        controller_registry::register_controller(STUB_CONTROLLER_ID, Arc::new(StubController));

        let on = BooleanProperty::new("on".to_string(), PropertyType::On, false, None, false);
        let mut device = DeviceBuilder::new(device_id).with_properties(vec![Box::new(on)]).build();
        device.controller_id = controller_id;
        device
    }

    fn snapshot_with_device(device: Device) -> StoreSnapshot {
        let devices = HashMap::from([(device.id.clone(), Arc::new(device))]);
        StoreSnapshot { devices: Arc::new(devices), ..Default::default() }
    }

    #[test]
    fn authorize_dispatches_keeps_the_group_device_controller_and_properties() {
        let device_id = "authorize_device";
        let snapshot = snapshot_with_device(controlled_device(device_id, Some(STUB_CONTROLLER_ID)));
        let dispatch_map = HashMap::from([(device_id.to_string(), group_command("room", on_command(), &["flow"]))]);

        let dispatches = authorize_dispatches(&ClaimRegistry::default(), &snapshot, dispatch_map);

        assert_eq!(dispatches.len(), 1);
        let dispatch = &dispatches[device_id];
        assert_eq!(dispatch.group_id.as_deref(), Some("room"));
        assert_eq!(dispatch.device.id, device_id);
        assert_eq!(dispatch.controller.id(), STUB_CONTROLLER_ID);
        assert_eq!(dispatch.properties, on_command());
        assert_eq!(dispatch.flow_ids, property_flow_ids(&on_command(), &["flow"]));
    }

    #[test]
    fn authorize_dispatches_drops_the_flow_ids_of_skipped_properties() {
        let device = controlled_device("authorize_partially_writable_device", Some(STUB_CONTROLLER_ID));
        let mut properties = on_command();
        properties.insert("unknown".to_string(), resolved_property_command(Value::Boolean(true)));
        let dispatch_map = HashMap::from([(device.id.clone(), device_command(properties, &["flow"]))]);

        let dispatches = authorize_dispatches(&ClaimRegistry::default(), &snapshot_with_device(device), dispatch_map);

        let dispatch = &dispatches["authorize_partially_writable_device"];
        assert_eq!(dispatch.flow_ids, property_flow_ids(&on_command(), &["flow"]));
    }

    #[test]
    fn authorize_dispatches_skips_an_unknown_device() {
        let dispatch_map =
            HashMap::from([("authorize_unknown_device".to_string(), device_command(on_command(), &["flow"]))]);

        let dispatches = authorize_dispatches(&ClaimRegistry::default(), &StoreSnapshot::default(), dispatch_map);

        assert!(dispatches.is_empty());
    }

    #[test]
    fn authorize_dispatches_skips_a_claimed_device_without_a_claim() {
        let device = controlled_device("authorize_claimed_device", Some(STUB_CONTROLLER_ID));
        let claim_registry = ClaimRegistry::default();
        claim_registry.claim(&device, ClaimOrigin::External).unwrap();
        let dispatch_map = HashMap::from([(device.id.clone(), device_command(on_command(), &["flow"]))]);

        let dispatches = authorize_dispatches(&claim_registry, &snapshot_with_device(device), dispatch_map);

        assert!(dispatches.is_empty());
    }

    #[test]
    fn authorize_dispatches_dispatches_a_claimed_device_when_the_flow_claims_it() {
        let device = controlled_device("authorize_reclaimed_device", Some(STUB_CONTROLLER_ID));
        let claim_registry = ClaimRegistry::default();
        claim_registry.claim(&device, ClaimOrigin::External).unwrap();
        let dispatch_command = DispatchCommand {
            group_id: None,
            claim: flow_claim(ClaimMode::Claim, &["flow"]),
            properties: on_command(),
            ..Default::default()
        };
        let dispatch_map = HashMap::from([(device.id.clone(), dispatch_command)]);

        let dispatches = authorize_dispatches(&claim_registry, &snapshot_with_device(device), dispatch_map);

        assert!(dispatches.contains_key("authorize_reclaimed_device"));
    }

    #[test]
    fn authorize_dispatches_skips_an_unclaimable_device_with_a_claim() {
        let mut device = controlled_device("authorize_unclaimable_device", Some(STUB_CONTROLLER_ID));
        device.claimable = false;
        let dispatch_command = DispatchCommand {
            group_id: None,
            claim: flow_claim(ClaimMode::Claim, &["flow"]),
            properties: on_command(),
            ..Default::default()
        };
        let dispatch_map = HashMap::from([(device.id.clone(), dispatch_command)]);

        let dispatches = authorize_dispatches(&ClaimRegistry::default(), &snapshot_with_device(device), dispatch_map);

        assert!(dispatches.is_empty());
    }

    #[test]
    fn authorize_dispatches_skips_a_device_without_writable_properties() {
        let device = controlled_device("authorize_readonly_device", Some(STUB_CONTROLLER_ID));
        let properties = HashMap::from([("unknown".to_string(), resolved_property_command(Value::Boolean(true)))]);
        let dispatch_map = HashMap::from([(device.id.clone(), device_command(properties, &["flow"]))]);

        let dispatches = authorize_dispatches(&ClaimRegistry::default(), &snapshot_with_device(device), dispatch_map);

        assert!(dispatches.is_empty());
    }

    #[rstest]
    #[case::no_controller(None)]
    #[case::unregistered_controller(Some("unregistered"))]
    fn authorize_dispatches_skips_a_device_without_a_registered_controller(
        #[case] controller_id: Option<&'static str>,
    ) {
        let device = controlled_device("authorize_uncontrolled_device", controller_id);
        let dispatch_map = HashMap::from([(device.id.clone(), device_command(on_command(), &["flow"]))]);

        let dispatches = authorize_dispatches(&ClaimRegistry::default(), &snapshot_with_device(device), dispatch_map);

        assert!(dispatches.is_empty());
    }

    const FAILING_CONTROLLER_ID: &str = "dispatch_commands_failing";

    #[derive(Debug)]
    struct FailingController;

    #[async_trait]
    impl Controller for FailingController {
        async fn execute(&self, _dispatch_id: DispatchId, command: Command) -> Result<(), Vec<CommandFailure>> {
            let Command::ControlDevice { device, .. } = command else { return Ok(()) };
            Err(vec![CommandFailure {
                device_id: device.id.clone(),
                reason: FailureReason::Unreachable,
                detail: "timed out".to_string(),
            }])
        }
    }

    #[tokio::test]
    async fn dispatch_commands_sends_the_failed_commands_with_their_dispatch_to_the_event_log() {
        controller_registry::register_controller(FAILING_CONTROLLER_ID, Arc::new(FailingController));
        let device = controlled_device("dispatch_failing_device", Some(FAILING_CONTROLLER_ID));
        let dispatch_map = HashMap::from([(device.id.clone(), device_command(on_command(), &["flow"]))]);
        let (event_log, mut rx) = mpsc::channel(8);

        dispatch_commands(&snapshot_with_device(device), dispatch_map, &ClaimRegistry::default(), &event_log).await;

        let Ok(EventLogMessage::Dispatched { id, .. }) = rx.try_recv() else { panic!("expected a dispatch") };
        let Ok(EventLogMessage::CommandFailed { dispatch_id, integration, device_id, reason, detail, .. }) =
            rx.try_recv()
        else {
            panic!("expected a failed command")
        };
        assert_eq!(
            (dispatch_id, integration, device_id.as_str(), reason, detail.as_str()),
            (id, FAILING_CONTROLLER_ID, "dispatch_failing_device", FailureReason::Unreachable, "timed out")
        );
        assert!(rx.try_recv().is_err());
    }

    #[derive(Debug)]
    struct StubController;

    #[async_trait]
    impl Controller for StubController {
        async fn execute(&self, _dispatch_id: DispatchId, _command: Command) -> Result<(), Vec<CommandFailure>> {
            Ok(())
        }
    }

    fn dispatch_for(
        device_id: &str,
        group_id: Option<&str>,
        controller_id: &'static str,
        properties: HashMap<String, ResolvedPropertyCommand>,
    ) -> (DeviceId, DeviceDispatch) {
        let mut device = DeviceBuilder::new(device_id).build();
        device.controller_id = Some(controller_id);

        let flow_ids = property_flow_ids(&properties, &["flow"]);
        let dispatch = DeviceDispatch {
            zone_id: None,
            group_id: group_id.map(str::to_string),
            device: Arc::new(device),
            controller: Arc::new(RegisteredController::new(controller_id, Arc::new(StubController))),
            properties,
            flow_ids,
        };
        (device_id.to_string(), dispatch)
    }

    fn dispatch_for_zone(
        device_id: &str,
        zone_id: Option<&str>,
        controller_id: &'static str,
        properties: HashMap<String, ResolvedPropertyCommand>,
    ) -> (DeviceId, DeviceDispatch) {
        let (device_id, mut dispatch) = dispatch_for(device_id, None, controller_id, properties);
        dispatch.zone_id = zone_id.map(str::to_string);
        (device_id, dispatch)
    }

    // A device that a flow controlled through the zone 'downstairs'
    fn downstairs_dispatch(device_id: &str) -> (DeviceId, DeviceDispatch) {
        dispatch_for_zone(device_id, Some("downstairs"), "hue", on_command())
    }

    // A device that a flow controlled through the group 'room'
    fn room_dispatch(device_id: &str) -> (DeviceId, DeviceDispatch) {
        dispatch_for(device_id, Some("room"), "hue", on_command())
    }

    // A device that a flow controlled directly
    fn device_dispatch(device_id: &str) -> (DeviceId, DeviceDispatch) {
        dispatch_for(device_id, None, "hue", on_command())
    }

    fn group(id: &str, device_ids: &[&str], external_id: Option<&str>) -> Group {
        Group {
            id: id.to_string(),
            name: id.to_string(),
            device_ids: device_ids.iter().map(|id| id.to_string()).collect(),
            revision: 0,
            owner: Owner::Integration("hue"),
            external_id: external_id.map(str::to_string),
        }
    }

    fn snapshot_with_groups(groups: Vec<Group>) -> StoreSnapshot {
        let groups = groups.into_iter().map(|group| (group.id.clone(), Arc::new(group))).collect();
        StoreSnapshot { groups: Arc::new(groups), ..Default::default() }
    }

    fn snapshot_with_group(device_ids: &[&str]) -> StoreSnapshot {
        snapshot_with_groups(vec![group("room", device_ids, Some("grouped-light"))])
    }

    fn zone(id: &str, device_ids: &[&str], group_ids: &[&str], external_id: Option<&str>) -> Zone {
        Zone {
            id: id.to_string(),
            name: id.to_string(),
            group_ids: group_ids.iter().map(|id| id.to_string()).collect(),
            device_ids: device_ids.iter().map(|id| id.to_string()).collect(),
            revision: 0,
            owner: Owner::Hearth,
            external_id: external_id.map(str::to_string),
        }
    }

    fn snapshot_with_zones(zones: Vec<Zone>) -> StoreSnapshot {
        let zones = zones.into_iter().map(|zone| (zone.id.clone(), Arc::new(zone))).collect();
        StoreSnapshot { zones: Arc::new(zones), ..Default::default() }
    }

    fn snapshot_with_zone(device_ids: &[&str]) -> StoreSnapshot {
        snapshot_with_zones(vec![zone("downstairs", device_ids, &[], Some("zone-grouped-light"))])
    }

    // The flow 'flow' switched on every device
    fn on_origins(device_ids: &[&str]) -> Origins {
        let flow_ids = BTreeMap::from([("on".to_string(), vec!["flow".to_string()])]);
        device_ids.iter().map(|device_id| (device_id.to_string(), flow_ids.clone())).collect()
    }

    // The order of the commands is not defined, so they are described and sorted
    fn describe_commands(commands: &[(Arc<RegisteredController>, Command, Origins)]) -> Vec<String> {
        let describe_devices =
            |devices: &[Arc<Device>]| devices.iter().map(|device| device.id.as_str()).collect::<Vec<_>>().join(", ");
        let mut descriptions: Vec<String> = commands
            .iter()
            .map(|(_, command, _)| match command {
                Command::ControlDevice { device, .. } => format!("device {}", device.id),
                Command::ControlGroup { group, devices, .. } => {
                    format!("group {}: {}", group.id, describe_devices(devices))
                }
                Command::ControlZone { zone, devices, .. } => {
                    format!("zone {}: {}", zone.id, describe_devices(devices))
                }
            })
            .collect();
        descriptions.sort();
        descriptions
    }

    #[test]
    fn controller_commands_sends_a_group_command_when_every_member_has_the_same_properties() {
        let snapshot = snapshot_with_group(&[DEVICE_ID, DEVICE2_ID]);
        let dispatches = HashMap::from([room_dispatch(DEVICE_ID), room_dispatch(DEVICE2_ID)]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["group room: device2_id, device_id"]);
        let (controller, Command::ControlGroup { group, property, .. }, origins) = &commands[0] else {
            panic!("expected a group command");
        };
        assert_eq!(controller.id(), "hue");
        assert_eq!(group.external_id.as_deref(), Some("grouped-light"));
        assert_eq!(**property, on_command());
        assert_eq!(*origins, on_origins(&[DEVICE_ID, DEVICE2_ID]));
    }

    #[test]
    fn controller_commands_sends_device_commands_for_an_exact_match_that_no_flow_controlled_as_a_group() {
        let dispatches = HashMap::from([device_dispatch(DEVICE_ID), device_dispatch(DEVICE2_ID)]);

        let commands = controller_commands(&snapshot_with_group(&[DEVICE_ID, DEVICE2_ID]), dispatches);

        assert_eq!(describe_commands(&commands), ["device device2_id", "device device_id"]);
    }

    #[test]
    fn controller_commands_sends_the_origins_of_a_device_command() {
        let dispatches = HashMap::from([device_dispatch(DEVICE_ID)]);

        let commands = controller_commands(&StoreSnapshot::default(), dispatches);

        let (_, Command::ControlDevice { .. }, origins) = &commands[0] else {
            panic!("expected a device command");
        };
        assert_eq!(*origins, on_origins(&[DEVICE_ID]));
    }

    #[test]
    fn controller_commands_sends_nothing_without_dispatches() {
        let commands = controller_commands(&snapshot_with_group(&[DEVICE_ID, DEVICE2_ID]), HashMap::new());

        assert!(commands.is_empty());
    }

    #[test]
    fn controller_commands_sends_device_commands_when_a_member_is_not_dispatched() {
        // A member that is claimed, or has nothing left to write after filtering, is not dispatched
        let snapshot = snapshot_with_group(&[DEVICE_ID, DEVICE2_ID]);
        let dispatches = HashMap::from([room_dispatch(DEVICE_ID)]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["device device_id"]);
    }

    #[rstest]
    #[case::different_value(HashMap::from([("on".to_string(), resolved_property_command(Value::Boolean(false)))]))]
    #[case::different_property(HashMap::from([("brightness".to_string(), resolved_property_command(Value::Number(Number::PositiveInt(50))))]))]
    #[case::additional_property(HashMap::from([
        ("on".to_string(), resolved_property_command(Value::Boolean(true))),
        ("brightness".to_string(), resolved_property_command(Value::Number(Number::PositiveInt(50)))),
    ]))]
    #[case::different_transition(HashMap::from([(
        "on".to_string(),
        ResolvedPropertyCommand { value: Value::Boolean(true), transition: Some(Duration::from_secs(10)) }
    )]))]
    fn controller_commands_sends_device_commands_when_the_members_have_different_properties(
        #[case] other_properties: HashMap<String, ResolvedPropertyCommand>,
    ) {
        let snapshot = snapshot_with_group(&[DEVICE_ID, DEVICE2_ID]);
        let dispatches =
            HashMap::from([room_dispatch(DEVICE_ID), dispatch_for(DEVICE2_ID, Some("room"), "hue", other_properties)]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["device device2_id", "device device_id"]);
    }

    #[test]
    fn controller_commands_sends_device_commands_when_the_members_have_different_controllers() {
        let snapshot = snapshot_with_group(&[DEVICE_ID, DEVICE2_ID]);
        let dispatches =
            HashMap::from([room_dispatch(DEVICE_ID), dispatch_for(DEVICE2_ID, Some("room"), "other", on_command())]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["device device2_id", "device device_id"]);
    }

    #[test]
    fn controller_commands_sends_device_commands_for_a_group_without_an_external_id() {
        let snapshot = snapshot_with_groups(vec![group("room", &[DEVICE_ID, DEVICE2_ID], None)]);
        let dispatches = HashMap::from([room_dispatch(DEVICE_ID), room_dispatch(DEVICE2_ID)]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["device device2_id", "device device_id"]);
    }

    #[test]
    fn controller_commands_sends_a_device_command_for_a_group_with_a_single_device() {
        let snapshot = snapshot_with_group(&[DEVICE_ID]);
        let dispatches = HashMap::from([room_dispatch(DEVICE_ID)]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["device device_id"]);
    }

    #[test]
    fn controller_commands_sends_a_device_command_for_a_device_outside_the_group() {
        let snapshot = snapshot_with_group(&[DEVICE_ID, DEVICE2_ID]);
        let dispatches =
            HashMap::from([room_dispatch(DEVICE_ID), room_dispatch(DEVICE2_ID), device_dispatch("device3_id")]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["device device3_id", "group room: device2_id, device_id"]);
    }

    #[test]
    fn controller_commands_sends_a_device_command_for_a_group_that_refers_to_an_unknown_device() {
        let snapshot = snapshot_with_group(&[DEVICE_ID, "ghost"]);
        let dispatches = HashMap::from([room_dispatch(DEVICE_ID)]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["device device_id"]);
    }

    // DEVICE2_ID is the first member of the group, so this also covers the first member
    #[rstest]
    #[case::untagged(None)]
    #[case::tagged_with_another_group(Some("zone"))]
    fn controller_commands_sends_device_commands_when_a_member_is_not_controlled_through_the_group(
        #[case] group_id: Option<&str>,
    ) {
        let snapshot = snapshot_with_group(&[DEVICE_ID, DEVICE2_ID]);
        let dispatches =
            HashMap::from([room_dispatch(DEVICE_ID), dispatch_for(DEVICE2_ID, group_id, "hue", on_command())]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["device device2_id", "device device_id"]);
    }

    #[test]
    fn controller_commands_sends_device_commands_for_an_unknown_group() {
        let dispatches = HashMap::from([room_dispatch(DEVICE_ID), room_dispatch(DEVICE2_ID)]);

        let commands = controller_commands(&StoreSnapshot::default(), dispatches);

        assert_eq!(describe_commands(&commands), ["device device2_id", "device device_id"]);
    }

    #[test]
    fn controller_commands_sends_a_group_command_per_controlled_group() {
        let snapshot = snapshot_with_groups(vec![
            group("room", &[DEVICE_ID, DEVICE2_ID], Some("grouped-light")),
            group("zone", &["device3_id", "device4_id"], Some("grouped-light-2")),
        ]);
        let zone_dispatch = |device_id| dispatch_for(device_id, Some("zone"), "hue", on_command());
        let dispatches = HashMap::from([
            room_dispatch(DEVICE_ID),
            room_dispatch(DEVICE2_ID),
            zone_dispatch("device3_id"),
            zone_dispatch("device4_id"),
        ]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(
            describe_commands(&commands),
            ["group room: device2_id, device_id", "group zone: device3_id, device4_id"]
        );
    }

    #[test]
    fn controller_commands_uses_the_controlled_group_of_overlapping_groups() {
        // Both groups match exactly, but the flow only controlled the zone
        let snapshot = snapshot_with_groups(vec![
            group("room", &[DEVICE_ID, DEVICE2_ID], Some("grouped-light")),
            group("zone", &[DEVICE_ID, DEVICE2_ID], Some("grouped-light-2")),
        ]);
        let zone_dispatch = |device_id| dispatch_for(device_id, Some("zone"), "hue", on_command());
        let dispatches = HashMap::from([zone_dispatch(DEVICE_ID), zone_dispatch(DEVICE2_ID)]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["group zone: device2_id, device_id"]);
    }

    fn snapshot_with_zone_and_group(zone_device_ids: &[&str], group_device_ids: &[&str]) -> StoreSnapshot {
        StoreSnapshot {
            groups: snapshot_with_group(group_device_ids).groups,
            zones: snapshot_with_zones(vec![zone(
                "downstairs",
                zone_device_ids,
                &["room"],
                Some("zone-grouped-light"),
            )])
            .zones,
            ..Default::default()
        }
    }

    #[test]
    fn controller_commands_sends_a_zone_command_when_every_member_has_the_same_properties() {
        let snapshot = snapshot_with_zone(&[DEVICE_ID, DEVICE2_ID]);
        let dispatches = HashMap::from([downstairs_dispatch(DEVICE_ID), downstairs_dispatch(DEVICE2_ID)]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["zone downstairs: device2_id, device_id"]);
        let (controller, Command::ControlZone { zone, property, .. }, origins) = &commands[0] else {
            panic!("expected a zone command");
        };
        assert_eq!(controller.id(), "hue");
        assert_eq!(zone.external_id.as_deref(), Some("zone-grouped-light"));
        assert_eq!(**property, on_command());
        assert_eq!(*origins, on_origins(&[DEVICE_ID, DEVICE2_ID]));
    }

    #[test]
    fn controller_commands_sends_a_zone_command_that_includes_the_devices_of_its_groups() {
        let snapshot = snapshot_with_zone_and_group(&[DEVICE_ID], &[DEVICE2_ID, "device3_id"]);
        let dispatches = HashMap::from([
            downstairs_dispatch(DEVICE_ID),
            downstairs_dispatch(DEVICE2_ID),
            downstairs_dispatch("device3_id"),
        ]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["zone downstairs: device2_id, device3_id, device_id"]);
    }

    #[test]
    fn controller_commands_sends_device_commands_when_a_device_of_a_group_of_the_zone_is_not_dispatched() {
        let snapshot = snapshot_with_zone_and_group(&[DEVICE_ID], &[DEVICE2_ID, "device3_id"]);
        let dispatches = HashMap::from([downstairs_dispatch(DEVICE_ID), downstairs_dispatch(DEVICE2_ID)]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["device device2_id", "device device_id"]);
    }

    #[test]
    fn controller_commands_sends_a_group_command_for_a_group_of_a_zone_that_a_flow_controlled_as_a_group() {
        let snapshot = snapshot_with_zone_and_group(&[], &[DEVICE_ID, DEVICE2_ID]);
        let dispatches = HashMap::from([room_dispatch(DEVICE_ID), room_dispatch(DEVICE2_ID)]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["group room: device2_id, device_id"]);
    }

    #[test]
    fn controller_commands_sends_a_zone_command_for_a_zone_with_a_single_device() {
        let snapshot = snapshot_with_zone(&[DEVICE_ID]);
        let dispatches = HashMap::from([downstairs_dispatch(DEVICE_ID)]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["zone downstairs: device_id"]);
    }

    #[test]
    fn controller_commands_sends_device_commands_when_a_zone_member_is_not_dispatched() {
        // A member that is claimed, or has nothing left to write after filtering, is not dispatched
        let snapshot = snapshot_with_zone(&[DEVICE_ID, DEVICE2_ID]);
        let dispatches = HashMap::from([downstairs_dispatch(DEVICE_ID)]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["device device_id"]);
    }

    #[rstest]
    #[case::different_value(HashMap::from([("on".to_string(), resolved_property_command(Value::Boolean(false)))]))]
    #[case::additional_property(HashMap::from([
        ("on".to_string(), resolved_property_command(Value::Boolean(true))),
        ("brightness".to_string(), resolved_property_command(Value::Number(Number::PositiveInt(50)))),
    ]))]
    fn controller_commands_sends_device_commands_when_the_zone_members_have_different_properties(
        #[case] other_properties: HashMap<String, ResolvedPropertyCommand>,
    ) {
        let snapshot = snapshot_with_zone(&[DEVICE_ID, DEVICE2_ID]);
        let dispatches = HashMap::from([
            downstairs_dispatch(DEVICE_ID),
            dispatch_for_zone(DEVICE2_ID, Some("downstairs"), "hue", other_properties),
        ]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["device device2_id", "device device_id"]);
    }

    #[test]
    fn controller_commands_sends_device_commands_when_the_zone_members_have_different_controllers() {
        let snapshot = snapshot_with_zone(&[DEVICE_ID, DEVICE2_ID]);
        let dispatches = HashMap::from([
            downstairs_dispatch(DEVICE_ID),
            dispatch_for_zone(DEVICE2_ID, Some("downstairs"), "other", on_command()),
        ]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["device device2_id", "device device_id"]);
    }

    #[test]
    fn controller_commands_sends_device_commands_for_a_zone_without_an_external_id() {
        let snapshot = snapshot_with_zones(vec![zone("downstairs", &[DEVICE_ID, DEVICE2_ID], &[], None)]);
        let dispatches = HashMap::from([downstairs_dispatch(DEVICE_ID), downstairs_dispatch(DEVICE2_ID)]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["device device2_id", "device device_id"]);
    }

    #[test]
    fn controller_commands_sends_device_commands_for_an_unknown_zone() {
        let dispatches = HashMap::from([downstairs_dispatch(DEVICE_ID), downstairs_dispatch(DEVICE2_ID)]);

        let commands = controller_commands(&StoreSnapshot::default(), dispatches);

        assert_eq!(describe_commands(&commands), ["device device2_id", "device device_id"]);
    }

    #[test]
    fn controller_commands_sends_a_device_command_for_a_device_outside_the_zone() {
        let snapshot = snapshot_with_zone(&[DEVICE_ID, DEVICE2_ID]);
        let dispatches = HashMap::from([
            downstairs_dispatch(DEVICE_ID),
            downstairs_dispatch(DEVICE2_ID),
            device_dispatch("device3_id"),
        ]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["device device3_id", "zone downstairs: device2_id, device_id"]);
    }

    // DEVICE2_ID is the first member of the zone, so this also covers the first member
    #[rstest]
    #[case::untagged(None)]
    #[case::tagged_with_another_zone(Some("upstairs"))]
    fn controller_commands_sends_device_commands_when_a_member_is_not_controlled_through_the_zone(
        #[case] zone_id: Option<&str>,
    ) {
        let snapshot = snapshot_with_zone(&[DEVICE_ID, DEVICE2_ID]);
        let dispatches = HashMap::from([
            downstairs_dispatch(DEVICE_ID),
            dispatch_for_zone(DEVICE2_ID, zone_id, "hue", on_command()),
        ]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["device device2_id", "device device_id"]);
    }

    #[test]
    fn controller_commands_uses_the_controlled_zone_of_overlapping_zones() {
        // Both zones match exactly, but the flow only controlled 'upstairs'
        let snapshot = snapshot_with_zones(vec![
            zone("downstairs", &[DEVICE_ID, DEVICE2_ID], &[], Some("zone-grouped-light")),
            zone("upstairs", &[DEVICE_ID, DEVICE2_ID], &[], Some("zone-grouped-light-2")),
        ]);
        let upstairs_dispatch = |device_id| dispatch_for_zone(device_id, Some("upstairs"), "hue", on_command());
        let dispatches = HashMap::from([upstairs_dispatch(DEVICE_ID), upstairs_dispatch(DEVICE2_ID)]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["zone upstairs: device2_id, device_id"]);
    }

    #[test]
    fn controller_commands_prefers_the_zone_over_a_group_that_a_flow_also_controlled() {
        let snapshot = snapshot_with_zone_and_group(&[DEVICE_ID, DEVICE2_ID], &[DEVICE_ID, DEVICE2_ID]);
        let in_both = |device_id| {
            let (device_id, mut dispatch) = room_dispatch(device_id);
            dispatch.zone_id = Some("downstairs".to_string());
            (device_id, dispatch)
        };
        let dispatches = HashMap::from([in_both(DEVICE_ID), in_both(DEVICE2_ID)]);

        let commands = controller_commands(&snapshot, dispatches);

        assert_eq!(describe_commands(&commands), ["zone downstairs: device2_id, device_id"]);
    }
}
