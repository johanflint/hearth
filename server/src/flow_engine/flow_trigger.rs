use crate::store::PropertyChange;

/// What made a flow run
#[derive(Clone, Debug, PartialEq)]
pub enum FlowTrigger {
    /// The schedule of the flow fired
    Schedule,
    /// The store changed, with the property that changed if it was a property
    StoreChange(Option<PropertyChange>),
    /// The flow woke up from a sleep and continues at the node
    Wake { node_id: String },
}

impl FlowTrigger {
    pub fn changed(&self) -> Option<&PropertyChange> {
        match self {
            FlowTrigger::StoreChange(changed) => changed.as_ref(),
            FlowTrigger::Schedule | FlowTrigger::Wake { .. } => None,
        }
    }
}
