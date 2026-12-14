#[derive(Copy, Clone, PartialEq, Debug)]
pub enum Owner {
    /// Owned by Hearth
    Hearth,
    /// Owned by the integration with this id
    Integration(&'static str),
}
