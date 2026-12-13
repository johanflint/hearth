use crate::domain::controller::Controller;
use crate::domain::integration::Integration;
use std::collections::HashMap;
use std::ops::Deref;
use std::sync::{Arc, LazyLock, RwLock};

static CONTROLLER_REGISTRY: LazyLock<RwLock<HashMap<&'static str, Arc<RegisteredController>>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

pub fn register(integration: &dyn Integration) {
    let id = integration.id();
    let registered = Arc::new(RegisteredController { id, controller: integration.controller() });
    CONTROLLER_REGISTRY.write().unwrap().insert(id, registered);
}

pub fn get(id: &str) -> Option<Arc<RegisteredController>> {
    CONTROLLER_REGISTRY.read().unwrap().get(id).cloned()
}

#[cfg(test)]
pub fn register_controller(id: &'static str, controller: Arc<dyn Controller>) {
    CONTROLLER_REGISTRY.write().unwrap().insert(id, Arc::new(RegisteredController::new(id, controller)));
}

/// A controller with the id of the integration it belongs to. Only the registry creates these.
#[derive(Debug)]
pub struct RegisteredController {
    id: &'static str,
    controller: Arc<dyn Controller>,
}

impl RegisteredController {
    pub fn id(&self) -> &'static str {
        self.id
    }

    #[cfg(test)]
    pub fn new(id: &'static str, controller: Arc<dyn Controller>) -> Self {
        Self { id, controller }
    }
}

impl Deref for RegisteredController {
    type Target = dyn Controller;

    fn deref(&self) -> &Self::Target {
        self.controller.as_ref()
    }
}
