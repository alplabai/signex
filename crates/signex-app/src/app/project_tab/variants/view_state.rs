//! The Variant Manager tab's view state (mockup row 32): the selected
//! matrix cell and a parameter value being typed for it. Plain state,
//! UI-free (ADR-0006).

/// A matrix cell: one part in one variant (`None` is Base).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantCell {
    pub variant: Option<String>,
    pub designator: String,
}

/// A parameter value typed for the selected cell, kept until Enter or until
/// the typing moves to another parameter or cell, which store it, or until
/// Esc, which drops it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverrideDraft {
    pub parameter: String,
    pub text: String,
    /// The part the cell's designator named when the typing started; `None`
    /// for one known by its designator only. The value is stored on no other.
    pub part: Option<signex_types::pcb::SymbolLink>,
    /// The value was refused once: it waits for the parts of the sheets as
    /// they are. Stays while the typing goes on.
    pub was_refused: bool,
}

/// View state of the Variant Manager tab. Not project data: it is never
/// saved and an undo leaves the selection where it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VariantManagerUi {
    /// The cell whose part the right pane shows.
    pub cell: Option<VariantCell>,
    /// The value being typed in the right pane's overrides.
    pub draft: Option<OverrideDraft>,
    /// The parts on a repeated sheet whose matrix row is open, one sub-row
    /// per channel's copy (#2662), by the part every copy shares.
    pub open_channel_parts: std::collections::HashSet<signex_types::pcb::SymbolLink>,
    /// Compare variants (#2949, mockup row 59 view d), while it is shown in
    /// place of the cards and the matrix.
    pub compare: Option<CompareSides>,
    /// Settings... (#3238): the not-fitted style picker of mockup row 59 is
    /// shown in place of the cards and the matrix.
    pub settings: bool,
}

/// The two variants Compare variants shows side by side; `None` is Base.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompareSides {
    pub from: Option<String>,
    pub to: Option<String>,
}
