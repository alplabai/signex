//! Stamping undo steps with the request that made them (#3067), as core
//! operations of [`DocumentState`]: every history the document state keeps.
//! The app side, which also stamps the board sketch session, is
//! `crate::app::command::request::provenance`. Rules: `docs/PROVENANCE.md`.

use std::sync::Arc;

use signex_engine::{StepMark, StepProvenance, UndoGroupId};

use super::DocumentState;
use crate::app::core::undo_groups::{UndoGroupKind, UndoGroupSheets};

impl DocumentState {
    /// Give `provenance` to the steps recorded after `mark` in every undo
    /// history held here: sheets, boards, symbol and footprint editors,
    /// block diagrams, component rows, and each project's General, rule and
    /// net-class histories.
    pub(crate) fn stamp_steps_after(&mut self, mark: StepMark, provenance: &Arc<StepProvenance>) {
        for engine in self.engines.values_mut() {
            engine.stamp_steps_after(mark, provenance);
        }
        for engine in self.board_engines_mut() {
            engine.stamp_steps_after(mark, provenance);
        }
        for editor in self.symbol_editors.values_mut() {
            editor.stamp_steps_after(mark, provenance);
        }
        for editor in self.footprint_editors.values_mut() {
            editor.stamp_steps_after(mark, provenance);
        }
        for editor in self.block_diagrams.editors.values_mut() {
            editor.stamp_steps_after(mark, provenance);
        }
        for history in self.general_history.values_mut() {
            history.stamp_steps_after(mark, provenance);
        }
        for history in self.rules_history.values_mut() {
            history.stamp_steps_after(mark, provenance);
        }
        for history in self.net_class_history.values_mut() {
            history.stamp_steps_after(mark, provenance);
        }
        for draft in self.row_drafts.values_mut() {
            draft.history.stamp_steps_after(mark, provenance);
        }
    }

    /// Close every open typing run held here, so the next edit is a step of
    /// its own.
    pub(crate) fn end_typing_runs(&mut self) {
        for engine in self.engines.values_mut() {
            engine.end_field_edit_run();
        }
        for editor in self.symbol_editors.values_mut() {
            editor.draft.last_edit_key = None;
        }
        for editor in self.footprint_editors.values_mut() {
            editor.clear_edit_coalescing();
        }
        for history in self.general_history.values_mut() {
            history.close_run();
        }
    }

    /// Close the open typing run on the sheet at `path` only, so its next
    /// edit is a step of its own.
    pub(crate) fn end_typing_run_on(&mut self, path: &std::path::Path) {
        if let Some(engine) = self.engines.get_mut(path) {
            engine.end_field_edit_run();
        }
    }

    /// Close the open typing run in project `id`'s General history only, so
    /// its next edit is a step of its own.
    pub(crate) fn end_project_typing_run(&mut self, id: crate::app::state::ProjectId) {
        if let Some(history) = self.general_history.get_mut(&id) {
            history.close_run();
        }
    }

    /// Close the open typing run on the sheet being edited, so its next
    /// edit is a step of its own.
    pub(crate) fn end_edit_typing_run(&mut self) {
        if let Some(engine) = self.edit_engine_mut() {
            engine.end_field_edit_run();
        }
    }

    /// Mark how the next text edit on the sheet being edited edits its label
    /// (`Engine::mark_text_edit`: a keystroke or the rename's commit); `None`
    /// clears the mark.
    pub(crate) fn mark_text_edit(&mut self, mark: Option<signex_engine::TextMark>) {
        if let Some(engine) = self.edit_engine_mut() {
            engine.mark_text_edit(mark);
        }
    }

    /// [`Self::mark_text_edit`] on the sheet at `sheet`, in view or not.
    pub(crate) fn mark_text_edit_on(
        &mut self,
        sheet: &std::path::Path,
        mark: Option<signex_engine::TextMark>,
    ) {
        if let Some(engine) = self.engines.get_mut(sheet) {
            engine.mark_text_edit(mark);
        }
    }

    /// The text of label `id` on the sheet being edited.
    pub(crate) fn edit_label_text(&self, id: uuid::Uuid) -> Option<String> {
        self.label_text_on(self.edit_path()?, id)
    }

    /// The text of label `id` on the sheet at `sheet`.
    pub(crate) fn label_text_on(&self, sheet: &std::path::Path, id: uuid::Uuid) -> Option<String> {
        let engine = self.engines.get(sheet)?;
        let label = engine.document().labels.iter().find(|l| l.uuid == id)?;
        Some(label.text.clone())
    }

    /// Each open sheet with a label rename typed in Properties and not
    /// committed yet, with that label (`Engine::typed_label`).
    pub(crate) fn typed_labels(&self) -> Vec<(std::path::PathBuf, uuid::Uuid)> {
        (self.engines.iter())
            .filter_map(|(path, engine)| Some((path.clone(), engine.typed_label()?)))
            .collect()
    }

    /// Close the typed label rename of the sheet at `sheet`, committed or
    /// not, so it is not committed again (`Engine::forget_typed_label`).
    pub(crate) fn forget_typed_label_on(&mut self, sheet: &std::path::Path) {
        if let Some(engine) = self.engines.get_mut(sheet) {
            engine.forget_typed_label();
        }
    }

    /// Put the plain steps every sheet and board recorded after `mark` into
    /// one new command group and record which of them hold it (#2959). `None`
    /// (no id spent) when none recorded a step. The app side, which decides
    /// when a run's steps are grouped, is `crate::app::command::request::undo_group`.
    pub(crate) fn group_steps_after(&mut self, mark: StepMark) -> Option<UndoGroupId> {
        self.prune_command_groups();
        let group = UndoGroupId::new(self.next_undo_group);
        let sheets = UndoGroupSheets {
            kind: UndoGroupKind::Command,
            ..UndoGroupSheets::default()
        };
        self.group_documents_after(mark, group, sheets)
    }

    /// The person's Update PCB Execute on `board` (#4175): when it put a
    /// step in a project's net-class or rules history after `mark`, that
    /// step and the board step it made go into one new group the board's
    /// Undo and Redo reach. `None` (no id spent) when it stepped neither: a
    /// board-only Execute stays a plain board step.
    pub(crate) fn group_update_pcb_steps(
        &mut self,
        mark: StepMark,
        board: &std::path::Path,
    ) -> Option<UndoGroupId> {
        self.prune_command_groups();
        let group = UndoGroupId::new(self.next_undo_group);
        if !self.group_project_steps_after(mark, group) {
            return None;
        }
        let reach = crate::app::core::undo_groups::BoardReach {
            board: board.to_path_buf(),
            mark,
            undone_at: None,
        };
        let sheets = UndoGroupSheets {
            kind: UndoGroupKind::UpdatePcb,
            board_reach: Some(reach),
            ..UndoGroupSheets::default()
        };
        self.group_documents_after(mark, group, sheets)
    }

    /// Put the plain steps every sheet and board recorded after `mark` into
    /// `group` and record it as `sheets`, with the project histories that
    /// hold it. `None` when no history took it.
    fn group_documents_after(
        &mut self,
        mark: StepMark,
        group: UndoGroupId,
        mut sheets: UndoGroupSheets,
    ) -> Option<UndoGroupId> {
        for (path, engine) in &mut self.engines {
            if engine.group_steps_after(mark, group) > 0 {
                sheets.live.push(path.clone());
            }
        }
        for (path, board) in &mut self.boards {
            if board.group_steps_after(mark, group) > 0 {
                sheets.boards.push(path.clone());
            }
        }
        // A run that stepped only a project history (a net-class or rules
        // edit) gets a group of its own too (#4078), so its client can
        // revert it. The id is new, so a history holds it only when this
        // run's steps took it, here or in the caller first (#4175).
        self.group_project_steps_after(mark, group);
        let project_steps = self.project_history_holds(group);
        if !sheets.has_documents() && !project_steps {
            return None;
        }
        self.note_project_members(group, &mut sheets);
        self.next_undo_group += 1;
        self.record_undo_group(group, sheets);
        Some(group)
    }

    /// Put the plain steps every sheet and board recorded after `mark` into
    /// `group`, the group the run minted itself (#4146), and record every
    /// sheet and board that holds it. Nothing changes when there are none.
    /// Whether any step joined it; a command joining a group its client
    /// named (#4166) folds its steps the same way.
    pub(crate) fn fold_steps_into(&mut self, mark: StepMark, group: UndoGroupId) -> bool {
        let mut folded = false;
        for engine in self.engines.values_mut() {
            folded |= engine.group_steps_after(mark, group) > 0;
        }
        for board in self.boards.values_mut() {
            folded |= board.group_steps_after(mark, group) > 0;
        }
        folded |= self.group_project_steps_after(mark, group);
        if !folded {
            return false;
        }
        let kind = if self.agent_edits.labels.contains_key(&group) {
            UndoGroupKind::AgentEdit
        } else {
            UndoGroupKind::Command
        };
        let mut record = self.undo_groups.remove(&group).unwrap_or(UndoGroupSheets {
            kind,
            ..UndoGroupSheets::default()
        });
        for (path, engine) in &self.engines {
            if engine.has_undo_group(group) && !record.live.contains(path) {
                record.live.push(path.clone());
            }
        }
        for (path, board) in &self.boards {
            if board.has_undo_group(group) && !record.boards.contains(path) {
                record.boards.push(path.clone());
            }
        }
        self.note_project_members(group, &mut record);
        self.record_undo_group(group, record);
        true
    }

    /// Drop the record of every command group (and person's Update PCB
    /// group, #4175) no sheet or board history holds any more, on its undo
    /// or redo side (#3573): no step reaches it.
    /// A group one history still holds keeps its record even when another
    /// member was saved and closed, so its step refuses (#2760). A record
    /// first loses the projects whose history no longer holds the group
    /// (#4078).
    fn prune_command_groups(&mut self) {
        self.forget_unheld_project_members();
        let unheld: Vec<UndoGroupId> = (self.undo_groups.iter())
            .filter(|(group, record)| {
                matches!(
                    record.kind,
                    UndoGroupKind::Command | UndoGroupKind::UpdatePcb
                ) && !self.record_held(**group, record)
            })
            .map(|(group, _)| *group)
            .collect();
        for group in unheld {
            self.undo_groups.remove(&group);
        }
    }

    /// Whether a history keeps `record`'s group within reach: a sheet or
    /// board history, or, for a record that names a project's net-class or
    /// rules history, one of those (#4078). A record whose board closed
    /// stays while its project step does, so the step refuses as out of
    /// reach instead of losing its group.
    fn record_held(&self, group: UndoGroupId, record: &UndoGroupSheets) -> bool {
        self.history_holds(group)
            || (record.has_project_members() && self.project_history_holds(group))
    }

    /// Whether an open or parked sheet or board history holds `group`.
    pub(super) fn history_holds(&self, group: UndoGroupId) -> bool {
        self.engines
            .values()
            .any(|engine| engine.holds_group(group))
            || (self.boards.values())
                .chain(self.parked_pcb_boards.values())
                .any(|board| board.holds_group(group))
    }
}
