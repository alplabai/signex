//! The row of a footprint canvas sketch drag (`footprint_sketch_move`,
//! #3720): its first tick logs it, and each tick after adds its offset to the
//! row's `by`, so one drag reads as one row. Replay refuses it, as every
//! editor row. Ticks are timed by the app's clock port, which a test pins.

use serde_json::{Map, Value};

use super::editors::DRAG_RUN;
use crate::app::Signex;

/// The row a canvas drag logs, its ticks joined.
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
        sketch_drag_row(self, operands)
    }

    /// A drag's first tick logged row `seq` (when it ran): later ticks join
    /// it.
    pub(in crate::app::handlers) fn start_sketch_drag_row(&mut self, seq: Option<u64>) {
        start_sketch_drag_row(self, seq)
    }

    /// One more tick of the drag of row `seq`: its `by` adds to the row's.
    pub(in crate::app::handlers) fn continue_sketch_drag_row(
        &mut self,
        seq: u64,
        operands: &Map<String, Value>,
    ) {
        continue_sketch_drag_row(self, seq, operands)
    }
}

fn sketch_drag_row(app: &Signex, operands: &Map<String, Value>) -> Option<u64> {
    let (seq, at) = app.ui_state.command_replay.sketch_drag?;
    let newest = app.ui_state.command_log.log.rows().next_back()?;
    let same = |name: &str| newest.operands.get(name) == operands.get(name);
    let gap = (app.ui_state.io.clock.now() - at).to_std();
    let continues = newest.seq == seq
        && newest.command == DRAG_ROW
        && !newest.outcome.is_failed()
        && same("document")
        && same("entity")
        && gap.is_ok_and(|gap| gap < DRAG_RUN);
    continues.then_some(seq)
}

fn start_sketch_drag_row(app: &mut Signex, seq: Option<u64>) {
    let log = &app.ui_state.command_log.log;
    let Some(row) = seq.and_then(|seq| log.row(seq)) else {
        return;
    };
    if row.command == DRAG_ROW && !row.outcome.is_failed() {
        let now = app.ui_state.io.clock.now();
        app.ui_state.command_replay.sketch_drag = Some((row.seq, now));
    }
}

fn continue_sketch_drag_row(app: &mut Signex, seq: u64, operands: &Map<String, Value>) {
    let log = &mut app.ui_state.command_log.log;
    let total = log.row(seq).and_then(|row| offset(&row.operands));
    let (Some((x, y)), Some((dx, dy))) = (total, offset(operands)) else {
        return;
    };
    log.set_recorded(seq, "by", Value::String(format!("{},{}", x + dx, y + dy)));
    let now = app.ui_state.io.clock.now();
    app.ui_state.command_replay.sketch_drag = Some((seq, now));
    app.sync_command_log_panel_ctx();
}
