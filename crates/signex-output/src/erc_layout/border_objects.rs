//! The objects of a sheet the border test checks (#3845), each with the box
//! it is checked by: a symbol body, a wire's ends, a label's text box. The
//! boxes are [`super::sheet_layout`]'s (measured without the part fields
//! the test does not read) and the list is `SheetLayout::border_objects`,
//! the one ERC's `object_outside_border` walks, so the canvas's off-sheet
//! cue and ERC always agree.

use signex_types::schematic::SchematicSheet;

pub use signex_erc::BorderObject;

/// Every object of `sheet` the border test checks: symbol bodies in uuid
/// order, then wires in sheet order, then labels in uuid order, the order
/// ERC reports them in.
#[must_use]
pub fn border_objects(sheet: &SchematicSheet) -> Vec<BorderObject> {
    let wires = sheet.wires.iter().map(|w| (w.uuid, w.start, w.end));
    super::border_layout(sheet).border_objects(wires)
}

#[cfg(test)]
#[path = "border_objects_tests.rs"]
mod tests;
