//! Running an edit or a history step on a sheet's engine: the gateway's form
//! (the sheet edits act on, with the read-only refusal and the lock rules)
//! and the by-path form (`execute_on_sheet`, `step_sheet_on`).

use std::path::Path;

use signex_engine::{Command, DocumentPatch, Engine, EngineError};
use signex_i18n_ids::{MessageId, ids};

use super::notices::{
    engine_error_notice, engine_notice_events, locked_refusal, skip_notice, warning_notice,
};
use super::{DocumentState, Settlement, SheetEdit, SheetStep};
use crate::app::core::event::{ChangeCause, CoreEvent, DocumentChanged};
use crate::app::core::locked_items::locked_items_pruned;
use crate::app::core::undo_groups::UndoGroupKind;
use crate::app::state::document_kinds::recorded_members;

fn document_patch(pair: Option<signex_engine::PatchPair>) -> DocumentPatch {
    pair.map_or(DocumentPatch::NONE, |pair| pair.document)
}

#[cfg(test)]
thread_local! {
    /// Set by [`fail_next_engine_step`]: the next engine undo or redo on this
    /// thread fails, which `Engine::undo` / `redo` never do today.
    static FAIL_NEXT_STEP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Make the next engine undo or redo on this test thread fail.
#[cfg(test)]
pub(super) fn fail_next_engine_step() {
    FAIL_NEXT_STEP.with(|fail| fail.set(true));
}

/// One undo (`undo`) or redo of `engine`'s history, and the id a failure of
/// it is logged as.
fn step_engine(
    engine: &mut Engine,
    undo: bool,
) -> (
    Result<Option<signex_engine::PatchPair>, EngineError>,
    MessageId,
) {
    let failure = if undo {
        ids::NOTICE_EDIT_UNDO_FAILED
    } else {
        ids::NOTICE_EDIT_REDO_FAILED
    };
    #[cfg(test)]
    if FAIL_NEXT_STEP.with(|fail| fail.replace(false)) {
        return (Err(EngineError::MissingPath), failure);
    }
    let stepped = if undo { engine.undo() } else { engine.redo() };
    (stepped, failure)
}

impl DocumentState {
    /// The engine of `sheet`, ready for an edit. Refused when the sheet is
    /// read-only or not loaded.
    fn prepare_edit_engine(
        &mut self,
        sheet: &Path,
        events: &mut Vec<CoreEvent>,
    ) -> Result<&mut Engine, String> {
        if let Some(refusal) = self.refuse_read_only_at(sheet) {
            events.extend(refusal.notice.map(CoreEvent::from));
            return Err(refusal.reason);
        }
        self.engines
            .get_mut(sheet)
            .ok_or_else(|| "There is no active schematic.".to_string())
    }

    /// The gateway's batch on `sheet`, the sheet the edit acts on: one engine
    /// history entry for every command, a locked symbol skipped rather than
    /// allowed to cancel the batch.
    pub(crate) fn execute_batch_on_edit_path(
        &mut self,
        sheet: &Path,
        commands: Vec<Command>,
    ) -> SheetEdit {
        let mut events = Vec::new();
        if commands.is_empty() {
            return SheetEdit::unchanged(events);
        }
        let engine = match self.prepare_edit_engine(sheet, &mut events) {
            Ok(engine) => engine,
            Err(reason) => return SheetEdit::failed(reason, events),
        };
        let (commands, skipped) = locked_items_pruned(engine, commands);
        events.extend(skip_notice(&skipped));
        if commands.is_empty() {
            return SheetEdit::unchanged(events);
        }
        let batch = engine.execute_batch(commands);
        events.extend(engine_notice_events(engine));
        let patch = match batch {
            Ok(result) => document_patch(result.patch_pair),
            Err(error) => {
                let reason = error.to_string();
                events.push(engine_error_notice(
                    ids::NOTICE_EDIT_COMMAND_EXECUTION_FAILED,
                    error,
                ));
                return SheetEdit::failed(reason, events);
            }
        };
        self.settle_edit(sheet, patch, events)
    }

    /// The gateway's single command on `sheet`, the sheet the edit acts on,
    /// recorded as an undo step or not (`record_history`). Held items are
    /// skipped and named, a wire on a locked pin included; a command that is
    /// nothing but locked items still reaches the engine, so the user is told
    /// why nothing happened. A non-lock refusal is logged as `failure`.
    pub(crate) fn execute_on_edit_path(
        &mut self,
        sheet: &Path,
        command: Command,
        record_history: bool,
        failure: MessageId,
    ) -> SheetEdit {
        let mut events = Vec::new();
        let engine = match self.prepare_edit_engine(sheet, &mut events) {
            Ok(engine) => engine,
            Err(reason) => return SheetEdit::failed(reason, events),
        };
        let names_locked = engine.names_locked_item(&command);
        let command = if names_locked || command.is_selection_command() {
            let (mut kept, skipped) = locked_items_pruned(engine, vec![command.clone()]);
            match kept.pop() {
                Some(pruned) => {
                    events.extend(skip_notice(&skipped));
                    pruned
                }
                None if names_locked => command,
                None => {
                    events.extend(skip_notice(&skipped));
                    return SheetEdit::unchanged(events);
                }
            }
        } else {
            command
        };
        let executed = if record_history {
            engine.execute(command)
        } else {
            engine.execute_unrecorded(command)
        };
        events.extend(engine_notice_events(engine));
        match executed {
            Ok(result) if result.changed => {
                self.settle_edit(sheet, document_patch(result.patch_pair), events)
            }
            Ok(_) => SheetEdit::unchanged(events),
            Err(error) => {
                let reason = error.to_string();
                if let EngineError::ItemLocked { references, action } = &error {
                    // Same level as the skip notice a batch raises.
                    events.push(warning_notice(locked_refusal(references, action)));
                } else {
                    events.push(engine_error_notice(failure, error));
                }
                SheetEdit::failed(reason, events)
            }
        }
    }

    /// One undo (`undo`) or redo of the own history of `sheet`, the one in
    /// view, which the caller names; not a grouped entry. `None` when the
    /// sheet has no engine.
    pub(crate) fn step_active_history(&mut self, sheet: &Path, undo: bool) -> Option<SheetStep> {
        let engine = self.engines.get_mut(sheet)?;
        let (stepped, failure) = step_engine(engine, undo);
        let mut events = Vec::new();
        let patch = match stepped {
            Ok(Some(pair)) => pair.document,
            Ok(None) => return Some(Self::not_stepped(events)),
            // Unreachable today: `Engine::undo` / `redo` never return `Err`.
            Err(error) => {
                events.push(engine_error_notice(failure, error));
                return Some(Self::not_stepped(events));
            }
        };
        debug_assert_ne!(patch, DocumentPatch::NONE, "#2645: a step with no patch");
        let settled = self.settle(Some(sheet), patch, ChangeCause::Step, &mut events);
        if settled != Settlement::Shown {
            // The history moved all the same: an empty patch on the active
            // canvas only asks for the library drift check.
            let (path, patch) = (sheet.to_path_buf(), DocumentPatch::NONE);
            let cause = ChangeCause::Step;
            events.push(DocumentChanged { path, patch, cause }.into());
        }
        Some(SheetStep {
            stepped: settled != Settlement::Unchanged,
            refusal: None,
            events,
        })
    }

    /// Run `command` on the engine of the sheet at `path` as one undo step,
    /// with no read-only refusal or lock pruning of its own. A command that
    /// changed nothing returns with no tail.
    pub(crate) fn execute_at(&mut self, path: &Path, command: Command) -> SheetEdit {
        let mut events = Vec::new();
        let Some(engine) = self.engines.get_mut(path) else {
            return SheetEdit::failed(format!("{} is not loaded", path.display()), events);
        };
        let executed = engine.execute(command);
        events.extend(engine_notice_events(engine));
        let patch = match executed {
            Ok(result) if result.changed => document_patch(result.patch_pair),
            Ok(_) => return SheetEdit::unchanged(events),
            Err(error) => {
                let reason = error.to_string();
                events.push(engine_error_notice(ids::NOTICE_EDIT_COMMAND_FAILED, error));
                return SheetEdit::failed(reason, events);
            }
        };
        self.settle_edit_on(Some(path), patch, ChangeCause::Edit, events)
    }

    /// One undo (`undo`) or redo of the engine history of the sheet at
    /// `path`. `stepped` is `false` when there is nothing to step; a grouped
    /// entry is refused, it moves other sheets too.
    pub(crate) fn step_history_at(&mut self, path: &Path, undo: bool) -> SheetStep {
        let mut events = Vec::new();
        let Some(engine) = self.engines.get(path) else {
            return Self::step_refused(format!("{} is not loaded", path.display()), events);
        };
        let group = if undo {
            engine.next_undo_group()
        } else {
            engine.next_redo_group()
        };
        // A run from the CLI or the socket that landed plain steps got a
        // group only so its outcome can name them (`request/undo_group.rs`).
        // A per-sheet undo or redo of it steps this sheet alone, as it did
        // before the grouping: the step leaves its group (so its redo is
        // plain too) and the sheet leaves the group's record, whose other
        // members stay. The window's Ctrl+Z moves the whole group instead.
        if let Some(group) = group
            && self
                .undo_groups
                .get(&group)
                .is_some_and(|record| record.kind == UndoGroupKind::Command)
        {
            if let Some(engine) = self.engines.get_mut(path) {
                engine.ungroup_next_step(undo);
            }
            if let Some(record) = self.undo_groups.get_mut(&group) {
                record.live.retain(|live| live != path);
                if recorded_members(record).is_empty() {
                    self.undo_groups.remove(&group);
                }
            }
        } else if let Some(group) = group {
            let reason = if self.agent_edits.labels.contains_key(&group) {
                "the next step is an agent's edit step; take it back with `revert`".to_string()
            } else {
                "the next step belongs to a project-wide run (annotate, replace or re-prefix) \
                 and moves other sheets too; undo it from the sheet it was run on"
                    .to_string()
            };
            return Self::step_refused(reason, events);
        }
        let Some(engine) = self.engines.get_mut(path) else {
            return Self::step_refused(format!("{} is not loaded", path.display()), events);
        };
        let (stepped, failure) = step_engine(engine, undo);
        let patch = match stepped {
            Ok(Some(pair)) => pair.document,
            Ok(None) => return Self::not_stepped(events),
            // Unreachable today: `Engine::undo` / `redo` never return `Err`.
            Err(error) => {
                let reason = error.to_string();
                events.push(engine_error_notice(failure, error));
                return Self::step_refused(reason, events);
            }
        };
        // A step never runs inside an agent's edit list: `edit_refusal`
        // refuses undo, redo and revert.
        debug_assert_ne!(
            self.agent_edits.target.as_deref(),
            Some(path),
            "a step inside an agent edit"
        );
        debug_assert_ne!(patch, DocumentPatch::NONE, "#2645: a step with no patch");
        self.settle(Some(path), patch, ChangeCause::Step, &mut events);
        SheetStep {
            stepped: true,
            refusal: None,
            events,
        }
    }

    /// The gateway's tail settles on the sheet the edit acted on: an agent's
    /// target during its run, which is what owes that sheet its refresh.
    fn settle_edit(
        &mut self,
        sheet: &Path,
        patch: DocumentPatch,
        events: Vec<CoreEvent>,
    ) -> SheetEdit {
        self.settle_edit_on(Some(sheet), patch, ChangeCause::Edit, events)
    }

    fn not_stepped(events: Vec<CoreEvent>) -> SheetStep {
        SheetStep {
            stepped: false,
            refusal: None,
            events,
        }
    }

    fn step_refused(reason: String, events: Vec<CoreEvent>) -> SheetStep {
        SheetStep {
            stepped: false,
            refusal: Some(reason),
            events,
        }
    }
}
