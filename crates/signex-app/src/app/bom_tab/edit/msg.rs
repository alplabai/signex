//! What happened in the in-place edits of a BOM Studio tab; carried by
//! `TabEvent::Edit`.

use super::state::{AddMode, AddMpn, EditField, Proposal};

#[derive(Debug, Clone, PartialEq)]
pub enum EditEvent {
    /// The pointer came onto a line (`Some`) or left every line (`None`).
    Hovered(Option<String>),
    /// The pencil of a cell, or an empty cell, was pressed.
    Started {
        line: String,
        field: EditField,
    },
    /// The cell's text was edited.
    Typed(String),
    /// Enter in the cell.
    Committed,
    /// Esc in the cell.
    Cancelled,
    /// A line was right-pressed.
    MenuOpened(String),
    MenuClosed,
    /// Add MPN… was picked for a line.
    AddRequested(String),
    /// Show approved MPNs was picked for a line.
    ApprovedShown(String),
    /// Find alternates was picked for a line (`Some`), or the selection bar's
    /// button for the ticked lines (`None`).
    FindRequested(Option<String>),
    /// Cross-probe to schematic was picked on the row menu.
    CrossProbeRequested(String),
    /// Copy MPN was picked for a line.
    MpnCopied(String),
    AddModeChanged(AddMode),
    AddQueryEdited(String),
    /// A suggestion's tick, by its row key.
    AddTicked(String),
    AddCancelled,
    AddConfirmed,
    /// Accept for a line of the review.
    ProposalAccepted(String),
    ProposalRejected(String),
    AcceptAll,
    ReviewClosed,
    /// Clear in the selection bar.
    SelectionCleared,
    /// Move to line… of the list with no line, by its key.
    MoveListRequested(String),
    MoveListCancelled,
    /// The list of `from` goes to the line `to`.
    ListMoved {
        from: String,
        to: String,
    },
    /// An Add MPN search off the update thread answered with the card to
    /// show, or with why the search failed (#3908). The card is boxed so
    /// the root `Message` does not grow by a whole card.
    AddAnswered {
        generation: u64,
        card: Result<Box<AddMpn>, String>,
    },
    /// A Find alternates search off the update thread answered with the
    /// review to show, or with why the search failed.
    ReviewAnswered {
        generation: u64,
        review: Result<Vec<Proposal>, String>,
    },
}
