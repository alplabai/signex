//! Where a library symbol puts its designator and value (#4157).

use super::Point;

/// The designator and value spots a library symbol stores, in symbol-local
/// millimetres (y-up, the space of the body's pins and graphics): the
/// top-left corner of the text, as the Symbol Editor draws it. A placement
/// input only: a part placed from the symbol starts with its fields there,
/// and the placed part does not keep the spots.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FieldAnchors {
    pub reference: Option<Point>,
    pub value: Option<Point>,
}

impl FieldAnchors {
    /// Neither field has a spot: the part autoplaces both, as before #4157.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.reference.is_none() && self.value.is_none()
    }
}
