use crate::claim_registry::{ClaimOrigin, ClaimRegistry};
use crate::domain::InitiatedBy;
use crate::domain::property::{BooleanProperty, PropertyType};
use crate::execute_flows::{FlowRunEnvironment, execute_flows};
use crate::flow_engine::{FlowTrigger, VersionedFlow};
use crate::flow_registry::FlowRegistry;
use crate::preset_registry::PresetRegistry;
use crate::scheduler::SchedulerCommand;
use crate::store::{PropertyChange, ReactiveUpdate, StoreSnapshot};
use std::sync::Arc;
use tokio::sync::mpsc::{Receiver, Sender};
use tracing::instrument;

#[instrument(skip_all)]
pub async fn store_listener(
    mut rx: Receiver<ReactiveUpdate>,
    flow_registry: Arc<FlowRegistry>,
    preset_registry: Arc<PresetRegistry>,
    scheduler_tx: Sender<SchedulerCommand>,
    environment: FlowRunEnvironment,
) {
    while let Some(update) = rx.recv().await {
        if let Some(change) = &update.changed {
            update_claim(&environment.claim_registry, &update.snapshot, change);
        }

        let flows = flow_registry.reactive_flows().into_iter().map(VersionedFlow::into_flow).collect::<Vec<_>>();
        execute_flows(
            flows,
            update.snapshot,
            preset_registry.clone(),
            FlowTrigger::StoreChange(update.changed),
            scheduler_tx.clone(),
            &environment,
        )
        .await;
    }
}

fn update_claim(claim_registry: &ClaimRegistry, snapshot: &StoreSnapshot, change: &PropertyChange) {
    let Some(device) = snapshot.devices.get(&change.device_id) else {
        return;
    };

    if !device.claimable {
        // Most devices never hold claims
        return;
    }

    if device.properties.get(&change.property_id).is_none_or(|property| property.readonly()) {
        // Unable to control a device with readonly properties
        return;
    }

    match change.initiated_by {
        InitiatedBy::Hearth(_) => return, // Hearth's writes carry their own claim, it's applied before they are sent
        InitiatedBy::Device => return,    // Nobody changed the device
        InitiatedBy::External => {}
    }

    // The claim and release can't fail, claimability is checked above
    let on_value = device.get_property_of_type::<BooleanProperty>(PropertyType::On).map(|on| on.value());
    if on_value == Some(false) {
        let _ = claim_registry.release(device);
    } else {
        let _ = claim_registry.claim(device, ClaimOrigin::External);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Device;
    use crate::domain::DispatchId;
    use crate::domain::property::{NumberProperty, Property};
    use crate::test_support::DeviceBuilder;
    use std::collections::HashMap;

    fn snapshot(device: Device) -> StoreSnapshot {
        StoreSnapshot {
            devices: Arc::new(HashMap::from([(device.id.clone(), Arc::new(device))])),
            ..Default::default()
        }
    }

    fn change(device_id: &str, initiated_by: InitiatedBy) -> PropertyChange {
        change_of(device_id, "on", initiated_by)
    }

    fn change_of(device_id: &str, property_id: &str, initiated_by: InitiatedBy) -> PropertyChange {
        PropertyChange { device_id: device_id.to_string(), property_id: property_id.to_string(), initiated_by }
    }

    fn signal_strength() -> Box<dyn Property> {
        Box::new(
            NumberProperty::builder("signalStrength".to_string(), PropertyType::SignalStrength, true)
                .negative_int(Some(-60), None, None)
                .build(),
        )
    }

    fn claimed_by(claim_registry: &ClaimRegistry, device: &Device) -> Option<ClaimOrigin> {
        claim_registry.claimed_by(&device.id).map(|held_claim| held_claim.origin)
    }

    #[test]
    fn update_claim_claims_a_light_that_is_changed_externally() {
        let claim_registry = ClaimRegistry::default();
        let device = DeviceBuilder::new("lamp").with_boolean_property("on", true).build();
        update_claim(&claim_registry, &snapshot(device.clone()), &change(&device.id, InitiatedBy::External));

        assert_eq!(claimed_by(&claim_registry, &device), Some(ClaimOrigin::External));
    }

    #[test]
    fn update_claim_ignores_a_change_made_by_hearth() {
        let claim_registry = ClaimRegistry::default();
        let device = DeviceBuilder::new("lamp").with_boolean_property("on", true).build();
        update_claim(
            &claim_registry,
            &snapshot(device.clone()),
            &change(&device.id, InitiatedBy::Hearth(DispatchId::new())),
        );

        assert_eq!(claimed_by(&claim_registry, &device), None);
    }

    #[test]
    fn update_claim_ignores_a_correction_by_the_device() {
        let claim_registry = ClaimRegistry::default();
        let device = DeviceBuilder::new("lamp").with_boolean_property("on", true).build();
        update_claim(&claim_registry, &snapshot(device.clone()), &change(&device.id, InitiatedBy::Device));

        assert_eq!(claimed_by(&claim_registry, &device), None);
    }

    #[test]
    fn update_claim_keeps_the_claim_when_hearth_turns_a_light_off() {
        let claim_registry = ClaimRegistry::default();
        let device = DeviceBuilder::new("lamp").with_boolean_property("on", true).build();
        claim_registry.claim(&device, ClaimOrigin::Flows(vec!["flow".to_string()])).unwrap();

        let off = DeviceBuilder::new("lamp").with_boolean_property("on", false).build();
        update_claim(&claim_registry, &snapshot(off), &change("lamp", InitiatedBy::Hearth(DispatchId::new())));

        assert_eq!(claimed_by(&claim_registry, &device), Some(ClaimOrigin::Flows(vec!["flow".to_string()])));
    }

    #[test]
    fn update_claim_releases_a_light_that_is_turned_off_externally() {
        let claim_registry = ClaimRegistry::default();
        let device = DeviceBuilder::new("lamp").with_boolean_property("on", true).build();
        update_claim(&claim_registry, &snapshot(device.clone()), &change(&device.id, InitiatedBy::External));

        let off = DeviceBuilder::new("lamp").with_boolean_property("on", false).build();
        update_claim(&claim_registry, &snapshot(off), &change("lamp", InitiatedBy::External));

        assert_eq!(claimed_by(&claim_registry, &device), None);
    }

    #[test]
    fn update_claim_ignores_a_device_that_is_not_claimable() {
        let claim_registry = ClaimRegistry::default();
        let device =
            Device { claimable: false, ..DeviceBuilder::new("lamp").with_boolean_property("on", true).build() };
        update_claim(&claim_registry, &snapshot(device.clone()), &change(&device.id, InitiatedBy::External));

        let claimable = Device { claimable: true, ..device };
        assert_eq!(claimed_by(&claim_registry, &claimable), None);
    }

    #[test]
    fn update_claim_ignores_an_external_change_of_a_readonly_property() {
        let claim_registry = ClaimRegistry::default();
        let device = DeviceBuilder::new("lamp")
            .with_boolean_property("on", true)
            .with_properties(vec![signal_strength()])
            .build();
        update_claim(
            &claim_registry,
            &snapshot(device.clone()),
            &change_of(&device.id, "signalStrength", InitiatedBy::External),
        );

        assert_eq!(claimed_by(&claim_registry, &device), None);
    }

    #[test]
    fn update_claim_keeps_the_claim_of_a_light_that_is_off_when_a_readonly_property_changes() {
        let claim_registry = ClaimRegistry::default();
        let device = DeviceBuilder::new("lamp")
            .with_boolean_property("on", false)
            .with_properties(vec![signal_strength()])
            .build();
        claim_registry.claim(&device, ClaimOrigin::Flows(vec!["flow".to_string()])).unwrap();

        update_claim(
            &claim_registry,
            &snapshot(device.clone()),
            &change_of(&device.id, "signalStrength", InitiatedBy::External),
        );

        assert_eq!(claimed_by(&claim_registry, &device), Some(ClaimOrigin::Flows(vec!["flow".to_string()])));
    }
}
