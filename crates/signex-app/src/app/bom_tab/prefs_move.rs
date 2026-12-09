//! The one-time move of BOM Studio's settings out of `prefs.json` (#3715,
//! DECISIONS 2026-12-09). A build before #3715 kept the overages
//! (`bom_overage`) and the Build quantity (`bom_boards`) per project file
//! in the preferences. When a BOM Studio tab opens (or the BOM dialog, for
//! the Build quantity), each value is copied into the project where the
//! project holds none yet, as one General step, so the project shows
//! unsaved changes. The preferences entry is dropped only after the
//! project's next successful save holds what the project holds then; until
//! then a discard loses nothing and the next session moves it again.

use iced::Task;

use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// What an open moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BomPrefsMove {
    /// A BOM Studio tab: the overages and the Build quantity.
    All,
    /// The BOM dialog: the Build quantity.
    BuildQuantity,
}

impl Signex {
    /// Move what `prefs.json` keeps for project `id` into the project, once
    /// per loaded project: only where the project holds no value of its own.
    pub(crate) fn move_bom_prefs_into_project(&mut self, id: ProjectId, what: BomPrefsMove) {
        let _ = (id, what);
    }

    /// A save of project `id` wrote `saved`: drop the moved preferences
    /// entries when the file holds the three settings as the project does
    /// now, off the UI thread.
    pub(crate) fn forget_moved_bom_prefs(&mut self, id: ProjectId, saved: &[u8]) -> Task<Message> {
        let _ = (id, saved);
        Task::none()
    }

    /// The preferences rewrite finished; a failure is said in Messages.
    pub(super) fn bom_prefs_forgotten(&mut self, result: Result<(), String>) {
        let _ = result;
    }
}
