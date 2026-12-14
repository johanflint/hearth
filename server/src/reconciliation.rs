use crate::domain::property::Property;
use crate::domain::{Device, Group, Owner, Zone};
use crate::store::DeviceMap;
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::sync::Arc;
use tracing::{info, warn};

/// Returns the devices of an integration with the reconciled ones: unknown devices are added, devices
/// it no longer reports are removed and known devices take everything reported.
pub fn reconcile_devices(
    integration_id: &'static str,
    existing: &DeviceMap,
    reported: Vec<Device>,
    at: DateTime<Utc>,
) -> DeviceMap {
    let mut devices: DeviceMap = existing
        .iter()
        .filter(|(_, device)| device.controller_id != Some(integration_id))
        .map(|(id, device)| (id.clone(), Arc::clone(device)))
        .collect();

    for device in reported {
        if device.controller_id != Some(integration_id) {
            warn!(device_id = device.id, "⚠️ Ignoring device '{}' as '{integration_id}' doesn't control it", device.id);
            continue;
        }
        let device = match existing.get(&device.id) {
            Some(existing) => reconcile_device(existing, device, at),
            None => device,
        };
        devices.insert(device.id.clone(), Arc::new(device));
    }

    for (id, device) in existing {
        if !devices.contains_key(id) {
            info!(device_id = device.id, "🔵 Removed device '{}', '{integration_id}' no longer reports it", device.id);
        }
    }
    devices
}

fn reconcile_device(existing: &Device, mut reconciled: Device, at: DateTime<Utc>) -> Device {
    for (id, property) in reconciled.properties.iter_mut() {
        if let Some(existing_property) = existing.properties.get(id) {
            reconcile_property(existing_property.as_ref(), property.as_mut(), at);
        }
    }
    reconciled.last_seen = reconciled.last_seen.max(existing.last_seen);
    reconciled
}

/// Keeps the existing `changed_at` unless something else changed, as a discovery doesn't know when a value changed.
/// Copies it before comparing, as `eq_dyn` also compares `changed_at`.
fn reconcile_property(existing: &dyn Property, reconciled: &mut dyn Property, at: DateTime<Utc>) {
    let reported_changed_at = reconciled.changed_at();
    if let Some(changed_at) = existing.changed_at() {
        reconciled.set_changed_at(changed_at);
    }
    if !existing.eq_dyn(reconciled) {
        reconciled.set_changed_at(reported_changed_at.unwrap_or(at));
    }
}

/// Something an integration or Hearth owns, so reconciliation knows what it may replace.
pub trait Owned {
    fn id(&self) -> &str;
    fn owner(&self) -> Owner;
}

impl Owned for Group {
    fn id(&self) -> &str {
        &self.id
    }

    fn owner(&self) -> Owner {
        self.owner
    }
}

impl Owned for Zone {
    fn id(&self) -> &str {
        &self.id
    }

    fn owner(&self) -> Owner {
        self.owner
    }
}

/// Replaces everything the integration owns with what it `reported` and keeps everyone else's items as they are.
/// Items Hearth owns may then reference removed devices or groups; those show up as unknown ids.
pub fn reconcile_owned<T: Owned>(
    integration_id: &'static str,
    existing: &HashMap<String, Arc<T>>,
    reported: Vec<T>,
) -> HashMap<String, Arc<T>> {
    let owner = Owner::Integration(integration_id);
    let mut reconciled: HashMap<_, _> = existing
        .iter()
        .filter(|(_, item)| item.owner() != owner)
        .map(|(id, item)| (id.clone(), Arc::clone(item)))
        .collect();

    for item in reported {
        if item.owner() != owner {
            warn!("⚠️ Ignoring '{}' as '{integration_id}' doesn't own it", item.id());
            continue;
        }
        reconciled.insert(item.id().to_string(), Arc::new(item));
    }
    reconciled
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::property::{BooleanProperty, PropertyType};
    use crate::test_support::DeviceBuilder;
    use rstest::rstest;
    use std::collections::BTreeSet;

    const HUE: &str = "hue";

    fn earlier() -> DateTime<Utc> {
        "2026-12-07T20:00:00Z".parse().unwrap()
    }

    fn at() -> DateTime<Utc> {
        "2026-12-07T21:00:00Z".parse().unwrap()
    }

    fn device(id: &str, controller_id: &'static str) -> Device {
        Device { controller_id: Some(controller_id), ..DeviceBuilder::new(id).build() }
    }

    fn device_with_on(id: &str, on: bool, changed_at: Option<DateTime<Utc>>) -> Device {
        let mut property = BooleanProperty::new("on".to_string(), PropertyType::On, false, None, on);
        if let Some(changed_at) = changed_at {
            property.set_changed_at(changed_at);
        }
        Device { controller_id: Some(HUE), ..DeviceBuilder::new(id).with_properties(vec![Box::new(property)]).build() }
    }

    fn device_map(devices: Vec<Device>) -> DeviceMap {
        devices.into_iter().map(|device| (device.id.clone(), Arc::new(device))).collect()
    }

    fn on_changed_at(devices: &DeviceMap) -> Option<DateTime<Utc>> {
        devices["lamp"].get_property::<BooleanProperty>("on").unwrap().changed_at()
    }

    fn group(id: &str, owner: Owner) -> Group {
        Group {
            id: id.to_string(),
            name: id.to_string(),
            device_ids: BTreeSet::from(["lamp".to_string()]),
            revision: 0,
            owner,
            external_id: None,
        }
    }

    fn group_map(groups: Vec<Group>) -> HashMap<String, Arc<Group>> {
        groups.into_iter().map(|group| (group.id.clone(), Arc::new(group))).collect()
    }

    #[test]
    fn reconcile_devices_adds_an_unknown_device() {
        let devices = reconcile_devices(HUE, &DeviceMap::new(), vec![device("lamp", HUE)], at());

        assert!(devices.contains_key("lamp"));
    }

    #[test]
    fn reconcile_devices_removes_a_device_the_integration_no_longer_reports() {
        let existing = device_map(vec![device("lamp", HUE)]);

        let devices = reconcile_devices(HUE, &existing, vec![], at());

        assert!(devices.is_empty());
    }

    #[test]
    fn reconcile_devices_keeps_the_devices_of_other_integrations() {
        let existing = device_map(vec![device("plug", "shelly")]);

        let devices = reconcile_devices(HUE, &existing, vec![], at());

        assert!(Arc::ptr_eq(&devices["plug"], &existing["plug"]));
    }

    #[test]
    fn reconcile_devices_ignores_a_reported_device_of_another_integration() {
        let existing = device_map(vec![device("plug", "shelly")]);
        let reported = Device { name: "Renamed".to_string(), ..device("plug", "shelly") };

        let devices = reconcile_devices(HUE, &existing, vec![reported], at());

        assert!(Arc::ptr_eq(&devices["plug"], &existing["plug"]));
    }

    #[test]
    fn reconcile_devices_takes_the_reported_fields_of_a_known_device() {
        let existing = device_map(vec![device("lamp", HUE)]);
        let reported = Device { name: "Renamed".to_string(), ..device("lamp", HUE) };

        let devices = reconcile_devices(HUE, &existing, vec![reported], at());

        assert_eq!(devices["lamp"].name, "Renamed");
    }

    #[test]
    fn reconcile_devices_keeps_the_changed_at_of_an_unchanged_property() {
        let existing = device_map(vec![device_with_on("lamp", true, Some(earlier()))]);

        let devices = reconcile_devices(HUE, &existing, vec![device_with_on("lamp", true, None)], at());

        assert_eq!(on_changed_at(&devices), Some(earlier()));
    }

    #[rstest]
    #[case::unreported(None, at())]
    #[case::reported(Some(earlier()), earlier())]
    fn reconcile_devices_sets_the_changed_at_of_a_changed_property(
        #[case] reported_changed_at: Option<DateTime<Utc>>,
        #[case] expected: DateTime<Utc>,
    ) {
        let existing = device_map(vec![device_with_on("lamp", false, None)]);

        let devices = reconcile_devices(HUE, &existing, vec![device_with_on("lamp", true, reported_changed_at)], at());

        assert_eq!(on_changed_at(&devices), Some(expected));
    }

    #[rstest]
    #[case::not_reported(Some(earlier()), None, Some(earlier()))]
    #[case::older(Some(at()), Some(earlier()), Some(at()))]
    #[case::newer(Some(earlier()), Some(at()), Some(at()))]
    fn reconcile_devices_never_moves_last_seen_back(
        #[case] existing_last_seen: Option<DateTime<Utc>>,
        #[case] reported_last_seen: Option<DateTime<Utc>>,
        #[case] expected: Option<DateTime<Utc>>,
    ) {
        let existing = device_map(vec![Device { last_seen: existing_last_seen, ..device("lamp", HUE) }]);
        let reported = Device { last_seen: reported_last_seen, ..device("lamp", HUE) };

        let devices = reconcile_devices(HUE, &existing, vec![reported], at());

        assert_eq!(devices["lamp"].last_seen, expected);
    }

    #[test]
    fn reconcile_owned_adds_an_unknown_group() {
        let groups = reconcile_owned(HUE, &HashMap::new(), vec![group("room", Owner::Integration(HUE))]);

        assert!(groups.contains_key("room"));
    }

    #[test]
    fn reconcile_owned_removes_a_group_the_integration_no_longer_reports() {
        let existing = group_map(vec![group("room", Owner::Integration(HUE))]);

        let groups = reconcile_owned(HUE, &existing, vec![]);

        assert!(groups.is_empty());
    }

    #[test]
    fn reconcile_owned_replaces_a_known_group() {
        let existing = group_map(vec![group("room", Owner::Integration(HUE))]);
        let reported = Group { name: "Renamed".to_string(), ..group("room", Owner::Integration(HUE)) };

        let groups = reconcile_owned(HUE, &existing, vec![reported]);

        assert_eq!(groups["room"].name, "Renamed");
    }

    #[rstest]
    #[case::hearth(Owner::Hearth)]
    #[case::other_integration(Owner::Integration("shelly"))]
    fn reconcile_owned_keeps_the_groups_it_does_not_own(#[case] owner: Owner) {
        let existing = group_map(vec![group("other", owner)]);

        let groups = reconcile_owned(HUE, &existing, vec![]);

        assert!(Arc::ptr_eq(&groups["other"], &existing["other"]));
    }

    #[rstest]
    #[case::hearth(Owner::Hearth)]
    #[case::other_integration(Owner::Integration("shelly"))]
    fn reconcile_owned_ignores_a_reported_group_it_does_not_own(#[case] owner: Owner) {
        let existing = group_map(vec![group("other", owner)]);
        let reported = Group { name: "Renamed".to_string(), ..group("other", owner) };

        let groups = reconcile_owned(HUE, &existing, vec![reported]);

        assert!(Arc::ptr_eq(&groups["other"], &existing["other"]));
    }
}
