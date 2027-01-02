//! The Variant Manager tab's own state and messages (mockup row 32): the
//! selected matrix cell, a parameter value being typed for it, and the
//! edits the tab adds to the Variants section's (cell fit, parameter
//! values, Duplicate, Set as default) and its top bar actions (Compare
//! variants, Open in BOM Studio, #2949).

pub use super::view_state::{CompareSides, OverrideDraft, VariantCell};
use signex_output::RowChannel;
use signex_types::pcb::SymbolLink;
use signex_types::schematic::NotFittedStyle;

/// Messages of the Variant Manager tab, namespaced under
/// `ProjectTabMsg::VariantManager`.
#[derive(Debug, Clone)]
pub enum VariantManagerMsg {
    /// A matrix cell was clicked: the right pane follows it.
    CellSelected(VariantCell),
    /// The right pane's Fitting switch: `Some` fits or leaves out the part
    /// in the cell's variant, `None` follows the sheets again.
    FitPicked {
        cell: VariantCell,
        fitted: Option<bool>,
    },
    /// A parameter value as typed for the selected cell.
    OverrideEdited { parameter: String, text: String },
    /// Enter in a parameter value: the typed value is stored; an empty one
    /// is the Base value again.
    OverrideSubmitted { cell: VariantCell },
    /// Esc: the typed value is dropped and nothing is written.
    OverrideCancelled,
    /// The reset arrow of a parameter: the Base value again.
    OverrideReset {
        cell: VariantCell,
        parameter: String,
    },
    /// Duplicate: a copy of the variant (`None` is Base), its name opened
    /// for typing.
    DuplicateRequested { from: Option<String> },
    /// Set as default; `None` is Base.
    DefaultPicked { name: Option<String> },
    /// The row of a part on a repeated sheet was clicked: its channel
    /// copies' rows open or close (#2662).
    ChannelPartToggled { part: SymbolLink },
    /// The right pane's every-channel fit: every channel's copy of `part`
    /// fitted or left out in `variant`, or following the sheets again
    /// (`None`), as one undo step.
    ChannelPartFitPicked {
        variant: String,
        part: SymbolLink,
        fitted: Option<bool>,
    },
    /// Settings... in the top bar: the not-fitted style picker shows (#3238).
    SettingsOpened,
    /// The picker's Close: the cards and the matrix again.
    SettingsClosed,
    /// A card of the picker was clicked: the project's not-fitted parts
    /// draw in `style` (#3393), one undo step.
    NotFittedStylePicked { style: NotFittedStyle },
    /// Compare variants... in the top bar: the comparison shows, Base against
    /// the selected variant (the first definition while Base is selected).
    CompareOpened,
    /// A side of the comparison was picked: the left one (`from`) or the
    /// right one; `None` is Base.
    CompareSidePicked { from: bool, name: Option<String> },
    /// The swap button between the two sides.
    CompareSwapped,
    /// Close: the cards and the matrix again.
    CompareClosed,
    /// Open in BOM Studio: the BOM of the project with `variant` picked
    /// (`None` is Base).
    BomRequested { variant: Option<String> },
    /// Alternate… in the right pane: the Alternate part picker (mockup row
    /// 208) opens for the cell's part in the cell's variant.
    AlternateRequested { cell: VariantCell },
    /// A line of Compare variants was clicked (#3136): the part is selected
    /// and zoomed to on its sheet, a channel's copy on a channel tab.
    ComparedPartClicked {
        designator: String,
        link: Option<SymbolLink>,
        channel: Option<RowChannel>,
    },
}
