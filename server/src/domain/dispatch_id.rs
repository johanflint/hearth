use std::fmt::{Display, Formatter};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DispatchId(Uuid);

impl DispatchId {
    pub fn new() -> Self {
        DispatchId(Uuid::now_v7())
    }
}

impl Display for DispatchId {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
