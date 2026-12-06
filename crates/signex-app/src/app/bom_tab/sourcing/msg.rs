//! What happened in a tab's sourcing views (#2793): the column mode, a
//! line's pick rule and cells, the approved list of a line, and the pane.
//! Carried by `TabEvent::Sourcing`.

use signex_output::bom::studio::CellKey;

use super::ColumnMode;

/// The three pick rules the control offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleChoice {
    PreferredFirst,
    CheapestInStock,
    Fixed,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SourcingEvent {
    /// Chosen supplier or Compare suppliers was pressed.
    ModePicked(ColumnMode),
    /// A segment of a line's pick rule control was pressed.
    RulePicked {
        line: String,
        rule: RuleChoice,
    },
    /// A price (Compare) or a cell (Sourcing) was pressed: the line is
    /// fixed on it.
    CellPicked {
        line: String,
        cell: CellKey,
    },
    /// The grip of an approved part was pressed.
    PartGripPressed {
        line: String,
        part: usize,
    },
    /// The pointer was released over an approved part's row: the held part
    /// goes to its place.
    PartDropped {
        line: String,
        onto: usize,
    },
    /// The ✕ of an approved part.
    PartRemoved {
        line: String,
        part: usize,
    },
    /// The Price breaks toggle.
    BreaksToggled,
    DividerPressed,
    /// The pointer moved while the divider is held, `0..=1` down the body.
    DividerMoved(f32),
    DividerReleased,
    /// The collapse button, or a double-click on the divider.
    PaneToggled,
    /// Pick cheapest in stock, for the ticked lines.
    CheapestPickRequested,
    /// The Preferred radio of an approved part: it becomes the line's
    /// preferred part.
    PreferredPicked {
        line: String,
        part: usize,
    },
    /// The line's Overage box was edited to this text; empty gives the line
    /// the project's overage again.
    LineOverageEdited {
        line: String,
        text: String,
    },
}
