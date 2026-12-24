use crate::api::devices::claim_view::ClaimView;
use crate::api::devices::device_type_view::DeviceTypeView;
use crate::api::devices::property_view::PropertyView;
use crate::claim_registry::HeldClaim;
use crate::domain::Device;
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::sync::Arc;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DeviceView {
    pub id: String,
    pub integration_id: Option<&'static str>,
    pub r#type: DeviceTypeView,
    pub manufacturer: String,
    pub model_id: String,
    pub product_name: String,
    pub software_version: Option<String>,
    pub name: String,
    pub claimable: bool,
    pub claim: Option<ClaimView>,
    pub properties: Vec<PropertyView>,
    pub last_seen: Option<DateTime<Utc>>,
}

impl DeviceView {
    pub(super) fn new(device: Arc<Device>, claim: Option<HeldClaim>) -> Self {
        let mut properties: Vec<_> = device.properties.values().map(|p| PropertyView::from(p.as_ref())).collect();
        properties.sort_by(|a, b| a.name.cmp(&b.name));
        Self {
            id: device.id.clone(),
            integration_id: device.controller_id,
            r#type: (&device.r#type).into(),
            manufacturer: device.manufacturer.clone(),
            model_id: device.model_id.clone(),
            product_name: device.product_name.clone(),
            software_version: device.software_version.clone(),
            name: device.name.clone(),
            claimable: device.claimable,
            claim: claim.map(ClaimView::from),
            properties,
            last_seen: device.last_seen,
        }
    }
}
