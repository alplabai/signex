//! Broken Binding dialogs waiting their turn, and the action each one holds
//! (#3366).
//!
//! A row open, place, edit or cell commit on a row whose symbol or footprint dangles
//! raises one Broken Binding dialog for that row. Rows that qualify while
//! another recovery dialog is open queue here and open one after another.
//! Skip for now lets the held action go on and is remembered per row for
//! the session, so the same action does not ask again.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};

use signex_library::primitive::PrimitiveRef;
use uuid::Uuid;

use crate::library::recovery::RecoveryDialog;
use crate::library::state::EditorAddress;

/// The action a Broken Binding dialog holds back until the user picks Skip.
#[derive(Debug, Clone)]
pub enum HeldAction {
    /// Open the row's Component Preview tab.
    Open(EditorAddress),
    /// Start placing the row, with the alternate footprint when one is picked.
    /// `from_panel` is set for a place that came from the Components panel,
    /// which records Recently placed once the place starts.
    Place {
        address: EditorAddress,
        footprint: Option<PrimitiveRef>,
        from_panel: bool,
    },
    /// Open the Edit Component Details modal on the row.
    Edit(EditorAddress),
    /// Commit the typed text of one cell of the row; the text stays in the
    /// cell buffer meanwhile.
    CellCommit {
        address: EditorAddress,
        column: String,
    },
}

impl HeldAction {
    fn address(&self) -> &EditorAddress {
        match self {
            Self::Open(address) | Self::Edit(address) => address,
            Self::Place { address, .. } | Self::CellCommit { address, .. } => address,
        }
    }
}

/// The queue, the action of the open dialog and the rows already skipped.
#[derive(Debug, Default)]
pub struct BrokenBindings {
    waiting: VecDeque<(RecoveryDialog, HeldAction)>,
    open: Option<HeldAction>,
    skipped: HashSet<(PathBuf, Uuid)>,
}

impl BrokenBindings {
    /// Whether the user skipped the dialog of this row.
    pub fn is_skipped(&self, library_path: &Path, row_id: Uuid) -> bool {
        self.skipped.contains(&(library_path.to_path_buf(), row_id))
    }

    /// Remember that the dialog of this row was skipped.
    pub fn skip(&mut self, library_path: &Path, row_id: Uuid) {
        self.skipped.insert((library_path.to_path_buf(), row_id));
    }

    /// The action the open dialog holds; the dialog is being answered.
    pub fn take_open(&mut self) -> Option<HeldAction> {
        self.open.take()
    }

    /// Number of dialogs still waiting.
    pub fn waiting_len(&self) -> usize {
        self.waiting.len()
    }

    /// The next waiting dialog and its action, once the open one is done.
    pub(super) fn pop_waiting(&mut self) -> Option<(RecoveryDialog, HeldAction)> {
        self.waiting.pop_front()
    }

    /// The popped dialog is now the open one.
    pub(super) fn set_open(&mut self, action: HeldAction) {
        self.open = Some(action);
    }

    /// Forget the open dialog's action without running it.
    pub(super) fn clear_open(&mut self) {
        self.open = None;
    }

    fn holds_row(&self, address: &EditorAddress) -> bool {
        let same = |held: &HeldAction| held.address() == address;
        self.open.as_ref().is_some_and(same) || self.waiting.iter().any(|(_, held)| same(held))
    }
}

impl super::LibraryState {
    /// Ask for a Broken Binding dialog: open it now, or queue it behind the
    /// recovery dialog that is open. A row that already has one open or
    /// waiting is not raised twice.
    pub fn raise_broken_binding(&mut self, dialog: RecoveryDialog, action: HeldAction) {
        if self.broken.holds_row(action.address()) {
            return;
        }
        if self.recovery.is_some() {
            self.broken.waiting.push_back((dialog, action));
        } else {
            self.recovery = Some(dialog);
            self.broken.open = Some(action);
        }
    }
}
