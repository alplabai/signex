//! The target check of a sketch drag (`footprint_sketch_move`, #3720): the
//! footprint's whole sketch before the row's first tick. The row runs again
//! only on that sketch, so it cannot move an entity on from where it left it.

use std::path::Path;
use std::time::Instant;

use serde_json::{Map, Value};
use signex_i18n::{Translatable, ids};

use super::editors::DRAG_RUN;
use super::run::{document_closed, document_name};
use super::sheet_guard::TargetGuard;
use crate::app::Signex;
use crate::panels::command_log::LogRow;

/// The row a canvas drag logs, its ticks joined (#3720).
const DRAG_ROW: &str = "footprint_sketch_move";

/// The `by` offset of `operands`, as (dx, dy) mm.
fn offset(operands: &Map<String, Value>) -> Option<(f64, f64)> {
    let (dx, dy) = operands.get("by")?.as_str()?.split_once(',')?;
    Some((dx.trim().parse().ok()?, dy.trim().parse().ok()?))
}

impl Signex {
    /// The row a canvas drag tick with `operands` continues: the newest row,
    /// a drag of the same entity of the same footprint whose last tick came
    /// under [`DRAG_RUN`] ago.
    pub(in crate::app::handlers) fn sketch_drag_row(
        &self,
        operands: &Map<String, Value>,
    ) -> Option<u64> {
        let (seq, at) = self.ui_state.command_replay.last_gesture?;
        let newest = self.ui_state.command_log.log.rows().next_back()?;
        let same = |name: &str| newest.operands.get(name) == operands.get(name);
        let continues = newest.seq == seq
            && newest.command == DRAG_ROW
            && !newest.outcome.is_failed()
            && same("document")
            && same("entity")
            && at.elapsed() < DRAG_RUN;
        continues.then_some(seq)
    }

    /// A drag's first tick logged row `seq` (when it ran): later ticks join
    /// it.
    pub(in crate::app::handlers) fn start_sketch_drag_row(&mut self, seq: Option<u64>) {
        let log = &self.ui_state.command_log.log;
        let Some(row) = seq.and_then(|seq| log.row(seq)) else {
            return;
        };
        if row.command == DRAG_ROW && !row.outcome.is_failed() {
            self.ui_state.command_replay.last_gesture = Some((row.seq, Instant::now()));
        }
    }

    /// One more tick of the drag of row `seq`: its `by` adds to the row's.
    pub(in crate::app::handlers) fn continue_sketch_drag_row(
        &mut self,
        seq: u64,
        operands: &Map<String, Value>,
    ) {
        let log = &mut self.ui_state.command_log.log;
        let total = log.row(seq).and_then(|row| offset(&row.operands));
        let (Some((x, y)), Some((dx, dy))) = (total, offset(operands)) else {
            return;
        };
        log.set_recorded(seq, "by", Value::String(format!("{},{}", x + dx, y + dy)));
        self.ui_state.command_replay.last_gesture = Some((seq, Instant::now()));
        self.sync_command_log_panel_ctx();
    }

    /// The sketch of the footprint open at `document`, as the drag finds it.
    pub(super) fn read_sketch_guard(&self, document: &Path) -> Option<TargetGuard> {
        let editor = self.document_state.footprint_editors.get(document)?;
        let sketch = editor.primitive().sketch.clone()?;
        Some(TargetGuard::Sketch(Box::new(sketch)))
    }

    /// Why row `row` of a sketch drag cannot run now: it has no operands or
    /// no guard, its footprint is closed, or the sketch changed since.
    pub(super) fn sketch_refusal(&self, row: &LogRow) -> Option<Translatable> {
        let label = || row.label.clone();
        if !row.has_given_operands() {
            return Some(
                Translatable::new(ids::COMMAND_LOG_REPLAY_NOT_REPLAYABLE).arg("command", label()),
            );
        }
        let guard = self.ui_state.command_replay.target_guard_of(row.seq);
        let Some(TargetGuard::Sketch(found)) = guard.as_deref() else {
            return Some(
                Translatable::new(ids::COMMAND_LOG_REPLAY_NOTHING_TO_CHECK).arg("command", label()),
            );
        };
        let Some(document) = row.document.as_deref() else {
            return Some(Translatable::new(ids::COMMAND_LOG_REPLAY_NO_TARGETS));
        };
        let Some(editor) = self.document_state.footprint_editors.get(document) else {
            return Some(document_closed(document));
        };
        if editor.primitive().sketch.as_ref() == Some(found.as_ref()) {
            return None;
        }
        Some(
            Translatable::new(ids::COMMAND_LOG_REPLAY_STATE_CHANGED)
                .arg("command", label())
                .arg("document", document_name(document)),
        )
    }
}
