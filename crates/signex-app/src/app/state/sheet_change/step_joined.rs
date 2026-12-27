//! The sheets an edit brings into the running step without naming them
//! (#2501, #2704): each has a transaction of its own and lands or rolls back
//! with the step. See `docs/AGENT_EDITS.md`, "Sheets an edit brings in".

use std::path::{Path, PathBuf};

use signex_engine::UndoGroupId;

use crate::app::core::joined_sheet::JoinedSheet;
use crate::app::core::undo_groups::{UndoGroupKind, UndoGroupSheets};
use crate::app::state::DocumentState;

impl DocumentState {
    /// Bring the loaded sheet at `path` into the running step. `tabless`: it
    /// was loaded for this step, and is dropped again when it cannot join.
    /// The caller has asked whether the sheet may be edited, its lease too.
    pub(crate) fn join_sheet_to_step(&mut self, path: &Path, tabless: bool) -> Result<(), String> {
        let clean_before = !self.is_document_dirty(path);
        let begun = match self.engines.get_mut(path) {
            Some(engine) => engine.begin_transaction().map_err(|e| e.to_string()),
            None => Err(format!("{} could not be loaded", path.display())),
        };
        if let Err(why) = begun {
            self.drop_if_tabless(path, tabless);
            return Err(why);
        }
        self.agent_edits.joined.push(JoinedSheet {
            path: path.to_path_buf(),
            tabless,
            clean_before,
        });
        Ok(())
    }

    /// The sheets the running step's edits brought in, taken out of the state.
    pub(super) fn take_joined(&mut self) -> Vec<JoinedSheet> {
        std::mem::take(&mut self.agent_edits.joined)
    }

    /// The step is rolled back: so is every joined sheet, and one loaded only
    /// for it is dropped again.
    pub(super) fn roll_back_joined(&mut self, joined: &[JoinedSheet]) {
        for sheet in joined {
            self.roll_back_transactions(std::slice::from_ref(&sheet.path));
            self.drop_if_tabless(&sheet.path, sheet.tabless);
        }
    }

    /// The step landed: a joined sheet loaded only for it that did not change
    /// is dropped; when the step changed more than one sheet, or a joined one,
    /// it is recorded as one cross-sheet group, a loaded sheet parked (clean
    /// again after an undo).
    pub(super) fn settle_joined(
        &mut self,
        group: UndoGroupId,
        changed: &[PathBuf],
        joined: &[JoinedSheet],
    ) {
        for sheet in joined.iter().filter(|s| !changed.contains(&s.path)) {
            self.drop_if_tabless(&sheet.path, sheet.tabless);
        }
        let joined_changed = joined.iter().any(|s| changed.contains(&s.path));
        if changed.len() < 2 && !joined_changed {
            return;
        }
        let landed = |keep: fn(&JoinedSheet) -> bool| -> Vec<PathBuf> {
            (joined.iter())
                .filter(|s| keep(s) && changed.contains(&s.path))
                .map(|s| s.path.clone())
                .collect()
        };
        let record = UndoGroupSheets {
            live: changed.to_vec(),
            kind: UndoGroupKind::AgentEdit,
            parked: landed(|s| s.tabless),
            clean_before: landed(|s| s.clean_before),
            ..UndoGroupSheets::default()
        };
        self.record_undo_group(group, record);
    }

    fn drop_if_tabless(&mut self, path: &Path, tabless: bool) {
        if tabless {
            self.abandon_parked_sheet(path);
        }
    }
}
