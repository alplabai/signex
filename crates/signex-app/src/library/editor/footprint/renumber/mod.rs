//! The Renumber Pads tool of the footprint editor (mockup row 220): click
//! pads to give them the next number, or re-enumerate the selection in an
//! order from a start corner. The numbers come from `signex_bake::renumber`;
//! this slice holds the tool's state, its preview and its messages. The
//! edits are in `updates/renumber.rs`, the canvas overlay in
//! `canvas/draw/renumber.rs`.

mod session;
#[cfg(test)]
mod tests;

pub use session::{DoneClick, PinNames, PinsNote, Preview, PreviewRow, RenumberSession};
pub use signex_bake::renumber::{EnumerateOrder, StartCorner};

/// What the tool does with the pads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RenumberMode {
    /// Each click gives the pad the next number.
    #[default]
    Click,
    /// The selection is numbered in one go, from a preview.
    Reenumerate,
}

/// Events of the tool, from the menu and key, the canvas and Properties.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenumberMsg {
    /// Pad Actions ▸ Renumber Pads… or its key.
    Started,
    /// Finish in Properties, a right click, or Esc.
    Finished,
    /// Cancel in Re-enumerate: the preview is dropped, no number changes.
    Cancelled,
    /// Apply in Re-enumerate: one undo step.
    Applied,
    ModeChosen(RenumberMode),
    StartEdited(String),
    StepEdited(String),
    PrefixEdited(String),
    SuffixEdited(String),
    OrderPicked(EnumerateOrder),
    CornerPicked(StartCorner),
    BgaRowsToggled(bool),
    SkipLettersToggled(bool),
    /// A click on pad `n` of the editor's pad list, in Click mode.
    PadClicked(usize),
    /// Backspace or Undo last in Click mode.
    LastClickUndone,
}
