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

    /// Put the plain steps every sheet and board recorded after `mark` into
    /// one new command group and record which of them hold it (#2959). `None`
    /// (no id spent) when none recorded a step. The app side, which decides
    /// when a run's steps are grouped, is `crate::app::command::request::undo_group`.
    pub(crate) fn group_steps_after(&mut self, mark: StepMark) -> Option<UndoGroupId> {
        let group = UndoGroupId::new(self.next_undo_group);
        let mut sheets = UndoGroupSheets {
            kind: UndoGroupKind::Command,
            ..UndoGroupSheets::default()
        };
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
        if sheets.live.is_empty() && sheets.boards.is_empty() {
            return None;
        }
        self.next_undo_group += 1;
        self.record_undo_group(group, sheets);
        Some(group)
    }
}
