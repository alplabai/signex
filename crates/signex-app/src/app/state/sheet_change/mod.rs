//! The core half of the schematic edit tails (epic #2326, slice 2): run an
//! edit or a history step on a sheet's engine, keep the document's own state
//! (dirty mark, ERC epoch, the agent's owed refresh) and return what happened
//! as events. The GUI half is `app::projector`.
//!
//! Only the tail wrappers in `scripts/sheet-change-wrappers.txt`, and the
//! entry functions in `scripts/sheet-change-entries.txt` for the operations
//! named there, call in here (#2704); `scripts/check_sheet_change_seam.sh`
//! keeps it that way and keeps this module off the GUI's state and the
//! diagnostics log.

mod agent_step;
#[cfg(test)]
mod agent_step_tests;
mod edit_commands;
#[cfg(test)]
mod edit_commands_tests;
mod execute;
mod group;
#[cfg(test)]
mod group_tests;
mod notices;
#[cfg(test)]
mod notices_tests;
mod run;
#[cfg(test)]
mod run_tests;
mod step;
mod step_joined;
#[cfg(test)]
mod step_tests;
mod target;
#[cfg(test)]
mod target_tests;
#[cfg(test)]
mod tests;

use std::path::Path;

use signex_engine::DocumentPatch;

use super::{DocumentState, SheetReadOnly};
use crate::app::core::event::{
    ChangeCause, CoreEvent, DocumentChanged, Notice, NoticeLevel, library_device_refusal,
    library_device_refusal_message, read_only_refusal, read_only_refusal_message,
};
use crate::app::core::mutation_outcome::MutationOutcome;

pub(crate) use agent_step::{StepEnd, StepStart};
pub(crate) use edit_commands::{CommandsRun, OneCommand};
pub(crate) use group::GroupStep;
pub(crate) use run::SheetRun;
pub(crate) use step::{LandedStep, StepLanding, StepRefused};

/// An edit run by the core half: its outcome, the refusal text of a failed
/// one, and the events to project.
#[derive(Debug)]
#[must_use = "project the events"]
pub(crate) struct SheetEdit {
    pub(crate) outcome: MutationOutcome,
    pub(crate) refusal: Option<String>,
    pub(crate) events: Vec<CoreEvent>,
}

impl SheetEdit {
    fn unchanged(events: Vec<CoreEvent>) -> Self {
        Self {
            outcome: MutationOutcome::Unchanged,
            refusal: None,
            events,
        }
    }

    fn failed(reason: String, events: Vec<CoreEvent>) -> Self {
        Self {
            outcome: MutationOutcome::Failed,
            refusal: Some(reason),
            events,
        }
    }
}

/// A history step run by the core half. `stepped` is what the wrapper
/// returns; `refusal` the reason a by-path step was refused.
#[derive(Debug)]
#[must_use = "project the events"]
pub(crate) struct SheetStep {
    pub(crate) stepped: bool,
    pub(crate) refusal: Option<String>,
    pub(crate) events: Vec<CoreEvent>,
}

/// An edit refused before it ran: the reason, and the Messages line it raises
/// (the first refusal of a read-only sheet's engine does).
#[derive(Debug)]
#[must_use = "log the notice"]
pub(crate) struct EditRefusal {
    pub(crate) reason: String,
    pub(crate) notice: Option<Notice>,
}

/// What [`DocumentState::settle`] did with a patch.
#[derive(Debug, PartialEq, Eq)]
enum Settlement {
    /// Nothing to show: an empty patch, or no engine behind the path.
    Unchanged,
    /// An agent's edit list is running: the refresh is owed to its end.
    Owed,
    /// Dirty mark synced and a `DocumentChanged` pushed.
    Shown,
}

impl DocumentState {
    /// The active tail (the gateway's): settle `patch` on `sheet`, the one in
    /// view, which the caller names. With none the ERC epoch still moves.
    #[must_use = "project the events"]
    pub(crate) fn settle_active_sheet(
        &mut self,
        sheet: Option<&Path>,
        patch: DocumentPatch,
        cause: ChangeCause,
    ) -> SheetEdit {
        self.settle_edit_on(sheet, patch, cause, Vec::new())
    }

    /// The by-path tail: settle `patch` on the sheet at `path`, by the same
    /// rules as the active tail (#2645).
    #[must_use = "project the events"]
    pub(crate) fn settle_sheet_at(
        &mut self,
        path: &Path,
        patch: DocumentPatch,
        cause: ChangeCause,
    ) -> Vec<CoreEvent> {
        let mut events = Vec::new();
        self.settle(Some(path), patch, cause, &mut events);
        events
    }

    /// Settle `patch` on `path` after `events`, as an edit's outcome.
    fn settle_edit_on(
        &mut self,
        path: Option<&Path>,
        patch: DocumentPatch,
        cause: ChangeCause,
        mut events: Vec<CoreEvent>,
    ) -> SheetEdit {
        let outcome = match self.settle(path, patch, cause, &mut events) {
            Settlement::Unchanged => MutationOutcome::Unchanged,
            Settlement::Owed | Settlement::Shown => MutationOutcome::Changed,
        };
        SheetEdit {
            outcome,
            refusal: None,
            events,
        }
    }

    /// An edit of `sheet`, the one in view, made outside the engine's
    /// commands: the ERC epoch moves and the dirty mark follows the history.
    /// `false` when there is no such sheet or it has no engine. No event:
    /// nothing to repaint.
    pub(crate) fn note_active_edit(&mut self, sheet: Option<&Path>) -> bool {
        self.note_sheet_edit();
        sheet.is_some_and(|sheet| self.sync_active_history_dirty(sheet))
    }

    /// `Some(reason)` when the open sheet at `path` is read-only; the notice
    /// comes once per opened engine (`instance_id`).
    pub(crate) fn refuse_read_only_at(&mut self, path: &Path) -> Option<EditRefusal> {
        // A library device sheet says so (#3511); the others name the token.
        let (reason, line) = match self.sheet_read_only_at(path)? {
            SheetReadOnly::LibraryDevice(library) => (
                library_device_refusal_message(Some(path), library),
                library_device_refusal(Some(path), library),
            ),
            SheetReadOnly::Format(token) => (
                read_only_refusal_message(Some(path), token),
                read_only_refusal(Some(path), token),
            ),
        };
        let instance = self.engines.get(path)?.instance_id();
        let notice = self
            .read_only_refusal_noted
            .insert(instance)
            .then(|| Notice::new(NoticeLevel::Warning, line));
        Some(EditRefusal { reason, notice })
    }

    /// The one edit tail (#2645): settle `patch` on the sheet at `path`, the
    /// active sheet, the sheet an edit acts on, or a sheet named by path.
    fn settle(
        &mut self,
        path: Option<&Path>,
        patch: DocumentPatch,
        cause: ChangeCause,
        events: &mut Vec<CoreEvent>,
    ) -> Settlement {
        if patch == DocumentPatch::NONE {
            return Settlement::Unchanged;
        }
        // An agent's edit list refreshes its target once, when it ends, and
        // never through the person's canvas (docs/AGENT_EDITS.md).
        if path.is_some() && path == self.agent_edits.target.as_deref() {
            self.agent_edits.owed |= patch;
            return Settlement::Owed;
        }
        if !patch.is_display_only() {
            self.note_sheet_edit();
            // The sheet moved on: a preview made on it no longer holds.
            if let Some(path) = path {
                self.agent_edits.previews.remove(path);
            }
        }
        let Some(path) = path.filter(|path| self.engines.contains_key(*path)) else {
            return Settlement::Unchanged;
        };
        self.sync_history_dirty(path);
        self.mark_compiled_stale(path, patch);
        let path = path.to_path_buf();
        events.push(DocumentChanged { path, patch, cause }.into());
        Settlement::Shown
    }

    /// Re-derive the dirty mark of `sheet`, the one in view, from its engine
    /// history after an edit; `false` when it has no engine.
    fn sync_active_history_dirty(&mut self, sheet: &Path) -> bool {
        if !self.engines.contains_key(sheet) {
            return false;
        }
        self.sync_history_dirty(sheet);
        true
    }
}
