/// A hub or bridge between Hearth and the devices of an integration, like the Hue bridge
#[derive(Debug, PartialEq)]
pub struct Gateway {
    pub id: String,
    pub name: String,
    pub manufacturer: String,
    pub model_id: String,
    pub product_name: String,
    pub software_version: Option<String>,
    pub address: Option<String>,
}
