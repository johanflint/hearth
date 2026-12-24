use crate::domain::Gateway;
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct GatewayView {
    id: String,
    name: String,
    manufacturer: String,
    model_id: String,
    product_name: String,
    software_version: Option<String>,
    address: Option<String>,
}

impl From<&Gateway> for GatewayView {
    fn from(gateway: &Gateway) -> Self {
        GatewayView {
            id: gateway.id.clone(),
            name: gateway.name.clone(),
            manufacturer: gateway.manufacturer.clone(),
            model_id: gateway.model_id.clone(),
            product_name: gateway.product_name.clone(),
            software_version: gateway.software_version.clone(),
            address: gateway.address.clone(),
        }
    }
}
