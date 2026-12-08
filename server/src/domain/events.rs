use crate::domain::device::Device;
use crate::domain::property::{CartesianCoordinate, Gamut, PropertyLocator};
use crate::domain::{Group, Number, Zone};
use chrono::{DateTime, Utc};
use std::collections::BTreeSet;

#[derive(PartialEq, Debug)]
pub enum Event {
    DiscoveredDevices(Vec<Device>),
    BooleanPropertyChanged {
        device_id: String,
        property_id: PropertyLocator,
        value: bool,
        initiated_by: InitiatedBy,
        /// When the device was reached, `None` when the report doesn't prove contact
        seen_at: Option<DateTime<Utc>>,
    },
    ColorPropertyChanged {
        device_id: String,
        property_id: PropertyLocator,
        xy: CartesianCoordinate,
        gamut: Option<Gamut>,
        initiated_by: InitiatedBy,
        /// When the device was reached, `None` when the report doesn't prove contact
        seen_at: Option<DateTime<Utc>>,
    },
    DateTimePropertyChanged {
        device_id: String,
        property_id: PropertyLocator,
        value: Option<DateTime<Utc>>,
        initiated_by: InitiatedBy,
        /// When the device was reached, `None` when the report doesn't prove contact
        seen_at: Option<DateTime<Utc>>,
    },
    NumberPropertyChanged {
        device_id: String,
        property_id: PropertyLocator,
        value: Option<Number>,
        initiated_by: InitiatedBy,
        /// When the device was reached, `None` when the report doesn't prove contact
        seen_at: Option<DateTime<Utc>>,
    },
    EnumPropertyChanged {
        device_id: String,
        property_id: PropertyLocator,
        value: Option<String>,
        initiated_by: InitiatedBy,
        /// When the device was reached, `None` when the report doesn't prove contact
        seen_at: Option<DateTime<Utc>>,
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
}

#[derive(Copy, Clone, PartialEq, Debug)]
pub enum InitiatedBy {
    Hearth,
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
    pub external_id: Option<String>,
}

#[derive(PartialEq, Debug)]
pub struct ZoneChanged {
    pub id: String,
    pub name: Option<String>,
    pub group_ids: Option<BTreeSet<String>>,
    pub device_ids: Option<BTreeSet<String>>,
    pub revision: Option<u64>,
    pub external_id: Option<String>,
}
