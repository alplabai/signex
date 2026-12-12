//! Footprint sketch updates — applying a drag solve that finished off the
//! UI thread (#1047).
//!
//! The drag tick already moved the geometry; this applies the solver's
//! answer to it. The answer is for one generation of the sketch and is
//! applied only if that generation is still current — an edit made while
//! the solve ran makes it stale, and a stale answer changes nothing (the
//! follow-up solve for the newer sketch is started by the caller).

use std::path::Path;
use std::sync::Arc;

use uuid::Uuid;

use signex_i18n::{I18n, ids};
use signex_sketch::{SketchError, SolveError};

use crate::app::FootprintDocument;
use crate::library::editor::footprint::sketch_bake::{bake_solution, discard_failed_solve};
use crate::library::editor::footprint::sketch_conflict::drop_dangling_selection;
use crate::library::editor::footprint::sketch_dispatch::report_solve_failure;
use crate::library::editor::footprint::sketch_solve_task::{
    SketchSolveRequest, SolveOutcome, SolvePurpose, UnsolvedEdits, run_solve_inline,
    snapshot_request,
};
use crate::library::editor::footprint::state::conflict::name_conflict;
use crate::library::messages::FootprintEditorMsg;

pub(in crate::library::editor::footprint::updates) fn apply(
    editor: &mut FootprintDocument,
    msg: FootprintEditorMsg,
) {
    let FootprintEditorMsg::SketchSolved {
        instance,
        generation,
        footprint_idx,
        purpose,
        outcome,
    } = msg
    else {
        unreachable!("non-SketchSolved variant routed to sketch/solved.rs");
    };
    match purpose {
        SolvePurpose::Edit => apply_solved(editor, instance, generation, footprint_idx, outcome),
        SolvePurpose::Display => {
            apply_display_solve(editor, instance, generation, footprint_idx, &outcome)
        }
    }
}

/// Show the display solve a footprint opened with (#2468). Nothing is baked
/// and the document stays clean. A stale answer changes nothing: another
/// editor instance or footprint, an edit, undo or inline solve since the
/// snapshot (each moves the generation), or a solve already shown.
fn apply_display_solve(
    editor: &mut FootprintDocument,
    instance: Uuid,
    generation: u64,
    footprint_idx: usize,
    outcome: &SolveOutcome,
) {
    let slot = &editor.draft.content.sketch_solve;
    let current = instance == slot.instance()
        && generation == slot.generation()
        && footprint_idx == editor.draft.active_idx
        && editor.draft.content.last_solve.is_none();
    if !current {
        return;
    }
    match outcome {
        SolveOutcome::Solved { out, .. } => {
            editor
                .draft
                .content
                .sketch_solve
                .set_redundancy_owed(out.redundancy_pending);
            editor.draft.content.last_solve = Some((**out).clone());
            editor.gui.canvas_cache.clear();
        }
        SolveOutcome::ResolveFailed(e) => tracing::debug!(
            target: "signex::sketch",
            error = %e,
            "the opened footprint's parameters did not resolve; it opens unsolved"
        ),
        SolveOutcome::SolveFailed(e) => tracing::debug!(
            target: "signex::sketch",
            error = %e,
            "the opened footprint's sketch did not solve; it opens unsolved"
        ),
    }
}

/// Solve now, on this thread, whatever drag solve is owed — for the moment
/// something is about to read or replace the sketch and must not see it
/// half-solved: a save, an edit that records its own undo step, a switch
/// to another footprint. A rejection is handled exactly as when the result
/// arrives from the task. Any task still running is made stale. A settle
/// that ends with a solve still owed is a rejection (ADR-0008 D11).
pub(crate) fn settle_pending_inline(editor: &mut FootprintDocument) {
    /// A rejection owes one more solve, of the sketch it restored.
    const MAX_ROUNDS: usize = 3;
    if !editor.draft.content.sketch_solve.is_solve_owed() {
        return;
    }
    for _ in 0..MAX_ROUNDS {
        if !editor.draft.content.sketch_solve.is_solve_owed() {
            break;
        }
        let Some(request) = snapshot_request(editor) else {
            break;
        };
        solve_inline(editor, request);
    }
    if editor.draft.content.sketch_solve.is_solve_owed() {
        roll_back_unsolved(editor);
    }
    editor.draft.content.sketch_solve.supersede();
}

/// Solve `request` on this thread and apply the answer. The solve takes the
/// one owed, as a started task does, so a settle it solved owes nothing.
fn solve_inline(editor: &mut FootprintDocument, request: SketchSolveRequest) {
    editor.draft.content.sketch_solve.claim(None);
    apply(editor, run_solve_inline(request));
}

/// A settle that ends unsolved is a rejected solve, rolled back as owed
/// work admission denies (ADR-0008 D11, D9): Messages names the rule, and
/// the sketch it restores is solved again.
fn roll_back_unsolved(editor: &mut FootprintDocument) {
    // The editor holds no UI language: Messages words the line in en-US, as
    // it does the sketch warnings (DECISIONS 2026-11-27, #2571).
    crate::diagnostics::log_warning(unsolved_line(&I18n::off_screen(), &editor.path));
    if take_back_owed(editor)
        && let Some(request) = snapshot_request(editor)
    {
        solve_inline(editor, request);
    }
}

/// The Messages line for a settle that ended unsolved at `path`, in
/// `i18n`'s language; the rule id is never translated.
pub(super) fn unsolved_line(i18n: &I18n, path: &Path) -> String {
    let rule = signex_commands::admission::RuleId::SketchUnsolved.name();
    i18n.message_plain(
        ids::COMMAND_NEEDS_SKETCH_UNSOLVED,
        &[
            ("document", path.display().to_string().into()),
            ("rule", rule.into()),
        ],
    )
}

/// Take the batch a solve is owed for back to its last finished state, as a
/// rejected solve is (ADR-0003 D3; ADR-0008 D9). The sketch it restores owes
/// one more solve. `false` when no batch is owed.
pub(crate) fn take_back_owed(editor: &mut FootprintDocument) -> bool {
    let (unsolved, _) = editor.draft.content.sketch_solve.take_settled();
    let Some(batch) = unsolved else {
        return false;
    };
    take_back(editor, batch);
    true
}

fn apply_solved(
    editor: &mut FootprintDocument,
    instance: Uuid,
    generation: u64,
    footprint_idx: usize,
    outcome: Arc<SolveOutcome>,
) {
    if instance != editor.draft.content.sketch_solve.instance() {
        return;
    }
    editor.draft.content.sketch_solve.finish_flight(generation);
    if generation != editor.draft.content.sketch_solve.generation()
        || footprint_idx != editor.draft.active_idx
    {
        return;
    }
    let outcome = Arc::try_unwrap(outcome).unwrap_or_else(|shared| (*shared).clone());
    let (mut unsolved, after_revert) = editor.draft.content.sketch_solve.take_settled();
    // A current answer changes the content: baked, put back or reported.
    editor.draft.note_change();
    if !after_revert {
        editor.gui.state.solve_warnings.clear();
    }
    let rejected = matches!(
        &outcome,
        SolveOutcome::SolveFailed(SolveError::OverConstrained(ids)) if !ids.is_empty()
    );
    // An accepted batch (anything but a rejection) leaves one undo step.
    if !rejected && let Some(batch) = unsolved.take() {
        collapse_batch_history(editor, batch);
    }
    match outcome {
        SolveOutcome::Solved { resolved, out } => {
            editor.with_parts(|state, content, primitive| {
                state.conflict.clear();
                if let Err(e) = bake_solution(state, content, primitive, &resolved, *out) {
                    report_solve_failure(state, &e);
                }
            });
        }
        SolveOutcome::ResolveFailed(e) => {
            let error = SketchError::Expr(e);
            editor.with_parts(|state, _, _| report_solve_failure(state, &error));
        }
        SolveOutcome::SolveFailed(SolveError::OverConstrained(ids)) if !ids.is_empty() => {
            reject_conflicting_edit(editor, ids, unsolved);
        }
        SolveOutcome::SolveFailed(e) => {
            // A failed re-solve of a sketch a rejection just restored is
            // logged only, as the inline path does.
            let error = discard_failed_solve(&mut editor.gui.state, &mut editor.draft.content, e);
            if !after_revert {
                editor.with_parts(|state, _, _| report_solve_failure(state, &error));
            }
        }
    }
    editor.gui.canvas_cache.clear();
}

/// Put the history back to where the batch began, against the anchor the
/// batch recorded rather than a count of its ticks: the steps that predate
/// the drag (the first `history_len_before - evictions` of the history, with
/// any that fell off restored from `evicted`) and nothing after them. Warns
/// if the history is not what the anchor says, and still settles against the
/// anchor: the batch's steps are unsolved states and must not survive.
fn rewind_history_to_batch_start(editor: &mut FootprintDocument, batch: &mut UnsolvedEdits) {
    let prefix = batch.history_len_before.saturating_sub(batch.evictions);
    // A drag long enough to push its own first step off the bottom leaves
    // nothing at the anchor to compare; that is expected, not an anomaly.
    let first_step_evicted = batch.evictions > batch.history_len_before;
    let intact = editor.draft.history.undo_len() >= prefix
        && (first_step_evicted
            || match (
                &batch.first_step,
                editor.draft.history.undo_steps().get(prefix),
            ) {
                (Some(first), Some(at)) => at.file == first.file,
                (None, None) => true,
                _ => false,
            });
    if !intact {
        crate::diagnostics::log_warning(
            "Sketch drag: the undo history changed while its solve was pending; \
             the drag's steps were reset to the state before it",
        );
    }
    editor.draft.history.undo_steps_mut().truncate(prefix);
    let evicted = std::mem::take(&mut batch.evicted);
    editor
        .draft
        .history
        .undo_steps_mut()
        .splice(0..0, evicted.into_iter().take(batch.history_len_before));
}

/// The drag's ticks each recorded an undo step, and every one of them but
/// the first is a state nobody solved. The solve has landed, so the batch
/// becomes the one step a committed edit is: the first tick's, the last
/// solved state before the drag. History then holds only solved states,
/// which is what lets undo, redo and save trust what they restore.
fn collapse_batch_history(editor: &mut FootprintDocument, mut batch: UnsolvedEdits) {
    let Some(first_step) = batch.first_step.clone() else {
        return;
    };
    rewind_history_to_batch_start(editor, &mut batch);
    let cap = editor.draft.history.cap();
    let steps = editor.draft.history.undo_steps_mut();
    steps.push(first_step);
    if steps.len() > cap {
        steps.remove(0);
    }
    // The rewrite dropped or re-added steps by hand: a save point that sat
    // on a step it removed cannot be told from here. A batch that never
    // pushed a step off a full history kept every depth below the drag, so
    // only that case keeps the point (#1854).
    if batch.evictions > 0 {
        editor.draft.history.forget();
    }
    editor.draft.history.settle_point();
}

/// The drag over-constrained the sketch: put it back as it was before the
/// first unsolved tick, take back the undo steps and dirty flag those ticks
/// left, and highlight the conflict — what the inline path does for a
/// rejected edit. The restored sketch is solved again by a follow-up solve.
fn reject_conflicting_edit(
    editor: &mut FootprintDocument,
    ids: Vec<signex_sketch::id::ConstraintId>,
    unsolved: Option<UnsolvedEdits>,
) {
    let error = discard_failed_solve(
        &mut editor.gui.state,
        &mut editor.draft.content,
        SolveError::OverConstrained(ids.clone()),
    );
    let Some(unsolved) = unsolved else {
        editor.with_parts(|state, _, _| report_solve_failure(state, &error));
        return;
    };
    // Read the named constraints' entities now: a rejected edit's own
    // constraint disappears with the take-back below.
    let (rows, named_entities) = name_conflict(&ids, editor.primitive().sketch.as_ref());
    take_back(editor, unsolved);
    editor.with_parts(|state, _, _| {
        state.conflict.record_rejection(ids, rows, named_entities);
        report_solve_failure(state, &error);
    });
}

/// The take-back of a rejected batch: the sketch goes back to `revert_to`,
/// and the undo steps, redo stack and dirty flag its ticks left are given
/// back. The restored sketch owes one more solve.
fn take_back(editor: &mut FootprintDocument, mut unsolved: UnsolvedEdits) {
    editor.with_parts(|state, content, primitive| {
        primitive.sketch = unsolved.revert_to.take();
        drop_dangling_selection(state, primitive);
        content.sketch_solve.resolve_after_revert();
    });
    if unsolved.first_step.is_some() {
        rewind_history_to_batch_start(editor, &mut unsolved);
    }
    if let Some(redo) = unsolved.redo_before.take()
        && !editor.draft.history.can_redo()
    {
        *editor.draft.history.redo_steps_mut() = redo;
    }
    if let Some(dirty_before) = unsolved.dirty_before {
        // The point is given back only when the rewind restored every step
        // the ticks pushed off a full history; else it is forgotten.
        let point = match unsolved.point_before {
            Some(point) if unsolved.evictions <= unsolved.history_len_before => point,
            _ => crate::app::SavePoint::unknown(),
        };
        editor.draft.give_back_rejected_edit(point, dirty_before);
    }
}
