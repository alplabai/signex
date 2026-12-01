//! Footprint sketch updates — applying a redundancy pass that finished off
//! the UI thread (#1685).
//!
//! The solve that owed it already baked; this adds the pass's findings to
//! its output. The answer is for one generation of the sketch and is
//! applied only if that generation is still current.

use crate::app::FootprintDocument;
use crate::library::editor::footprint::sketch_dispatch::{
    logged_redundancy_skip, take_unlogged_warnings,
};
use crate::library::editor::footprint::sketch_warning::{SketchWarning, SolveWarning};
use crate::library::messages::FootprintEditorMsg;

pub(in crate::library::editor::footprint::updates) fn apply(
    editor: &mut FootprintDocument,
    msg: FootprintEditorMsg,
) {
    let FootprintEditorMsg::RedundancyChecked {
        instance,
        generation,
        footprint_idx,
        report,
    } = msg
    else {
        unreachable!("non-RedundancyChecked variant routed to sketch/redundancy.rs");
    };
    if instance != editor.draft.content.sketch_solve.instance() {
        return;
    }
    editor.draft.content.sketch_solve.finish_redundancy();
    if generation != editor.draft.content.sketch_solve.generation()
        || footprint_idx != editor.draft.active_idx
    {
        return;
    }
    editor.draft.content.sketch_solve.clear_redundancy_owed();
    let report = match report {
        Ok(report) => report,
        Err(failure) => {
            crate::diagnostics::log_warning(format!("Sketch redundancy check: {failure}"));
            return;
        }
    };
    let Some(solve) = editor.draft.content.last_solve.as_mut() else {
        return;
    };
    solve.redundant_constraints = report.redundant_constraints.clone();
    solve.redundancy_pending = false;
    for warning in &report.warnings {
        let warning = SketchWarning::Solve(*warning);
        if !editor.gui.state.solve_warnings.contains(&warning) {
            editor.gui.state.solve_warnings.push(warning);
        }
    }
    // A pass that completed ends the skip: a later skip is news again.
    if !report.warnings.contains(&SolveWarning::RedundancySkipped) {
        let skip = logged_redundancy_skip();
        editor
            .gui
            .state
            .logged_solve_warnings
            .retain(|w| *w != skip);
    }
    // The Messages panel, like every other solve warning (the bake does the same).
    for warning in take_unlogged_warnings(
        &editor.gui.state.solve_warnings,
        &mut editor.gui.state.logged_solve_warnings,
    ) {
        crate::diagnostics::log_warning(warning.log_line());
    }
    editor.gui.canvas_cache.clear();
}
