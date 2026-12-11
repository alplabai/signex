//! The objects of a sheet the border test checks (#3845), each with the box
//! it is checked by: a symbol body, a wire's ends, a label's text box. The
//! boxes are [`super::sheet_layout`]'s and the test is `Aabb::holds_box`, as
//! ERC's `object_outside_border` measures and tests them, so the canvas's
//! off-sheet cue and ERC always agree.

use signex_erc::LayoutText;
use signex_types::schematic::{Aabb, SchematicSheet, SelectedItem, SelectedKind};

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
    pub fn is_outside(&self, border: &Aabb) -> bool {
        !border.holds_box(&self.bounds)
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
pub fn border_objects(sheet: &SchematicSheet) -> Vec<BorderObject> {
    let layout = super::sheet_layout(sheet, None);
    let object = |id, kind, bounds| BorderObject {
        item: SelectedItem::new(id, kind),
        bounds,
    };
    let bodies =
        (layout.symbol_bodies.iter()).map(|(&id, &body)| object(id, SelectedKind::Symbol, body));
    let wires = sheet.wires.iter().map(|wire| {
        let (a, b) = (wire.start, wire.end);
        object(wire.uuid, SelectedKind::Wire, Aabb::new(a.x, a.y, b.x, b.y))
    });
    let labels = (layout.text_boxes.iter())
        .filter(|((_, which), _)| *which == LayoutText::Label)
        .map(|(&(id, _), &text)| object(id, SelectedKind::Label, text));
    bodies.chain(wires).chain(labels).collect()
}

#[cfg(test)]
#[path = "border_objects_tests.rs"]
mod tests;
