use crate::domain::property::{
    BooleanProperty, ColorProperty, DateTimeProperty, EnumProperty, NumberProperty, Property, PropertyLocator,
};
use crate::domain::{Device, Discovery, Event, Gateway, Group, GroupChanged, InitiatedBy, Zone, ZoneChanged};
use crate::event_log;
use crate::event_log::{EventLogMessage, EventLogSender};
use crate::metrics::{Metric, ResultOutcomeLabel};
use crate::property_changed_reducer::reduce_property_changed_event;
use crate::reconciliation::{reconcile_devices, reconcile_owned};
use chrono::{DateTime, Utc};
use metrics::{counter, gauge};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::mpsc::{Receiver, Sender};
use tokio::sync::watch::{Receiver as WatchReceiver, Sender as WatchSender};
use tokio::sync::{broadcast, mpsc, watch};
use tracing::{debug, error, info, instrument, warn};

pub type DeviceMap = HashMap<String, Arc<Device>>;
pub type GroupMap = HashMap<String, Arc<Group>>;
pub type ZoneMap = HashMap<String, Arc<Zone>>;
/// The gateways per integration, empty when an integration talks to its devices directly
pub type GatewayMap = HashMap<&'static str, Vec<Arc<Gateway>>>;

#[derive(Default, Clone, Debug)]
pub struct StoreSnapshot {
    pub devices: Arc<DeviceMap>,
    pub groups: Arc<GroupMap>,
    pub zones: Arc<ZoneMap>,
    pub gateways: Arc<GatewayMap>,
}

// Delivered in event order to the reactive flow listener. Unlike the watch
// channel, this queue preserves intermediate snapshots while its receiver
// remains active. Only reactive flows need this, scheduled flows just read
// the current state from the StoreSnapshot.
#[derive(Clone, Debug)]
pub struct ReactiveUpdate {
    pub snapshot: StoreSnapshot,
    pub changed: Option<PropertyChange>,
}

// Delivered to API clients, only when a device actually changed or was seen.
#[derive(Clone, Debug)]
pub enum DeviceUpdate {
    PropertyChanged {
        device: Arc<Device>,
        changed: PropertyChange,
    },
    /// The device was reached without changing any of its properties
    DeviceSeen {
        device_id: String,
        last_seen: DateTime<Utc>,
    },
    SnapshotChanged,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PropertyChange {
    pub device_id: String,
    pub property_id: String,
    pub initiated_by: InitiatedBy,
}

#[derive(Debug)]
pub struct Store {
    devices: DeviceMap,
    groups: GroupMap,
    zones: ZoneMap,
    gateways: GatewayMap,
    rx: Receiver<Event>,
    notifier_tx: WatchSender<StoreSnapshot>,
    notifier_rx: WatchReceiver<StoreSnapshot>,
    reactive_tx: Sender<ReactiveUpdate>,
    updates_tx: broadcast::Sender<DeviceUpdate>,
    event_log: EventLogSender,
}

/// Capacity of the reactive update channel, see `ReactiveUpdate`.
///
/// Because `Store::listen()` awaits the `reactive_tx.send()`, filling this
/// channel deliberately blocks the store from processing further events
/// (and transitively, any observer from delivering them) rather than dropping
/// reactive updates. If reactive flows are consistently slower than incoming
/// events, raise this value or investigate the slow flow(s).
const REACTIVE_CHANNEL_CAPACITY: usize = 32;
/// Capacity of the update channel for API clients, see `Store::updates()`.
///
/// Unlike the reactive channel, a full buffer never blocks the store. A client
/// that falls behind skips the missed updates and receives a fresh snapshot.
const UPDATES_CHANNEL_CAPACITY: usize = 64;

impl Store {
    pub fn new(
        rx: Receiver<Event>,
        groups: Vec<Group>,
        zones: Vec<Zone>,
        event_log: EventLogSender,
    ) -> (Self, Receiver<ReactiveUpdate>) {
        let devices = HashMap::new();
        let groups: GroupMap = groups.into_iter().map(|group| (group.id.clone(), Arc::new(group))).collect();
        let zones: ZoneMap = zones.into_iter().map(|zone| (zone.id.clone(), Arc::new(zone))).collect();
        let gateways = HashMap::new();
        let snapshot = StoreSnapshot {
            devices: Arc::new(devices.clone()),
            groups: Arc::new(groups.clone()),
            zones: Arc::new(zones.clone()),
            gateways: Arc::new(gateways.clone()),
        };
        let (notifier_tx, notifier_rx) = watch::channel::<StoreSnapshot>(snapshot);
        let (reactive_tx, reactive_rx) = mpsc::channel::<ReactiveUpdate>(REACTIVE_CHANNEL_CAPACITY);

        let (updates_tx, _) = broadcast::channel::<DeviceUpdate>(UPDATES_CHANNEL_CAPACITY);
        let store = Store {
            devices,
            groups,
            zones,
            gateways,
            rx,
            notifier_tx,
            notifier_rx,
            reactive_tx,
            updates_tx,
            event_log,
        };
        // Returning the receiver makes is impossible to forget to wire it
        (store, reactive_rx)
    }

    pub fn notifier(&self) -> WatchReceiver<StoreSnapshot> {
        self.notifier_rx.clone()
    }

    pub fn updates(&self) -> broadcast::Receiver<DeviceUpdate> {
        self.updates_tx.subscribe()
    }

    #[instrument(skip(self))]
    pub async fn listen(&mut self) {
        while let Some(event) = self.rx.recv().await {
            // Clients refetch the snapshot, as these events can change, add and remove many devices at once
            let snapshot_changed = matches!(
                event,
                Event::DiscoveredDevices(_)
                    | Event::DiscoveredGateways { .. }
                    | Event::IntegrationReconciled { .. }
                    | Event::SoftwareVersionChanged { .. }
            );
            let reached_device_id = event.reached_device_id().map(str::to_owned);
            // The previous snapshot still holds the devices as they were before this event
            let previous_devices = Arc::clone(&self.notifier_rx.borrow().devices);
            let changed = self.apply_event(event);
            if let Some(change) = &changed {
                self.log_property_change(&previous_devices, change);
            }
            let snapshot = StoreSnapshot {
                devices: Arc::new(self.devices.clone()),
                groups: Arc::new(self.groups.clone()),
                zones: Arc::new(self.zones.clone()),
                gateways: Arc::new(self.gateways.clone()),
            };
            self.notifier_tx.send(snapshot.clone()).unwrap_or_default();

            // After the watch, so a client that subscribes before reading the snapshot never misses an update.
            // Before the reactive send, so slow flows don't delay clients. Fails without clients.
            let device_update = match &changed {
                Some(change) => self.devices.get(&change.device_id).map(|device| DeviceUpdate::PropertyChanged {
                    device: Arc::clone(device),
                    changed: change.clone(),
                }),
                None if snapshot_changed => Some(DeviceUpdate::SnapshotChanged),
                // A property kept its value, but its device may have been reached
                None => reached_device_id.and_then(|device_id| self.device_seen(&previous_devices, device_id)),
            };
            if let Some(device_update) = device_update {
                let _ = self.updates_tx.send(device_update);
            }

            if let Err(e) = self.reactive_tx.send(ReactiveUpdate { snapshot, changed }).await {
                error!("⚠️ Unable to deliver reactive update, reactive flows will not run for this change: {}", e);
            }
            info!("🔄 Updated store");
        }
    }

    fn apply_event(&mut self, event: Event) -> Option<PropertyChange> {
        debug!("🔵 Received event: {:?}", event);

        match event {
            Event::DiscoveredDevices(discovered_devices) => {
                let num_devices = discovered_devices.len();
                debug!("🔵 Registering {} new device(s)...", num_devices);
                self.devices.extend(discovered_devices.into_iter().map(|device| (device.id.clone(), Arc::new(device))));
                info!("🔵 Registering {} new device(s)... OK", num_devices);

                counter!(Metric::StoreDeviceDiscoveries.name()).increment(num_devices as u64);
                gauge!(Metric::StoreDeviceCount.name()).set(self.devices.len() as f64);
                None
            }
            Event::SoftwareVersionChanged { device_id, software_version } => {
                let Some(device) = self.devices.get_mut(&device_id) else {
                    warn!(device_id, "⚠️ Received a software version for unknown device '{device_id}'");
                    return None;
                };
                info!(device_id, "🔵 Software version of '{device_id}' changed to '{software_version}'");
                Arc::make_mut(device).software_version = Some(software_version);
                // Not a property, so no reactive flows run for it
                None
            }
            Event::IntegrationReconciled {
                integration_id,
                discovery: Discovery { devices, groups, zones, gateways },
            } => {
                debug!("🔵 Reconciling integration '{integration_id}'...");
                let num_devices = devices.len();
                let num_groups = groups.len();
                let num_zones = zones.len();
                self.devices = reconcile_devices(integration_id, &self.devices, devices, Utc::now());
                self.groups = reconcile_owned(integration_id, &self.groups, groups);
                self.zones = reconcile_owned(integration_id, &self.zones, zones);
                self.gateways.insert(integration_id, gateways.into_iter().map(Arc::new).collect());
                info!(
                    "🔵 Reconciling integration '{integration_id}'... OK, {num_devices} device(s), {num_groups} group(s), {num_zones} zone(s)"
                );

                gauge!(Metric::StoreDeviceCount.name()).set(self.devices.len() as f64);
                gauge!(Metric::StoreGroupCount.name()).set(self.groups.len() as f64);
                gauge!(Metric::StoreZoneCount.name()).set(self.zones.len() as f64);
                // Reconciled changes happened while disconnected, so no reactive flows run for them
                None
            }
            Event::BooleanPropertyChanged { device_id, property_id, value, initiated_by, at, device_reached } => {
                let Some(resolved_property_id) =
                    resolve_property_id::<BooleanProperty>(&self.devices, &device_id, &property_id)
                else {
                    error!(device_id, ?property_id, "⚠️ Could not resolve boolean property for device '{}'", device_id);
                    counter!(Metric::StorePropertyChanges.name(), "property_type" => "boolean", "result" => "failure")
                        .increment(1);
                    return None;
                };
                let result = reduce_property_changed_event(
                    &mut self.devices,
                    &device_id,
                    &resolved_property_id,
                    initiated_by,
                    at,
                    device_reached,
                    |property: &mut BooleanProperty| property.set_value(value),
                );
                counter!(Metric::StorePropertyChanges.name(), "property_type" => "boolean", "result" => result.metric_label()).increment(1);
                result.unwrap_or(false).then_some(PropertyChange {
                    device_id,
                    property_id: resolved_property_id,
                    initiated_by,
                })
            }
            Event::DateTimePropertyChanged { device_id, property_id, value, initiated_by, at, device_reached } => {
                let Some(resolved_property_id) =
                    resolve_property_id::<DateTimeProperty>(&self.devices, &device_id, &property_id)
                else {
                    error!(
                        device_id,
                        ?property_id,
                        "⚠️ Could not resolve date time property for device '{}'",
                        device_id
                    );
                    counter!(Metric::StorePropertyChanges.name(), "property_type" => "date_time", "result" => "failure").increment(1);
                    return None;
                };

                let result = reduce_property_changed_event(
                    &mut self.devices,
                    &device_id,
                    &resolved_property_id,
                    initiated_by,
                    at,
                    device_reached,
                    |property: &mut DateTimeProperty| property.set_value(value),
                );
                counter!(Metric::StorePropertyChanges.name(), "property_type" => "date_time", "result" => result.metric_label()).increment(1);
                result.unwrap_or(false).then_some(PropertyChange {
                    device_id,
                    property_id: resolved_property_id,
                    initiated_by,
                })
            }
            Event::ColorPropertyChanged { device_id, property_id, xy, gamut, initiated_by, at, device_reached } => {
                let Some(resolved_property_id) =
                    resolve_property_id::<ColorProperty>(&self.devices, &device_id, &property_id)
                else {
                    error!(device_id, ?property_id, "⚠️ Could not resolve color property for device '{}'", device_id);
                    counter!(Metric::StorePropertyChanges.name(), "property_type" => "color", "result" => "failure")
                        .increment(1);
                    return None;
                };
                let result = reduce_property_changed_event(
                    &mut self.devices,
                    &device_id,
                    &resolved_property_id,
                    initiated_by,
                    at,
                    device_reached,
                    |property: &mut ColorProperty| property.set_value(xy, gamut),
                );
                counter!(Metric::StorePropertyChanges.name(), "property_type" => "color", "result" => result.metric_label()).increment(1);
                result.unwrap_or(false).then_some(PropertyChange {
                    device_id,
                    property_id: resolved_property_id,
                    initiated_by,
                })
            }
            Event::NumberPropertyChanged { device_id, property_id, value, initiated_by, at, device_reached } => {
                let Some(resolved_property_id) =
                    resolve_property_id::<NumberProperty>(&self.devices, &device_id, &property_id)
                else {
                    error!(device_id, ?property_id, "⚠️ Could not resolve number property for device '{}'", device_id);
                    counter!(Metric::StorePropertyChanges.name(), "property_type" => "number", "result" => "failure")
                        .increment(1);
                    return None;
                };
                let result = reduce_property_changed_event(
                    &mut self.devices,
                    &device_id.clone(),
                    &resolved_property_id,
                    initiated_by,
                    at,
                    device_reached,
                    move |property: &mut NumberProperty| property.set_value(value),
                );
                counter!(Metric::StorePropertyChanges.name(), "property_type" => "number", "result" => result.metric_label()).increment(1);
                result.unwrap_or(false).then_some(PropertyChange {
                    device_id,
                    property_id: resolved_property_id,
                    initiated_by,
                })
            }
            Event::EnumPropertyChanged { device_id, property_id, value, initiated_by, at, device_reached } => {
                let Some(resolved_property_id) =
                    resolve_property_id::<EnumProperty>(&self.devices, &device_id, &property_id)
                else {
                    error!(device_id, ?property_id, "⚠️ Could not resolve enum property for device '{}'", device_id);
                    counter!(Metric::StorePropertyChanges.name(), "property_type" => "enum", "result" => "failure")
                        .increment(1);
                    return None;
                };
                let result = reduce_property_changed_event(
                    &mut self.devices,
                    &device_id.clone(),
                    &resolved_property_id,
                    initiated_by,
                    at,
                    device_reached,
                    move |property: &mut EnumProperty| property.set_value(value),
                );
                counter!(Metric::StorePropertyChanges.name(), "property_type" => "enum", "result" => result.metric_label()).increment(1);
                result.unwrap_or(false).then_some(PropertyChange {
                    device_id,
                    property_id: resolved_property_id,
                    initiated_by,
                })
            }
            Event::DiscoveredGroups(discovered_groups) => {
                let num_groups = discovered_groups.len();
                debug!("🔵 Registering {} new group(s)...", num_groups);
                self.groups.extend(discovered_groups.into_iter().map(|group| (group.id.clone(), Arc::new(group))));
                info!("🔵 Registering {} new group(s)... OK", num_groups);

                counter!(Metric::StoreGroupDiscoveries.name()).increment(num_groups as u64);
                gauge!(Metric::StoreGroupCount.name()).set(self.groups.len() as f64);
                None
            }
            Event::GroupCreated(group) => {
                self.groups.insert(group.id.clone(), Arc::new(group));
                gauge!(Metric::StoreGroupCount.name()).set(self.groups.len() as f64);
                None
            }
            Event::GroupChanged(GroupChanged { id, name, device_ids, revision, external_id, owner }) => {
                let group = match self.groups.get(&id) {
                    Some(existing) => {
                        let existing = Group::clone(existing);
                        Group {
                            name: name.unwrap_or(existing.name),
                            device_ids: device_ids.unwrap_or(existing.device_ids),
                            revision: revision.unwrap_or(existing.revision),
                            external_id: external_id.or(existing.external_id),
                            ..existing
                        }
                    }
                    None => match (name, device_ids, owner) {
                        (Some(name), Some(device_ids), Some(owner)) => {
                            Group { id: id.clone(), name, device_ids, revision: 0, owner, external_id }
                        }
                        _ => {
                            warn!("⚠️ Ignoring partial update for an unknown group '{id}'");
                            return None;
                        }
                    },
                };

                // Discovery skips groups without lights, so a group that lost its last light is removed
                if group.device_ids.is_empty() {
                    self.groups.remove(&id);
                } else {
                    self.groups.insert(id, Arc::new(group));
                }

                gauge!(Metric::StoreGroupCount.name()).set(self.groups.len() as f64);
                None
            }
            Event::GroupRemoved { group_id } => {
                self.groups.remove(&group_id);
                gauge!(Metric::StoreGroupCount.name()).set(self.groups.len() as f64);
                None
            }
            Event::DiscoveredZones(discovered_zones) => {
                let num_zones = discovered_zones.len();
                debug!("🔵 Registering {} new zone(s)...", num_zones);
                self.zones.extend(discovered_zones.into_iter().map(|zone| (zone.id.clone(), Arc::new(zone))));
                info!("🔵 Registering {} new zone(s)... OK", num_zones);

                counter!(Metric::StoreZoneDiscoveries.name()).increment(num_zones as u64);
                gauge!(Metric::StoreZoneCount.name()).set(self.zones.len() as f64);
                None
            }
            Event::ZoneCreated(zone) => {
                self.zones.insert(zone.id.clone(), Arc::new(zone));
                gauge!(Metric::StoreZoneCount.name()).set(self.zones.len() as f64);
                None
            }
            Event::ZoneChanged(ZoneChanged { id, name, group_ids, device_ids, revision, external_id, owner }) => {
                let zone = match self.zones.get(&id) {
                    Some(existing) => {
                        let existing = Zone::clone(existing);
                        Zone {
                            name: name.unwrap_or(existing.name),
                            group_ids: group_ids.unwrap_or(existing.group_ids),
                            device_ids: device_ids.unwrap_or(existing.device_ids),
                            revision: revision.unwrap_or(existing.revision),
                            external_id: external_id.or(existing.external_id),
                            ..existing
                        }
                    }
                    None => match (name, device_ids, owner) {
                        (Some(name), Some(device_ids), Some(owner)) => Zone {
                            id: id.clone(),
                            name,
                            group_ids: group_ids.unwrap_or_default(),
                            device_ids,
                            revision: 0,
                            owner,
                            external_id,
                        },
                        _ => {
                            warn!("⚠️ Ignoring partial update for an unknown zone '{id}'");
                            return None;
                        }
                    },
                };

                // Discovery skips zones without groups and devices, so a zone that lost its last member is removed
                if zone.group_ids.is_empty() && zone.device_ids.is_empty() {
                    self.zones.remove(&id);
                } else {
                    self.zones.insert(id, Arc::new(zone));
                }

                gauge!(Metric::StoreZoneCount.name()).set(self.zones.len() as f64);
                None
            }
            Event::ZoneRemoved { zone_id } => {
                self.zones.remove(&zone_id);
                gauge!(Metric::StoreZoneCount.name()).set(self.zones.len() as f64);
                None
            }
            Event::DiscoveredGateways { integration_id, gateways } => {
                info!("🔵 Registering {} gateway(s) of integration '{integration_id}'... OK", gateways.len());
                self.gateways.insert(integration_id, gateways.into_iter().map(Arc::new).collect());
                None
            }
        }
    }

    fn log_property_change(&self, previous_devices: &DeviceMap, change: &PropertyChange) {
        let Some(property) = changed_property(&self.devices, change) else { return };
        let message = EventLogMessage::PropertyChanged {
            at: property.changed_at().unwrap_or_else(Utc::now),
            device_id: change.device_id.clone(),
            property_id: change.property_id.clone(),
            old_value: changed_property(previous_devices, change).and_then(|property| property.property_value()),
            new_value: property.property_value(),
            initiated_by: change.initiated_by,
        };
        event_log::send(&self.event_log, message);
    }

    fn device_seen(&self, previous_devices: &DeviceMap, device_id: String) -> Option<DeviceUpdate> {
        let last_seen = self.devices.get(&device_id)?.last_seen?;
        let previous_last_seen = previous_devices.get(&device_id).and_then(|device| device.last_seen);
        (previous_last_seen != Some(last_seen)).then_some(DeviceUpdate::DeviceSeen { device_id, last_seen })
    }
}

// Resolves a PropertyLocator (by name, or by the controller-owned external_id of the resource it
// represents) to the property's well-known name, as expected by `reduce_property_changed_event`.
fn resolve_property_id<T: 'static + Property>(
    devices: &DeviceMap,
    device_id: &str,
    locator: &PropertyLocator,
) -> Option<String> {
    devices.get(device_id)?.resolve_property::<T>(locator).map(|property| property.name().to_string())
}

fn changed_property<'a>(devices: &'a DeviceMap, change: &PropertyChange) -> Option<&'a dyn Property> {
    let device = devices.get(&change.device_id)?;
    device.properties.get(&change.property_id).map(|property| property.as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::DispatchId;
    use crate::domain::property::PropertyValue;
    use crate::domain::{Group, InitiatedBy, Owner, Zone};
    use crate::test_support::DeviceBuilder;
    use chrono::{DateTime, Utc};
    use std::collections::BTreeSet;
    use tokio::sync::mpsc::channel;

    /// When the events in the tests were reported
    fn at() -> DateTime<Utc> {
        "2026-12-07T21:00:00Z".parse().unwrap()
    }

    fn group(id: &str, name: &str, device_ids: &[&str]) -> Group {
        Group {
            id: id.to_string(),
            name: name.to_string(),
            device_ids: device_ids.iter().map(|id| id.to_string()).collect::<BTreeSet<_>>(),
            revision: 0,
            owner: Owner::Integration("hue"),
            external_id: None,
        }
    }

    fn hearth_group(id: &str, name: &str, device_ids: &[&str]) -> Group {
        Group { owner: Owner::Hearth, ..group(id, name, device_ids) }
    }

    // The receiver is dropped, the store doesn't depend on the event log
    fn event_log() -> EventLogSender {
        channel(1).0
    }

    fn start_store() -> (Sender<Event>, Receiver<ReactiveUpdate>) {
        start_store_with_groups(vec![])
    }

    fn start_store_with_groups(groups: Vec<Group>) -> (Sender<Event>, Receiver<ReactiveUpdate>) {
        start_store_with(groups, vec![])
    }

    fn start_store_with_zones(zones: Vec<Zone>) -> (Sender<Event>, Receiver<ReactiveUpdate>) {
        start_store_with(vec![], zones)
    }

    fn start_store_with(groups: Vec<Group>, zones: Vec<Zone>) -> (Sender<Event>, Receiver<ReactiveUpdate>) {
        let (tx, rx) = channel::<Event>(8);
        let (mut store, reactive_rx) = Store::new(rx, groups, zones, event_log());
        tokio::spawn(async move {
            store.listen().await;
        });
        (tx, reactive_rx)
    }

    #[test]
    fn new_store_starts_with_the_initial_groups_in_its_snapshot() {
        let (_tx, rx) = channel::<Event>(8);

        let (store, _reactive_rx) = Store::new(
            rx,
            vec![hearth_group("first", "First", &["a"]), hearth_group("second", "Second", &["b", "c"])],
            vec![],
            event_log(),
        );

        let snapshot = store.notifier().borrow().clone();
        assert_eq!(snapshot.groups.len(), 2);
        assert_eq!(*snapshot.groups["first"], hearth_group("first", "First", &["a"]));
        assert_eq!(*snapshot.groups["second"], hearth_group("second", "Second", &["b", "c"]));
        assert!(snapshot.devices.is_empty());
        assert!(snapshot.zones.is_empty());
    }

    #[test]
    fn new_store_without_initial_groups_starts_empty() {
        let (_tx, rx) = channel::<Event>(8);

        let (store, _reactive_rx) = Store::new(rx, vec![], vec![], event_log());

        assert!(store.notifier().borrow().groups.is_empty());
    }

    #[tokio::test]
    async fn initial_groups_do_not_produce_a_reactive_update() {
        let (tx, mut reactive_rx) = start_store_with_groups(vec![hearth_group("group", "Group", &["device"])]);

        let device = DeviceBuilder::new("device").with_boolean_property("on", false).build();
        tx.send(Event::DiscoveredDevices(vec![device])).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        // The first update is for the device, so flows never ran against a store without devices
        assert_eq!(update.snapshot.devices.len(), 1);
        assert_eq!(update.snapshot.groups.len(), 1);
    }

    #[tokio::test]
    async fn discovered_groups_are_added_to_the_initial_groups() {
        let (tx, mut reactive_rx) = start_store_with_groups(vec![hearth_group("hearth", "Hearth", &["a"])]);

        tx.send(Event::DiscoveredGroups(vec![group("hue", "Hue", &["b"])])).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.groups.len(), 2);
        assert_eq!(update.snapshot.groups["hearth"].owner, Owner::Hearth);
        assert_eq!(update.snapshot.groups["hue"].owner, Owner::Integration("hue"));
    }

    fn group_changed_with_revision(id: &str, revision: u64) -> Event {
        Event::GroupChanged(GroupChanged {
            id: id.to_string(),
            name: None,
            device_ids: None,
            revision: Some(revision),
            external_id: None,
            owner: Some(Owner::Integration("hue")),
        })
    }

    #[tokio::test]
    async fn group_changed_with_a_revision_updates_the_revision_of_an_existing_group() {
        let (tx, mut reactive_rx) = start_store_with_groups(vec![hearth_group("group", "Group", &["a"])]);

        tx.send(group_changed_with_revision("group", 3)).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        let expected = Group { revision: 3, ..hearth_group("group", "Group", &["a"]) };
        assert_eq!(*update.snapshot.groups["group"], expected);
    }

    #[tokio::test]
    async fn group_changed_without_a_revision_keeps_the_existing_revision() {
        let initial = Group { revision: 2, ..hearth_group("group", "Group", &["a"]) };
        let (tx, mut reactive_rx) = start_store_with_groups(vec![initial]);

        tx.send(group_changed("group", Some("Renamed"), None)).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.groups["group"].revision, 2);
        assert_eq!(update.snapshot.groups["group"].name, "Renamed");
    }

    #[tokio::test]
    async fn group_changed_ignores_the_revision_of_an_unknown_group() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(Event::GroupChanged(GroupChanged {
            id: "group".to_string(),
            name: Some("Group".to_string()),
            device_ids: Some(BTreeSet::from(["a".to_string()])),
            revision: Some(5),
            external_id: None,
            owner: Some(Owner::Integration("hue")),
        }))
        .await
        .unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.groups["group"].revision, 0);
    }

    #[tokio::test]
    async fn group_changed_with_a_revision_applies_the_name_and_devices_too() {
        let (tx, mut reactive_rx) = start_store_with_groups(vec![hearth_group("group", "Group", &["a"])]);

        tx.send(Event::GroupChanged(GroupChanged {
            id: "group".to_string(),
            name: Some("Renamed".to_string()),
            device_ids: Some(BTreeSet::from(["b".to_string(), "c".to_string()])),
            revision: Some(1),
            external_id: None,
            owner: Some(Owner::Integration("hue")),
        }))
        .await
        .unwrap();
        let update = reactive_rx.recv().await.unwrap();

        let expected = Group { revision: 1, ..hearth_group("group", "Renamed", &["b", "c"]) };
        assert_eq!(*update.snapshot.groups["group"], expected);
    }

    #[tokio::test]
    async fn group_changed_keeps_the_owner_of_an_initial_group() {
        let (tx, mut reactive_rx) = start_store_with_groups(vec![hearth_group("group", "Group", &["a"])]);

        tx.send(group_changed("group", Some("Renamed"), Some(&["a", "b"]))).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(*update.snapshot.groups["group"], hearth_group("group", "Renamed", &["a", "b"]));
    }

    #[tokio::test]
    async fn group_created_adds_a_hearth_group_to_the_snapshot() {
        let (tx, mut reactive_rx) = start_store_with_groups(vec![hearth_group("first", "First", &["a"])]);

        tx.send(Event::GroupCreated(hearth_group("second", "Second", &["b"]))).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.groups.len(), 2);
        assert_eq!(*update.snapshot.groups["second"], hearth_group("second", "Second", &["b"]));
        assert_eq!(*update.snapshot.groups["first"], hearth_group("first", "First", &["a"]));
    }

    #[tokio::test]
    async fn group_created_does_not_report_a_property_change() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(Event::GroupCreated(hearth_group("group", "Group", &["a"]))).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert!(update.changed.is_none());
    }

    #[tokio::test]
    async fn discovered_groups_are_stored_without_changing_the_devices() {
        let (tx, mut reactive_rx) = start_store();

        let device = DeviceBuilder::new("device").with_boolean_property("on", false).build();
        tx.send(Event::DiscoveredDevices(vec![device])).await.unwrap();
        reactive_rx.recv().await.expect("devices should produce a reactive update");

        tx.send(Event::DiscoveredGroups(vec![group("group", "Group", &["device"])])).await.unwrap();
        let update = reactive_rx.recv().await.expect("groups should produce a reactive update");

        assert_eq!(update.changed, None);
        assert_eq!(update.snapshot.groups.len(), 1);
        assert_eq!(*update.snapshot.groups["group"], group("group", "Group", &["device"]));
        assert_eq!(update.snapshot.devices.len(), 1);
        assert!(update.snapshot.devices.contains_key("device"));
    }

    #[tokio::test]
    async fn discovered_groups_replace_a_group_with_the_same_id() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(Event::DiscoveredGroups(vec![group("group", "Old name", &["a"])])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(Event::DiscoveredGroups(vec![group("group", "New name", &["a", "b"])])).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.groups.len(), 1);
        assert_eq!(*update.snapshot.groups["group"], group("group", "New name", &["a", "b"]));
    }

    #[tokio::test]
    async fn discovered_groups_are_added_to_existing_groups() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(Event::DiscoveredGroups(vec![group("first", "First", &["a"])])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(Event::DiscoveredGroups(vec![group("second", "Second", &["b"])])).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        let mut ids: Vec<_> = update.snapshot.groups.keys().cloned().collect();
        ids.sort();
        assert_eq!(ids, vec!["first", "second"]);
    }

    #[tokio::test]
    async fn discovered_devices_leave_the_groups_unchanged() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(Event::DiscoveredGroups(vec![group("group", "Group", &["device"])])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        let device = DeviceBuilder::new("device").with_boolean_property("on", false).build();
        tx.send(Event::DiscoveredDevices(vec![device])).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.groups.len(), 1);
        assert!(update.snapshot.groups.contains_key("group"));
        assert_eq!(update.snapshot.devices.len(), 1);
    }

    fn zone(id: &str, name: &str, device_ids: &[&str]) -> Zone {
        Zone {
            id: id.to_string(),
            name: name.to_string(),
            group_ids: BTreeSet::new(),
            device_ids: device_ids.iter().map(|id| id.to_string()).collect::<BTreeSet<_>>(),
            revision: 0,
            owner: Owner::Integration("hue"),
            external_id: None,
        }
    }

    fn hearth_zone(id: &str, name: &str, device_ids: &[&str]) -> Zone {
        Zone { owner: Owner::Hearth, ..zone(id, name, device_ids) }
    }

    #[test]
    fn new_store_starts_with_the_initial_zones_in_its_snapshot() {
        let (_tx, rx) = channel::<Event>(8);

        let (store, _reactive_rx) = Store::new(
            rx,
            vec![],
            vec![hearth_zone("first", "First", &["a"]), hearth_zone("second", "Second", &["b", "c"])],
            event_log(),
        );

        let snapshot = store.notifier().borrow().clone();
        assert_eq!(snapshot.zones.len(), 2);
        assert_eq!(*snapshot.zones["first"], hearth_zone("first", "First", &["a"]));
        assert_eq!(*snapshot.zones["second"], hearth_zone("second", "Second", &["b", "c"]));
        assert!(snapshot.devices.is_empty());
        assert!(snapshot.groups.is_empty());
    }

    #[test]
    fn new_store_without_initial_zones_starts_empty() {
        let (_tx, rx) = channel::<Event>(8);

        let (store, _reactive_rx) = Store::new(rx, vec![], vec![], event_log());

        assert!(store.notifier().borrow().zones.is_empty());
    }

    #[tokio::test]
    async fn initial_zones_do_not_produce_a_reactive_update() {
        let (tx, mut reactive_rx) = start_store_with_zones(vec![hearth_zone("zone", "Zone", &["device"])]);

        let device = DeviceBuilder::new("device").with_boolean_property("on", false).build();
        tx.send(Event::DiscoveredDevices(vec![device])).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        // The first update is for the device, so flows never ran against a store without devices
        assert_eq!(update.snapshot.devices.len(), 1);
        assert_eq!(update.snapshot.zones.len(), 1);
    }

    #[tokio::test]
    async fn discovered_zones_are_added_to_the_initial_zones() {
        let (tx, mut reactive_rx) = start_store_with_zones(vec![hearth_zone("hearth", "Hearth", &["a"])]);

        tx.send(Event::DiscoveredZones(vec![zone("hue", "Hue", &["b"])])).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.zones.len(), 2);
        assert_eq!(update.snapshot.zones["hearth"].owner, Owner::Hearth);
        assert_eq!(update.snapshot.zones["hue"].owner, Owner::Integration("hue"));
    }

    #[tokio::test]
    async fn zone_created_adds_a_hearth_zone_to_the_snapshot() {
        let (tx, mut reactive_rx) = start_store_with_zones(vec![hearth_zone("first", "First", &["a"])]);

        tx.send(Event::ZoneCreated(hearth_zone("second", "Second", &["b"]))).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.zones.len(), 2);
        assert_eq!(*update.snapshot.zones["second"], hearth_zone("second", "Second", &["b"]));
        assert_eq!(*update.snapshot.zones["first"], hearth_zone("first", "First", &["a"]));
    }

    #[tokio::test]
    async fn zone_created_does_not_report_a_property_change() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(Event::ZoneCreated(hearth_zone("zone", "Zone", &["a"]))).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert!(update.changed.is_none());
    }

    #[tokio::test]
    async fn discovered_zones_are_stored_without_changing_the_devices() {
        let (tx, mut reactive_rx) = start_store();

        let device = DeviceBuilder::new("device").with_boolean_property("on", false).build();
        tx.send(Event::DiscoveredDevices(vec![device])).await.unwrap();
        reactive_rx.recv().await.expect("devices should produce a reactive update");

        tx.send(Event::DiscoveredZones(vec![zone("zone", "Zone", &["device"])])).await.unwrap();
        let update = reactive_rx.recv().await.expect("zones should produce a reactive update");

        assert_eq!(update.changed, None);
        assert_eq!(update.snapshot.zones.len(), 1);
        assert_eq!(*update.snapshot.zones["zone"], zone("zone", "Zone", &["device"]));
        assert_eq!(update.snapshot.devices.len(), 1);
        assert!(update.snapshot.devices.contains_key("device"));
    }

    #[tokio::test]
    async fn discovered_zones_replace_a_zone_with_the_same_id() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(Event::DiscoveredZones(vec![zone("zone", "Old name", &["a"])])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(Event::DiscoveredZones(vec![zone("zone", "New name", &["a", "b"])])).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.zones.len(), 1);
        assert_eq!(*update.snapshot.zones["zone"], zone("zone", "New name", &["a", "b"]));
    }

    #[tokio::test]
    async fn discovered_zones_are_added_to_existing_zones() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(Event::DiscoveredZones(vec![zone("first", "First", &["a"])])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(Event::DiscoveredZones(vec![zone("second", "Second", &["b"])])).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        let mut ids: Vec<_> = update.snapshot.zones.keys().cloned().collect();
        ids.sort();
        assert_eq!(ids, vec!["first", "second"]);
    }

    #[tokio::test]
    async fn discovered_zones_leave_the_groups_unchanged() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(Event::DiscoveredGroups(vec![group("group", "Group", &["device"])])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(Event::DiscoveredZones(vec![zone("zone", "Zone", &["device"])])).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.groups.len(), 1);
        assert!(update.snapshot.groups.contains_key("group"));
        assert_eq!(update.snapshot.zones.len(), 1);
    }

    #[tokio::test]
    async fn discovered_groups_leave_the_zones_unchanged() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(Event::DiscoveredZones(vec![zone("zone", "Zone", &["device"])])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(Event::DiscoveredGroups(vec![group("group", "Group", &["device"])])).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.zones.len(), 1);
        assert!(update.snapshot.zones.contains_key("zone"));
        assert_eq!(update.snapshot.groups.len(), 1);
    }

    #[tokio::test]
    async fn discovered_devices_leave_the_zones_unchanged() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(Event::DiscoveredZones(vec![zone("zone", "Zone", &["device"])])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        let device = DeviceBuilder::new("device").with_boolean_property("on", false).build();
        tx.send(Event::DiscoveredDevices(vec![device])).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.zones.len(), 1);
        assert!(update.snapshot.zones.contains_key("zone"));
        assert_eq!(update.snapshot.devices.len(), 1);
    }

    fn group_changed(id: &str, name: Option<&str>, device_ids: Option<&[&str]>) -> Event {
        Event::GroupChanged(GroupChanged {
            id: id.to_string(),
            name: name.map(str::to_string),
            device_ids: device_ids.map(|ids| ids.iter().map(|id| id.to_string()).collect::<BTreeSet<_>>()),
            revision: None,
            external_id: None,
            owner: Some(Owner::Integration("hue")),
        })
    }

    fn group_changed_with_external_id(id: &str, external_id: &str) -> Event {
        Event::GroupChanged(GroupChanged {
            id: id.to_string(),
            name: None,
            device_ids: None,
            revision: None,
            external_id: Some(external_id.to_string()),
            owner: Some(Owner::Integration("hue")),
        })
    }

    #[tokio::test]
    async fn group_changed_with_name_and_devices_creates_an_unknown_group() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(group_changed("group", Some("Group"), Some(&["a", "b"]))).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.changed, None);
        assert_eq!(update.snapshot.groups.len(), 1);
        assert_eq!(*update.snapshot.groups["group"], group("group", "Group", &["a", "b"]));
    }

    #[tokio::test]
    async fn group_changed_creates_a_group_with_the_external_id() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(Event::GroupChanged(GroupChanged {
            id: "group".to_string(),
            name: Some("Group".to_string()),
            device_ids: Some(BTreeSet::from(["a".to_string(), "b".to_string()])),
            revision: None,
            external_id: Some("grouped-light".to_string()),
            owner: Some(Owner::Integration("hue")),
        }))
        .await
        .unwrap();
        let update = reactive_rx.recv().await.unwrap();

        let expected = Group { external_id: Some("grouped-light".to_string()), ..group("group", "Group", &["a", "b"]) };
        assert_eq!(*update.snapshot.groups["group"], expected);
    }

    #[tokio::test]
    async fn group_changed_without_an_external_id_keeps_the_existing_one() {
        let (tx, mut reactive_rx) = start_store();
        let existing = Group { external_id: Some("grouped-light".to_string()), ..group("group", "Group", &["a"]) };
        tx.send(Event::DiscoveredGroups(vec![existing])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(group_changed("group", Some("Renamed"), None)).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.groups["group"].external_id.as_deref(), Some("grouped-light"));
    }

    #[tokio::test]
    async fn group_changed_with_an_external_id_replaces_the_existing_one() {
        let (tx, mut reactive_rx) = start_store();
        let existing = Group { external_id: Some("old".to_string()), ..group("group", "Group", &["a"]) };
        tx.send(Event::DiscoveredGroups(vec![existing])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(group_changed_with_external_id("group", "new")).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.groups["group"].external_id.as_deref(), Some("new"));
    }

    #[tokio::test]
    async fn group_changed_with_only_a_name_keeps_the_devices() {
        let (tx, mut reactive_rx) = start_store();
        tx.send(Event::DiscoveredGroups(vec![group("group", "Old name", &["a", "b"])])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(group_changed("group", Some("New name"), None)).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(*update.snapshot.groups["group"], group("group", "New name", &["a", "b"]));
    }

    #[tokio::test]
    async fn group_changed_with_only_devices_keeps_the_name() {
        let (tx, mut reactive_rx) = start_store();
        tx.send(Event::DiscoveredGroups(vec![group("group", "Group", &["a"])])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(group_changed("group", None, Some(&["a", "b"]))).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(*update.snapshot.groups["group"], group("group", "Group", &["a", "b"]));
    }

    #[tokio::test]
    async fn group_changed_keeps_the_revision_and_owner() {
        let (tx, mut reactive_rx) = start_store();
        let existing = Group { revision: 3, owner: Owner::Hearth, ..group("group", "Group", &["a"]) };
        tx.send(Event::DiscoveredGroups(vec![existing])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(group_changed("group", Some("Renamed"), None)).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        let stored = &update.snapshot.groups["group"];
        assert_eq!(stored.revision, 3);
        assert_eq!(stored.owner, Owner::Hearth);
    }

    #[tokio::test]
    async fn group_changed_leaves_other_groups_unchanged() {
        let (tx, mut reactive_rx) = start_store();
        tx.send(Event::DiscoveredGroups(vec![group("first", "First", &["a"]), group("second", "Second", &["b"])]))
            .await
            .unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(group_changed("first", Some("Renamed"), None)).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(*update.snapshot.groups["second"], group("second", "Second", &["b"]));
    }

    #[tokio::test]
    async fn group_changed_without_devices_removes_the_group() {
        let (tx, mut reactive_rx) = start_store();
        tx.send(Event::DiscoveredGroups(vec![group("group", "Group", &["a"])])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(group_changed("group", None, Some(&[]))).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert!(update.snapshot.groups.is_empty());
    }

    #[tokio::test]
    async fn group_changed_for_a_new_group_without_devices_creates_nothing() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(group_changed("group", Some("Group"), Some(&[]))).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert!(update.snapshot.groups.is_empty());
    }

    #[tokio::test]
    async fn partial_group_changed_for_an_unknown_group_is_ignored() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(group_changed("group", Some("Group"), None)).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();
        assert!(update.snapshot.groups.is_empty());

        tx.send(group_changed("group", None, Some(&["a"]))).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();
        assert!(update.snapshot.groups.is_empty());
    }

    #[tokio::test]
    async fn group_changed_without_an_owner_for_an_unknown_group_is_ignored() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(Event::GroupChanged(GroupChanged {
            id: "group".to_string(),
            name: Some("Group".to_string()),
            device_ids: Some(BTreeSet::from(["a".to_string()])),
            revision: None,
            external_id: None,
            owner: None,
        }))
        .await
        .unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert!(update.snapshot.groups.is_empty());
    }

    #[tokio::test]
    async fn group_removed_removes_only_that_group() {
        let (tx, mut reactive_rx) = start_store();
        tx.send(Event::DiscoveredGroups(vec![group("first", "First", &["a"]), group("second", "Second", &["b"])]))
            .await
            .unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(Event::GroupRemoved { group_id: "first".to_string() }).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.changed, None);
        assert_eq!(update.snapshot.groups.len(), 1);
        assert!(update.snapshot.groups.contains_key("second"));
    }

    #[tokio::test]
    async fn group_removed_for_an_unknown_group_changes_nothing() {
        let (tx, mut reactive_rx) = start_store();
        tx.send(Event::DiscoveredGroups(vec![group("group", "Group", &["a"])])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(Event::GroupRemoved { group_id: "unknown".to_string() }).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.groups.len(), 1);
    }

    fn zone_changed(id: &str, name: Option<&str>, device_ids: Option<&[&str]>) -> Event {
        Event::ZoneChanged(ZoneChanged {
            id: id.to_string(),
            name: name.map(str::to_string),
            group_ids: None,
            device_ids: device_ids.map(|ids| ids.iter().map(|id| id.to_string()).collect::<BTreeSet<_>>()),
            revision: None,
            external_id: None,
            owner: Some(Owner::Integration("hue")),
        })
    }

    fn zone_changed_with_external_id(id: &str, external_id: &str) -> Event {
        Event::ZoneChanged(ZoneChanged {
            id: id.to_string(),
            name: None,
            group_ids: None,
            device_ids: None,
            revision: None,
            external_id: Some(external_id.to_string()),
            owner: Some(Owner::Integration("hue")),
        })
    }

    #[tokio::test]
    async fn zone_changed_with_name_and_devices_creates_an_unknown_zone() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(zone_changed("zone", Some("Zone"), Some(&["a", "b"]))).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.changed, None);
        assert_eq!(update.snapshot.zones.len(), 1);
        assert_eq!(*update.snapshot.zones["zone"], zone("zone", "Zone", &["a", "b"]));
    }

    #[tokio::test]
    async fn zone_changed_creates_a_zone_with_the_external_id() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(Event::ZoneChanged(ZoneChanged {
            id: "zone".to_string(),
            name: Some("Zone".to_string()),
            group_ids: None,
            device_ids: Some(BTreeSet::from(["a".to_string(), "b".to_string()])),
            revision: None,
            external_id: Some("grouped-light".to_string()),
            owner: Some(Owner::Integration("hue")),
        }))
        .await
        .unwrap();
        let update = reactive_rx.recv().await.unwrap();

        let expected = Zone { external_id: Some("grouped-light".to_string()), ..zone("zone", "Zone", &["a", "b"]) };
        assert_eq!(*update.snapshot.zones["zone"], expected);
    }

    #[tokio::test]
    async fn zone_changed_without_an_external_id_keeps_the_existing_one() {
        let (tx, mut reactive_rx) = start_store();
        let existing = Zone { external_id: Some("grouped-light".to_string()), ..zone("zone", "Zone", &["a"]) };
        tx.send(Event::DiscoveredZones(vec![existing])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(zone_changed("zone", Some("Renamed"), None)).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.zones["zone"].external_id.as_deref(), Some("grouped-light"));
    }

    #[tokio::test]
    async fn zone_changed_with_an_external_id_replaces_the_existing_one() {
        let (tx, mut reactive_rx) = start_store();
        let existing = Zone { external_id: Some("old".to_string()), ..zone("zone", "Zone", &["a"]) };
        tx.send(Event::DiscoveredZones(vec![existing])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(zone_changed_with_external_id("zone", "new")).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.zones["zone"].external_id.as_deref(), Some("new"));
    }

    #[tokio::test]
    async fn zone_changed_with_only_a_name_keeps_the_devices() {
        let (tx, mut reactive_rx) = start_store();
        tx.send(Event::DiscoveredZones(vec![zone("zone", "Old name", &["a", "b"])])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(zone_changed("zone", Some("New name"), None)).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(*update.snapshot.zones["zone"], zone("zone", "New name", &["a", "b"]));
    }

    #[tokio::test]
    async fn zone_changed_with_only_devices_keeps_the_name() {
        let (tx, mut reactive_rx) = start_store();
        tx.send(Event::DiscoveredZones(vec![zone("zone", "Zone", &["a"])])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(zone_changed("zone", None, Some(&["a", "b"]))).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(*update.snapshot.zones["zone"], zone("zone", "Zone", &["a", "b"]));
    }

    #[tokio::test]
    async fn zone_changed_keeps_the_revision_and_owner() {
        let (tx, mut reactive_rx) = start_store();
        let existing = Zone { revision: 3, owner: Owner::Hearth, ..zone("zone", "Zone", &["a"]) };
        tx.send(Event::DiscoveredZones(vec![existing])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(zone_changed("zone", Some("Renamed"), None)).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        let stored = &update.snapshot.zones["zone"];
        assert_eq!(stored.revision, 3);
        assert_eq!(stored.owner, Owner::Hearth);
    }

    fn zone_changed_with_revision(id: &str, revision: u64) -> Event {
        Event::ZoneChanged(ZoneChanged {
            id: id.to_string(),
            name: None,
            group_ids: None,
            device_ids: None,
            revision: Some(revision),
            external_id: None,
            owner: Some(Owner::Integration("hue")),
        })
    }

    #[tokio::test]
    async fn zone_changed_with_a_revision_updates_the_revision_of_an_existing_zone() {
        let (tx, mut reactive_rx) = start_store_with_zones(vec![hearth_zone("zone", "Zone", &["a"])]);

        tx.send(zone_changed_with_revision("zone", 3)).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        let expected = Zone { revision: 3, ..hearth_zone("zone", "Zone", &["a"]) };
        assert_eq!(*update.snapshot.zones["zone"], expected);
    }

    #[tokio::test]
    async fn zone_changed_without_a_revision_keeps_the_existing_revision() {
        let initial = Zone { revision: 2, ..hearth_zone("zone", "Zone", &["a"]) };
        let (tx, mut reactive_rx) = start_store_with_zones(vec![initial]);

        tx.send(zone_changed("zone", Some("Renamed"), None)).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.zones["zone"].revision, 2);
        assert_eq!(update.snapshot.zones["zone"].name, "Renamed");
    }

    #[tokio::test]
    async fn zone_changed_ignores_the_revision_of_an_unknown_zone() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(Event::ZoneChanged(ZoneChanged {
            id: "zone".to_string(),
            name: Some("Zone".to_string()),
            group_ids: None,
            device_ids: Some(BTreeSet::from(["a".to_string()])),
            revision: Some(5),
            external_id: None,
            owner: Some(Owner::Integration("hue")),
        }))
        .await
        .unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.zones["zone"].revision, 0);
    }

    #[tokio::test]
    async fn zone_changed_with_groups_replaces_the_groups_of_an_existing_zone() {
        let initial = Zone { group_ids: BTreeSet::from(["g".to_string()]), ..hearth_zone("zone", "Zone", &["a"]) };
        let (tx, mut reactive_rx) = start_store_with_zones(vec![initial]);

        tx.send(Event::ZoneChanged(ZoneChanged {
            id: "zone".to_string(),
            name: None,
            group_ids: Some(BTreeSet::from(["h".to_string(), "i".to_string()])),
            device_ids: None,
            revision: None,
            external_id: None,
            owner: Some(Owner::Integration("hue")),
        }))
        .await
        .unwrap();
        let update = reactive_rx.recv().await.unwrap();

        let zone = &update.snapshot.zones["zone"];
        assert_eq!(zone.group_ids, BTreeSet::from(["h".to_string(), "i".to_string()]));
        assert_eq!(zone.device_ids, BTreeSet::from(["a".to_string()]));
    }

    #[tokio::test]
    async fn zone_changed_without_groups_keeps_the_existing_groups() {
        let initial = Zone { group_ids: BTreeSet::from(["g".to_string()]), ..hearth_zone("zone", "Zone", &["a"]) };
        let (tx, mut reactive_rx) = start_store_with_zones(vec![initial]);

        tx.send(zone_changed("zone", Some("Renamed"), Some(&["b"]))).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.zones["zone"].group_ids, BTreeSet::from(["g".to_string()]));
    }

    #[tokio::test]
    async fn zone_changed_with_a_revision_applies_the_name_groups_and_devices_too() {
        let (tx, mut reactive_rx) = start_store_with_zones(vec![hearth_zone("zone", "Zone", &["a"])]);

        tx.send(Event::ZoneChanged(ZoneChanged {
            id: "zone".to_string(),
            name: Some("Renamed".to_string()),
            group_ids: Some(BTreeSet::from(["g".to_string()])),
            device_ids: Some(BTreeSet::from(["b".to_string(), "c".to_string()])),
            revision: Some(1),
            external_id: None,
            owner: Some(Owner::Integration("hue")),
        }))
        .await
        .unwrap();
        let update = reactive_rx.recv().await.unwrap();

        let expected = Zone {
            revision: 1,
            group_ids: BTreeSet::from(["g".to_string()]),
            ..hearth_zone("zone", "Renamed", &["b", "c"])
        };
        assert_eq!(*update.snapshot.zones["zone"], expected);
    }

    #[tokio::test]
    async fn zone_changed_for_a_new_zone_without_groups_creates_a_zone_without_groups() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(zone_changed("zone", Some("Zone"), Some(&["a"]))).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert!(update.snapshot.zones["zone"].group_ids.is_empty());
    }

    #[tokio::test]
    async fn zone_changed_for_a_new_zone_creates_it_with_the_groups() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(Event::ZoneChanged(ZoneChanged {
            id: "zone".to_string(),
            name: Some("Zone".to_string()),
            group_ids: Some(BTreeSet::from(["g".to_string()])),
            device_ids: Some(BTreeSet::new()),
            revision: None,
            external_id: None,
            owner: Some(Owner::Integration("hue")),
        }))
        .await
        .unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.zones["zone"].group_ids, BTreeSet::from(["g".to_string()]));
    }

    #[tokio::test]
    async fn zone_changed_leaves_other_zones_and_the_groups_unchanged() {
        let (tx, mut reactive_rx) = start_store();
        tx.send(Event::DiscoveredZones(vec![zone("first", "First", &["a"]), zone("second", "Second", &["b"])]))
            .await
            .unwrap();
        reactive_rx.recv().await.unwrap();
        tx.send(Event::DiscoveredGroups(vec![group("first", "Group", &["a"])])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(zone_changed("first", Some("Renamed"), None)).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(*update.snapshot.zones["second"], zone("second", "Second", &["b"]));
        assert_eq!(*update.snapshot.groups["first"], group("first", "Group", &["a"]));
    }

    #[tokio::test]
    async fn zone_changed_without_devices_and_groups_removes_the_zone() {
        let (tx, mut reactive_rx) = start_store();
        tx.send(Event::DiscoveredZones(vec![zone("zone", "Zone", &["a"])])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(zone_changed("zone", None, Some(&[]))).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert!(update.snapshot.zones.is_empty());
    }

    #[tokio::test]
    async fn zone_changed_without_devices_keeps_a_zone_that_still_has_groups() {
        let (tx, mut reactive_rx) = start_store();
        let existing = Zone { group_ids: BTreeSet::from(["group".to_string()]), ..zone("zone", "Zone", &["a"]) };
        tx.send(Event::DiscoveredZones(vec![existing])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(zone_changed("zone", None, Some(&[]))).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        let expected = Zone { group_ids: BTreeSet::from(["group".to_string()]), ..zone("zone", "Zone", &[]) };
        assert_eq!(*update.snapshot.zones["zone"], expected);
    }

    #[tokio::test]
    async fn zone_changed_for_a_new_zone_without_devices_creates_nothing() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(zone_changed("zone", Some("Zone"), Some(&[]))).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert!(update.snapshot.zones.is_empty());
    }

    #[tokio::test]
    async fn partial_zone_changed_for_an_unknown_zone_is_ignored() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(zone_changed("zone", Some("Zone"), None)).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();
        assert!(update.snapshot.zones.is_empty());

        tx.send(zone_changed("zone", None, Some(&["a"]))).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();
        assert!(update.snapshot.zones.is_empty());
    }

    #[tokio::test]
    async fn zone_changed_without_an_owner_for_an_unknown_zone_is_ignored() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(Event::ZoneChanged(ZoneChanged {
            id: "zone".to_string(),
            name: Some("Zone".to_string()),
            group_ids: None,
            device_ids: Some(BTreeSet::from(["a".to_string()])),
            revision: None,
            external_id: None,
            owner: None,
        }))
        .await
        .unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert!(update.snapshot.zones.is_empty());
    }

    #[tokio::test]
    async fn zone_removed_removes_only_that_zone() {
        let (tx, mut reactive_rx) = start_store();
        tx.send(Event::DiscoveredZones(vec![zone("first", "First", &["a"]), zone("second", "Second", &["b"])]))
            .await
            .unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(Event::ZoneRemoved { zone_id: "first".to_string() }).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.changed, None);
        assert_eq!(update.snapshot.zones.len(), 1);
        assert!(update.snapshot.zones.contains_key("second"));
    }

    #[tokio::test]
    async fn zone_removed_for_an_unknown_zone_changes_nothing() {
        let (tx, mut reactive_rx) = start_store();
        tx.send(Event::DiscoveredZones(vec![zone("zone", "Zone", &["a"])])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(Event::ZoneRemoved { zone_id: "unknown".to_string() }).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.zones.len(), 1);
    }

    #[tokio::test]
    async fn zone_removed_leaves_a_group_with_the_same_id() {
        let (tx, mut reactive_rx) = start_store();
        tx.send(Event::DiscoveredGroups(vec![group("same", "Group", &["a"])])).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(Event::ZoneRemoved { zone_id: "same".to_string() }).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(update.snapshot.groups.len(), 1);
    }

    #[tokio::test]
    async fn property_change_is_persisted_in_the_store() {
        let (tx, rx) = channel::<Event>(8);
        let (mut store, _reactive_rx) = Store::new(rx, vec![], vec![], event_log());
        let mut notifier = store.notifier();

        tokio::spawn(async move {
            store.listen().await;
        });

        // Discover the device whose "on" property is false
        let device = DeviceBuilder::new("device").with_boolean_property("on", false).build();
        tx.send(Event::DiscoveredDevices(vec![device])).await.unwrap();
        notifier.changed().await.unwrap();

        // Flip the property to true
        tx.send(Event::BooleanPropertyChanged {
            device_id: "device".to_string(),
            property_id: PropertyLocator::Name("on".to_string()),
            value: true,
            initiated_by: InitiatedBy::Hearth(DispatchId::new()),
            at: at(),
            device_reached: true,
        })
        .await
        .unwrap();
        notifier.changed().await.unwrap();

        let snapshot = notifier.borrow().clone();
        let device = snapshot.devices.get("device").expect("device should exist in snapshot");
        let on_property = device.get_property::<BooleanProperty>("on").expect("property should exist");

        assert!(on_property.value(), "expected the store snapshot to reflect the property change");
        assert_eq!(on_property.changed_at(), Some(at()));
        assert_eq!(device.last_seen, Some(at()));
    }

    #[tokio::test]
    async fn property_change_is_sent_to_the_event_log() {
        let dispatch_id = DispatchId::new();
        let (tx, rx) = channel::<Event>(8);
        let (event_log, mut event_log_rx) = channel::<EventLogMessage>(8);
        let (mut store, _reactive_rx) = Store::new(rx, vec![], vec![], event_log);

        tokio::spawn(async move {
            store.listen().await;
        });

        let device = DeviceBuilder::new("device").with_boolean_property("on", false).build();
        tx.send(Event::DiscoveredDevices(vec![device])).await.unwrap();
        tx.send(Event::BooleanPropertyChanged {
            device_id: "device".to_string(),
            property_id: PropertyLocator::Name("on".to_string()),
            value: true,
            initiated_by: InitiatedBy::Hearth(dispatch_id),
            at: at(),
            device_reached: true,
        })
        .await
        .unwrap();

        let Some(EventLogMessage::PropertyChanged {
            at: changed_at,
            device_id,
            property_id,
            old_value,
            new_value,
            initiated_by,
        }) = event_log_rx.recv().await
        else {
            panic!("expected a property change");
        };
        assert_eq!(changed_at, at());
        assert_eq!(device_id, "device");
        assert_eq!(property_id, "on");
        assert_eq!(old_value, Some(PropertyValue::Boolean(false)));
        assert_eq!(new_value, Some(PropertyValue::Boolean(true)));
        assert_eq!(initiated_by, InitiatedBy::Hearth(dispatch_id));
    }

    #[tokio::test]
    async fn unchanged_property_is_not_sent_to_the_event_log() {
        let (tx, rx) = channel::<Event>(8);
        let (event_log, mut event_log_rx) = channel::<EventLogMessage>(8);
        let (mut store, _reactive_rx) = Store::new(rx, vec![], vec![], event_log);
        let mut notifier = store.notifier();

        tokio::spawn(async move {
            store.listen().await;
        });

        let device = DeviceBuilder::new("device").with_boolean_property("on", false).build();
        tx.send(Event::DiscoveredDevices(vec![device])).await.unwrap();
        notifier.changed().await.unwrap();
        tx.send(Event::BooleanPropertyChanged {
            device_id: "device".to_string(),
            property_id: PropertyLocator::Name("on".to_string()),
            value: false,
            initiated_by: InitiatedBy::External,
            at: at(),
            device_reached: true,
        })
        .await
        .unwrap();
        notifier.changed().await.unwrap();

        // The store sends to the event log before it publishes the snapshot
        assert!(event_log_rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn reactive_updates_are_never_merged_even_under_back_to_back_events() {
        let dispatch_id = DispatchId::new();
        // Regression test: every event must produce its own reactive update, in
        // order, with no merging/dropping - even when several events are sent
        // before the store has a chance to process the first one.
        let (tx, rx) = channel::<Event>(8);
        let (mut store, mut reactive_rx) = Store::new(rx, vec![], vec![], event_log());

        tokio::spawn(async move {
            store.listen().await;
        });

        let device = DeviceBuilder::new("device")
            .with_boolean_property("on", false)
            .with_boolean_property("motion", false)
            .build();
        tx.send(Event::DiscoveredDevices(vec![device])).await.unwrap();

        // Sent back-to-back, without awaiting a reactive update in between
        tx.send(Event::BooleanPropertyChanged {
            device_id: "device".to_string(),
            property_id: PropertyLocator::Name("on".to_string()),
            value: true,
            initiated_by: InitiatedBy::Hearth(dispatch_id),
            at: at(),
            device_reached: false,
        })
        .await
        .unwrap();
        tx.send(Event::BooleanPropertyChanged {
            device_id: "device".to_string(),
            property_id: PropertyLocator::Name("motion".to_string()),
            value: true,
            initiated_by: InitiatedBy::Hearth(dispatch_id),
            at: at(),
            device_reached: false,
        })
        .await
        .unwrap();

        let discovered = reactive_rx.recv().await.expect("expected a reactive update for device discovery");
        assert_eq!(discovered.changed, None);

        let first = reactive_rx.recv().await.expect("expected a reactive update for the first property change");
        assert_eq!(
            first.changed,
            Some(PropertyChange {
                device_id: "device".to_string(),
                property_id: "on".to_string(),
                initiated_by: InitiatedBy::Hearth(dispatch_id)
            })
        );

        let second = reactive_rx.recv().await.expect("expected a reactive update for the second property change");
        assert_eq!(
            second.changed,
            Some(PropertyChange {
                device_id: "device".to_string(),
                property_id: "motion".to_string(),
                initiated_by: InitiatedBy::Hearth(dispatch_id)
            })
        );
    }

    #[tokio::test]
    async fn reactive_update_reports_no_change_when_the_event_is_rejected() {
        let (tx, rx) = channel::<Event>(8);
        let (mut store, mut reactive_rx) = Store::new(rx, vec![], vec![], event_log());

        tokio::spawn(async move {
            store.listen().await;
        });

        // No device named "unknown" exists, so the reducer rejects this event
        tx.send(Event::BooleanPropertyChanged {
            device_id: "unknown".to_string(),
            property_id: PropertyLocator::Name("on".to_string()),
            value: true,
            initiated_by: InitiatedBy::Hearth(DispatchId::new()),
            at: at(),
            device_reached: false,
        })
        .await
        .unwrap();

        let update = reactive_rx.recv().await.expect("expected a reactive update even for a rejected event");
        assert_eq!(update.changed, None, "a rejected event must not be reported as a property change");
    }

    #[tokio::test]
    async fn reactive_updates_survive_filling_the_channel_beyond_capacity() {
        let dispatch_id = DispatchId::new();
        // Regression test for the channel's core promise: even once the reactive
        // channel (REACTIVE_CHANNEL_CAPACITY slots) fills up completely because the
        // consumer is falling behind, Store::listen just blocks until there's room -
        // no update is ever dropped or merged, and order is preserved.
        let num_events = REACTIVE_CHANNEL_CAPACITY * 2;
        let (tx, rx) = channel::<Event>(num_events + 8);
        let (mut store, mut reactive_rx) = Store::new(rx, vec![], vec![], event_log());

        tokio::spawn(async move {
            store.listen().await;
        });

        let device = DeviceBuilder::new("device").with_boolean_property("on", false).build();
        tx.send(Event::DiscoveredDevices(vec![device])).await.unwrap();

        // Queue well past the reactive channel's capacity before consuming anything
        for i in 0..num_events {
            tx.send(Event::BooleanPropertyChanged {
                device_id: "device".to_string(),
                property_id: PropertyLocator::Name("on".to_string()),
                value: i % 2 == 0,
                initiated_by: InitiatedBy::Hearth(dispatch_id),
                at: at(),
                device_reached: false,
            })
            .await
            .unwrap();
        }

        let discovered = reactive_rx.recv().await.expect("expected the discovery update");
        assert_eq!(discovered.changed, None);

        for i in 0..num_events {
            let update =
                reactive_rx.recv().await.expect("expected every queued event to eventually arrive, none dropped");
            let value =
                update.snapshot.devices.get("device").unwrap().get_property::<BooleanProperty>("on").unwrap().value();
            assert_eq!(
                value,
                i % 2 == 0,
                "update #{i} must reflect its own event's value, not a later one merged into it"
            );
        }
    }

    /// Starts a store with a client subscribed to its device updates
    fn start_store_with_client() -> (Sender<Event>, Receiver<ReactiveUpdate>, broadcast::Receiver<DeviceUpdate>) {
        let (tx, rx) = channel::<Event>(8);
        let (mut store, reactive_rx) = Store::new(rx, vec![], vec![], event_log());
        let updates_rx = store.updates();
        tokio::spawn(async move {
            store.listen().await;
        });
        (tx, reactive_rx, updates_rx)
    }

    /// Sends the event and waits until the store processed it, the device update is sent before the reactive update
    async fn process(tx: &Sender<Event>, reactive_rx: &mut Receiver<ReactiveUpdate>, event: Event) {
        tx.send(event).await.unwrap();
        reactive_rx.recv().await.expect("expected a reactive update");
    }

    fn discovered_device(on: bool) -> Event {
        Event::DiscoveredDevices(vec![DeviceBuilder::new("device").with_boolean_property("on", on).build()])
    }

    fn turn_on(value: bool) -> Event {
        Event::BooleanPropertyChanged {
            device_id: "device".to_string(),
            property_id: PropertyLocator::Name("on".to_string()),
            value,
            initiated_by: InitiatedBy::Device,
            at: at(),
            device_reached: false,
        }
    }

    fn report_reached_on(value: bool) -> Event {
        Event::BooleanPropertyChanged {
            device_id: "device".to_string(),
            property_id: PropertyLocator::Name("on".to_string()),
            value,
            initiated_by: InitiatedBy::Device,
            at: at(),
            device_reached: true,
        }
    }

    #[tokio::test]
    async fn discovered_devices_are_sent_to_clients() {
        let (tx, mut reactive_rx, mut updates_rx) = start_store_with_client();

        process(&tx, &mut reactive_rx, discovered_device(false)).await;

        assert!(matches!(updates_rx.try_recv(), Ok(DeviceUpdate::SnapshotChanged)));
    }

    #[tokio::test]
    async fn reconciled_devices_are_sent_to_clients_without_a_property_change() {
        let (tx, mut reactive_rx, mut updates_rx) = start_store_with_client();
        let device = Device { controller_id: Some("hue"), ..DeviceBuilder::new("device").build() };

        let discovery = Discovery { devices: vec![device], groups: vec![], zones: vec![], gateways: vec![] };

        tx.send(Event::IntegrationReconciled { integration_id: "hue", discovery }).await.unwrap();

        let update = reactive_rx.recv().await.expect("expected a reactive update");
        assert!(update.snapshot.devices.contains_key("device"));
        assert_eq!(update.changed, None, "reconciled changes must not run reactive flows");
        assert!(matches!(updates_rx.try_recv(), Ok(DeviceUpdate::SnapshotChanged)));
    }

    #[tokio::test]
    async fn discovered_gateways_are_sent_to_clients() {
        let (tx, mut reactive_rx, mut updates_rx) = start_store_with_client();

        let event = Event::DiscoveredGateways { integration_id: "hue", gateways: vec![gateway("bridge")] };
        process(&tx, &mut reactive_rx, event).await;

        assert!(matches!(updates_rx.try_recv(), Ok(DeviceUpdate::SnapshotChanged)));
    }

    fn software_version_changed(device_id: &str) -> Event {
        Event::SoftwareVersionChanged { device_id: device_id.to_string(), software_version: "2.0".to_string() }
    }

    #[tokio::test]
    async fn software_version_changed_updates_the_device_and_is_sent_to_clients() {
        let (tx, mut reactive_rx, mut updates_rx) = start_store_with_client();
        process(&tx, &mut reactive_rx, discovered_device(false)).await;
        updates_rx.try_recv().unwrap();

        tx.send(software_version_changed("device")).await.unwrap();

        let update = reactive_rx.recv().await.expect("expected a reactive update");
        assert_eq!(update.snapshot.devices["device"].software_version.as_deref(), Some("2.0"));
        assert_eq!(update.changed, None, "a software version must not run reactive flows");
        assert!(matches!(updates_rx.try_recv(), Ok(DeviceUpdate::SnapshotChanged)));
    }

    #[tokio::test]
    async fn software_version_changed_ignores_an_unknown_device() {
        let (tx, mut reactive_rx) = start_store();
        tx.send(discovered_device(false)).await.unwrap();
        reactive_rx.recv().await.unwrap();

        tx.send(software_version_changed("unknown")).await.unwrap();

        let update = reactive_rx.recv().await.expect("expected a reactive update");
        assert_eq!(update.snapshot.devices.keys().collect::<Vec<_>>(), ["device"]);
        assert_eq!(update.snapshot.devices["device"].software_version, None);
    }

    #[tokio::test]
    async fn integration_reconciled_reconciles_the_groups_and_zones() {
        let (tx, mut reactive_rx) = start_store_with(
            vec![hearth_group("hearth", "Hearth", &["a"]), group("removed", "Removed", &["a"])],
            vec![hearth_zone("hearth", "Hearth", &["a"]), zone("removed", "Removed", &["a"])],
        );
        let discovery = Discovery {
            devices: vec![],
            groups: vec![group("added", "Added", &["a"])],
            zones: vec![zone("added", "Added", &["a"])],
            gateways: vec![],
        };

        tx.send(Event::IntegrationReconciled { integration_id: "hue", discovery }).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        let group_ids: BTreeSet<_> = update.snapshot.groups.keys().map(String::as_str).collect();
        let zone_ids: BTreeSet<_> = update.snapshot.zones.keys().map(String::as_str).collect();
        assert_eq!(group_ids, BTreeSet::from(["added", "hearth"]));
        assert_eq!(zone_ids, BTreeSet::from(["added", "hearth"]));
    }

    fn gateway(id: &str) -> Gateway {
        Gateway {
            id: id.to_string(),
            name: "Bridge".to_string(),
            manufacturer: "Signify Netherlands B.V.".to_string(),
            model_id: "BSB002".to_string(),
            product_name: "Hue Bridge".to_string(),
            software_version: Some("1.68.1968096020".to_string()),
            address: Some("192.168.1.150".to_string()),
        }
    }

    fn gateway_ids(snapshot: &StoreSnapshot, integration_id: &str) -> Vec<String> {
        snapshot.gateways[integration_id].iter().map(|gateway| gateway.id.clone()).collect()
    }

    #[tokio::test]
    async fn discovered_gateways_are_registered_per_integration() {
        let (tx, mut reactive_rx) = start_store();

        tx.send(Event::DiscoveredGateways { integration_id: "hue", gateways: vec![gateway("bridge")] }).await.unwrap();
        tx.send(Event::DiscoveredGateways { integration_id: "shelly", gateways: vec![] }).await.unwrap();
        reactive_rx.recv().await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(gateway_ids(&update.snapshot, "hue"), ["bridge"]);
        assert!(gateway_ids(&update.snapshot, "shelly").is_empty());
        assert_eq!(update.changed, None, "a gateway must not run reactive flows");
    }

    #[tokio::test]
    async fn integration_reconciled_replaces_only_the_gateways_of_the_integration() {
        let (tx, mut reactive_rx) = start_store();
        tx.send(Event::DiscoveredGateways { integration_id: "hue", gateways: vec![gateway("old")] }).await.unwrap();
        tx.send(Event::DiscoveredGateways { integration_id: "other", gateways: vec![gateway("other")] }).await.unwrap();
        reactive_rx.recv().await.unwrap();
        reactive_rx.recv().await.unwrap();
        let discovery = Discovery { devices: vec![], groups: vec![], zones: vec![], gateways: vec![gateway("new")] };

        tx.send(Event::IntegrationReconciled { integration_id: "hue", discovery }).await.unwrap();
        let update = reactive_rx.recv().await.unwrap();

        assert_eq!(gateway_ids(&update.snapshot, "hue"), ["new"]);
        assert_eq!(gateway_ids(&update.snapshot, "other"), ["other"]);
    }

    #[tokio::test]
    async fn property_change_is_sent_to_clients_with_the_changed_device() {
        let (tx, mut reactive_rx, mut updates_rx) = start_store_with_client();
        process(&tx, &mut reactive_rx, discovered_device(false)).await;
        updates_rx.try_recv().unwrap();

        process(&tx, &mut reactive_rx, turn_on(true)).await;

        let Ok(DeviceUpdate::PropertyChanged { device, changed }) = updates_rx.try_recv() else {
            panic!("expected a property change");
        };
        assert_eq!(
            changed,
            PropertyChange {
                device_id: "device".to_string(),
                property_id: "on".to_string(),
                initiated_by: InitiatedBy::Device
            }
        );
        let on = device.get_property::<BooleanProperty>("on").unwrap().value();
        assert!(on, "expected the device to contain the new value");
    }

    #[tokio::test]
    async fn property_change_of_a_reached_device_is_only_sent_as_a_property_change() {
        let (tx, mut reactive_rx, mut updates_rx) = start_store_with_client();
        process(&tx, &mut reactive_rx, discovered_device(false)).await;
        updates_rx.try_recv().unwrap();

        process(&tx, &mut reactive_rx, report_reached_on(true)).await;

        assert!(matches!(updates_rx.try_recv(), Ok(DeviceUpdate::PropertyChanged { .. })));
        assert!(matches!(updates_rx.try_recv(), Err(broadcast::error::TryRecvError::Empty)));
    }

    #[tokio::test]
    async fn same_value_of_a_reached_device_is_sent_to_clients_as_seen() {
        let (tx, mut reactive_rx, mut updates_rx) = start_store_with_client();
        process(&tx, &mut reactive_rx, discovered_device(false)).await;
        updates_rx.try_recv().unwrap();

        process(&tx, &mut reactive_rx, report_reached_on(false)).await;

        assert!(matches!(
            updates_rx.try_recv(),
            Ok(DeviceUpdate::DeviceSeen { device_id, last_seen }) if device_id == "device" && last_seen == at()
        ));
    }

    #[tokio::test]
    async fn device_seen_again_at_the_same_time_is_not_sent_to_clients() {
        let (tx, mut reactive_rx, mut updates_rx) = start_store_with_client();
        process(&tx, &mut reactive_rx, discovered_device(false)).await;
        process(&tx, &mut reactive_rx, report_reached_on(false)).await;
        updates_rx.try_recv().unwrap();
        updates_rx.try_recv().unwrap();

        process(&tx, &mut reactive_rx, report_reached_on(false)).await;

        assert!(matches!(updates_rx.try_recv(), Err(broadcast::error::TryRecvError::Empty)));
    }

    #[tokio::test]
    async fn same_value_of_an_unreached_device_is_not_sent_to_clients() {
        let (tx, mut reactive_rx, mut updates_rx) = start_store_with_client();
        process(&tx, &mut reactive_rx, discovered_device(false)).await;
        updates_rx.try_recv().unwrap();

        process(&tx, &mut reactive_rx, turn_on(false)).await;

        assert!(matches!(updates_rx.try_recv(), Err(broadcast::error::TryRecvError::Empty)));
    }

    #[tokio::test]
    async fn rejected_property_change_is_not_sent_to_clients() {
        let (tx, mut reactive_rx, mut updates_rx) = start_store_with_client();

        // No device exists, so the reducer rejects this event
        process(&tx, &mut reactive_rx, turn_on(true)).await;

        assert!(matches!(updates_rx.try_recv(), Err(broadcast::error::TryRecvError::Empty)));
    }

    #[tokio::test]
    async fn group_created_is_not_sent_to_clients() {
        let (tx, mut reactive_rx, mut updates_rx) = start_store_with_client();

        process(&tx, &mut reactive_rx, Event::GroupCreated(hearth_group("group", "Group", &["a"]))).await;

        assert!(matches!(updates_rx.try_recv(), Err(broadcast::error::TryRecvError::Empty)));
    }

    #[tokio::test]
    async fn zone_created_is_not_sent_to_clients() {
        let (tx, mut reactive_rx, mut updates_rx) = start_store_with_client();

        process(&tx, &mut reactive_rx, Event::ZoneCreated(hearth_zone("zone", "Zone", &["a"]))).await;

        assert!(matches!(updates_rx.try_recv(), Err(broadcast::error::TryRecvError::Empty)));
    }

    #[tokio::test]
    async fn device_update_is_sent_after_the_snapshot_is_published() {
        // A client that reads the snapshot after receiving an update must see that update in it
        let (tx, rx) = channel::<Event>(8);
        let (mut store, _reactive_rx) = Store::new(rx, vec![], vec![], event_log());
        let notifier = store.notifier();
        let mut updates_rx = store.updates();
        tokio::spawn(async move {
            store.listen().await;
        });

        tx.send(discovered_device(false)).await.unwrap();
        updates_rx.recv().await.unwrap();

        assert!(notifier.borrow().devices.contains_key("device"));
    }

    #[tokio::test]
    async fn store_processes_events_without_clients() {
        let (tx, mut reactive_rx) = start_store();

        process(&tx, &mut reactive_rx, discovered_device(false)).await;
        tx.send(turn_on(true)).await.unwrap();

        let update = reactive_rx.recv().await.expect("expected the store to keep running without clients");
        assert!(update.changed.is_some());
    }

    #[tokio::test]
    async fn slow_client_does_not_block_the_store() {
        let num_events = UPDATES_CHANNEL_CAPACITY * 2;
        let (tx, rx) = channel::<Event>(num_events + 8);
        let (mut store, mut reactive_rx) = Store::new(rx, vec![], vec![], event_log());
        // Never read until all events are processed
        let mut updates_rx = store.updates();
        tokio::spawn(async move {
            store.listen().await;
        });

        tx.send(discovered_device(false)).await.unwrap();
        for i in 0..num_events {
            tx.send(turn_on(i % 2 == 0)).await.unwrap();
        }
        for _ in 0..=num_events {
            reactive_rx.recv().await.expect("expected the store to process every event");
        }

        let skipped = (num_events + 1 - UPDATES_CHANNEL_CAPACITY) as u64;
        assert!(matches!(updates_rx.recv().await, Err(broadcast::error::RecvError::Lagged(n)) if n == skipped));
    }
}
