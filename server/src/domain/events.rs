use crate::domain::device::Device;
use crate::domain::property::{CartesianCoordinate, Gamut, PropertyLocator};
use crate::domain::{Discovery, DispatchId, Gateway, Group, Number, Owner, Zone};
use chrono::{DateTime, Utc};
use std::collections::BTreeSet;

#[derive(PartialEq, Debug)]
pub enum Event {
    DiscoveredDevices(Vec<Device>),
    IntegrationReconciled {
        integration_id: &'static str,
        discovery: Discovery,
    },
    BooleanPropertyChanged {
        device_id: String,
        property_id: PropertyLocator,
        value: bool,
        initiated_by: InitiatedBy,
        /// When the report was received
        at: DateTime<Utc>,
        /// Whether the report proves that the device was reached
        device_reached: bool,
    },
    ColorPropertyChanged {
        device_id: String,
        property_id: PropertyLocator,
        xy: CartesianCoordinate,
        gamut: Option<Gamut>,
        initiated_by: InitiatedBy,
        /// When the report was received
        at: DateTime<Utc>,
        /// Whether the report proves that the device was reached
        device_reached: bool,
    },
    DateTimePropertyChanged {
        device_id: String,
        property_id: PropertyLocator,
        value: Option<DateTime<Utc>>,
        initiated_by: InitiatedBy,
        /// When the report was received
        at: DateTime<Utc>,
        /// Whether the report proves that the device was reached
        device_reached: bool,
    },
    NumberPropertyChanged {
        device_id: String,
        property_id: PropertyLocator,
        value: Option<Number>,
        initiated_by: InitiatedBy,
        /// When the report was received
        at: DateTime<Utc>,
        /// Whether the report proves that the device was reached
        device_reached: bool,
    },
    EnumPropertyChanged {
        device_id: String,
        property_id: PropertyLocator,
        value: Option<String>,
        initiated_by: InitiatedBy,
        /// When the report was received
        at: DateTime<Utc>,
        /// Whether the report proves that the device was reached
        device_reached: bool,
    },
    SoftwareVersionChanged {
        device_id: String,
        software_version: String,
    },
    DiscoveredGroups(Vec<Group>),
    GroupCreated(Group),
    GroupChanged(GroupChanged),
    GroupRemoved {
        group_id: String,
    },
    DiscoveredZones(Vec<Zone>),
    ZoneCreated(Zone),
    ZoneChanged(ZoneChanged),
    ZoneRemoved {
        zone_id: String,
    },
    /// Unlike devices, groups and zones, gateways don't know their integration
    DiscoveredGateways {
        integration_id: &'static str,
        gateways: Vec<Gateway>,
    },
}

impl Event {
    /// The device that this event proves was reached, if any
    pub fn reached_device_id(&self) -> Option<&str> {
        match self {
            Event::BooleanPropertyChanged { device_id, device_reached, .. }
            | Event::ColorPropertyChanged { device_id, device_reached, .. }
            | Event::DateTimePropertyChanged { device_id, device_reached, .. }
            | Event::NumberPropertyChanged { device_id, device_reached, .. }
            | Event::EnumPropertyChanged { device_id, device_reached, .. } => {
                device_reached.then_some(device_id.as_str())
            }
            Event::DiscoveredDevices(_)
            | Event::IntegrationReconciled { .. }
            | Event::SoftwareVersionChanged { .. }
            | Event::DiscoveredGroups(_)
            | Event::GroupCreated(_)
            | Event::GroupChanged(_)
            | Event::GroupRemoved { .. }
            | Event::DiscoveredZones(_)
            | Event::ZoneCreated(_)
            | Event::ZoneChanged(_)
            | Event::ZoneRemoved { .. }
            | Event::DiscoveredGateways { .. } => None,
        }
    }
}

#[derive(Copy, Clone, PartialEq, Debug)]
pub enum InitiatedBy {
    /// Hearth initiated, as part of the dispatch
    Hearth(DispatchId),
    /// User initiated outside of Hearth
    External,
    /// The device corrected its own reported state, nobody changed it
    Device,
}

#[derive(PartialEq, Debug)]
pub struct GroupChanged {
    pub id: String,
    pub name: Option<String>,
    pub device_ids: Option<BTreeSet<String>>,
    pub revision: Option<u64>,
    pub owner: Option<Owner>,
    pub external_id: Option<String>,
}

#[derive(PartialEq, Debug)]
pub struct ZoneChanged {
    pub id: String,
    pub name: Option<String>,
    pub group_ids: Option<BTreeSet<String>>,
    pub device_ids: Option<BTreeSet<String>>,
    pub revision: Option<u64>,
    pub owner: Option<Owner>,
    pub external_id: Option<String>,
}
