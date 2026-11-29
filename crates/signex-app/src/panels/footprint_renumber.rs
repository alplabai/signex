//! What the footprint Properties panel shows while the Renumber Pads tool
//! runs (mockup row 220): a read-only copy of the tool's session and what
//! Apply would do. The panel's presses are `RenumberMsg`s.

use crate::library::editor::footprint::{
    EnumerateOrder, PinsNote, RenumberMode, RenumberPreview, StartCorner,
};

#[derive(Debug, Clone, PartialEq)]
pub struct RenumberPanel {
    pub mode: RenumberMode,
    /// Every pad of the footprint, and how many the click run has numbered.
    pub pad_count: usize,
    pub done_count: usize,
    /// Selected pads, which Re-enumerate numbers.
    pub selected_count: usize,
    pub start: String,
    pub step: String,
    pub prefix: String,
    pub suffix: String,
    pub is_start_valid: bool,
    pub is_step_valid: bool,
    /// The number the next click gives.
    pub next: Option<String>,
    /// The next number is still on a pad the run has not clicked.
    pub next_is_taken: bool,
    pub order: EnumerateOrder,
    pub corner: StartCorner,
    pub bga_rows: bool,
    pub skip_letters: bool,
    pub preview: RenumberPreview,
    /// Why the Mapped pin column has no pins.
    pub pins_note: Option<PinsNote>,
    /// The numbers of the selected pads outside the order (the exposed pad).
    pub left_out_numbers: Vec<String>,
}
