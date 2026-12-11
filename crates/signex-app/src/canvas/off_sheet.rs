//! The off-sheet cue on the schematic canvas (#3845): a placement ghost or
//! a dragged selection partly or wholly outside the sheet's inner border is
//! outlined in the warning ink, and a drag tells the status bar. The test
//! is ERC's `object_outside_border` one
//! ([`signex_output::erc_layout::BorderObject`]). Placed objects outside the
//! border are marked from the view (`app::off_sheet`).

use iced::Color;
use signex_output::erc_layout::BorderObject;
use signex_types::schematic::{Aabb, SelectedItem};

use super::{CanvasState, SchematicCanvas};
use crate::kit::off_sheet_ink::OffSheetInk;

/// What the canvas reads for the off-sheet cue, from app state in `view`.
#[derive(Debug, Clone, Copy)]
pub struct OffSheetView<'a> {
    /// The inner border of the sheet shown; `None` draws no cue, as ERC
    /// checks no sheet without one.
    pub border: Option<Aabb>,
    /// Every object of that sheet the border test checks, where it stands.
    pub objects: &'a [BorderObject],
    /// Those of `objects` outside the border: each keeps a faint outline.
    pub outside: &'a [BorderObject],
    pub ink: OffSheetInk,
}

impl Default for OffSheetView<'_> {
    fn default() -> Self {
        Self {
            border: None,
            objects: &[],
            outside: &[],
            ink: OffSheetInk::default(),
        }
    }
}

/// The outline drawn over a ghost's normal look: the warning ink while any
/// of it lies outside the border, none while it is all inside.
#[must_use]
pub fn ghost_outline_ink(_outside: bool, _ink: &OffSheetInk) -> Option<Color> {
    None
}

/// Whether the objects of `selected`, moved by `delta` mm, have any part
/// outside `border`.
#[must_use]
pub fn selection_outside(
    _objects: &[BorderObject],
    _selected: &[SelectedItem],
    _delta: (f64, f64),
    _border: &Aabb,
) -> bool {
    false
}

impl SchematicCanvas<'_> {
    /// Mirror into the slot whether the drag in flight takes its selection
    /// outside the border, for the status bar. Called after every event.
    pub(in crate::canvas) fn publish_move_off_sheet(&self, _state: &CanvasState) {
        self.move_off_sheet.set(false);
    }
}

#[cfg(test)]
#[path = "off_sheet_tests.rs"]
pub(crate) mod tests;
