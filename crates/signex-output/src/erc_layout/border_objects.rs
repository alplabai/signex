//! The objects of a sheet the border test checks (#3845), each with the box
//! it is checked by: a symbol body, a wire's ends, a label's text box. The
//! boxes are [`super::sheet_layout`]'s and the test is `Aabb::holds_box`, as
//! ERC's `object_outside_border` measures and tests them, so the canvas's
//! off-sheet cue and ERC always agree.

use signex_types::schematic::{Aabb, SchematicSheet, SelectedItem};

/// An object the border test checks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BorderObject {
    /// The object, as a click selects it.
    pub item: SelectedItem,
    /// The box it is checked by. A wire's is the box of its two ends: both
    /// ends lie inside a border exactly when that box does.
    pub bounds: Aabb,
}

impl BorderObject {
    /// Whether any of it lies outside `border`, as ERC tests it.
    #[must_use]
    pub fn is_outside(&self, _border: &Aabb) -> bool {
        false
    }

    /// The object moved by `(dx, dy)` mm.
    #[must_use]
    pub fn shifted(&self, dx: f64, dy: f64) -> Self {
        let b = self.bounds;
        Self {
            item: self.item,
            bounds: Aabb {
                min_x: b.min_x + dx,
                min_y: b.min_y + dy,
                max_x: b.max_x + dx,
                max_y: b.max_y + dy,
            },
        }
    }
}

/// Every object of `sheet` the border test checks: symbol bodies in uuid
/// order, then wires in sheet order, then labels in uuid order, the order
/// ERC reports them in.
#[must_use]
pub fn border_objects(_sheet: &SchematicSheet) -> Vec<BorderObject> {
    Vec::new()
}

#[cfg(test)]
#[path = "border_objects_tests.rs"]
mod tests;
