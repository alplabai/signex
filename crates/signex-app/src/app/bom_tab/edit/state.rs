//! What the in-place edits of a BOM Studio tab hold while they are open: the
//! cell being typed in, the row menu, the Add MPN card, the Find alternates
//! review and the approved list shown for a line.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::library::part_search::PartCatalog;

/// The cells that can be typed in: each writes one parameter of every part
/// of the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditField {
    Mpn,
    Supplier,
}

/// A cell being typed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellEdit {
    /// The line, by its id.
    pub line: String,
    pub field: EditField,
    pub text: String,
}

/// The row menu: the line it was opened on and the window point.
#[derive(Debug, Clone, PartialEq)]
pub struct RowMenu {
    pub line: String,
    pub at: (f32, f32),
}

/// What the Add MPN card searches by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AddMode {
    /// The words typed in the search box.
    Mpn,
    /// The line's own value, footprint and ratings.
    #[default]
    Parametric,
}

/// One library part offered as an equivalent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    /// The library row key, `<library id>/<row id>`.
    pub row: String,
    pub mpn: String,
    pub manufacturer: String,
    pub lifecycle: String,
}

/// The Add MPN card of one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddMpn {
    pub line: String,
    pub mode: AddMode,
    pub query: String,
    pub found: Vec<Suggestion>,
    /// The ticked suggestions, by row key.
    pub ticked: BTreeSet<String>,
}

/// Where a proposal of the review stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Pending,
    Accepted,
    Rejected,
}

/// One line of the Find alternates review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub line: String,
    /// The equivalent proposed; `None` when the libraries hold none.
    pub found: Option<Suggestion>,
    pub verdict: Verdict,
}

/// A line's approved list, in words, for the details column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovedList {
    pub line: String,
    pub parts: Vec<String>,
}

/// Everything the edits of one tab hold.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EditState {
    /// The line the pointer is over, for its pencil.
    pub hovered: Option<String>,
    pub cell: Option<CellEdit>,
    pub menu: Option<RowMenu>,
    pub add: Option<AddMpn>,
    pub review: Option<Vec<Proposal>>,
    pub approved: Option<ApprovedList>,
    /// The list with no line (by its key) whose Move to line… is open.
    pub moving: Option<String>,
    pub(crate) search: EditSearches,
}

/// The Add MPN and Find alternates searches, which run off the update
/// thread (#3908). An answer lands only while its generation is the one
/// awaited: a newer search, Cancel or Close drops it.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct EditSearches {
    /// Source of generations; never reused while the tab's state lives.
    pub(crate) generation: u64,
    /// The Add MPN search awaited, by generation.
    pub(crate) add: Option<u64>,
    /// The Find alternates search awaited, by generation.
    pub(crate) review: Option<u64>,
    /// What the searches read, with the `LibraryState::data_version` it was
    /// taken at; taken again when the libraries change.
    pub(crate) catalog: Option<(u64, Arc<PartCatalog>)>,
}

impl EditSearches {
    /// A new generation, never handed out before.
    pub(crate) fn next(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }
}

impl EditState {
    /// Whether the keyboard goes to an edit before the table.
    pub fn is_open(&self) -> bool {
        self.cell.is_some() || self.menu.is_some() || self.add.is_some()
    }
}
