//! Running the footprint sketch solve off the UI thread (#1047).
//!
//! A drag re-solves the sketch on every cursor tick, and a solve slower
//! than a frame freezes the UI for that long. A drag tick therefore moves
//! the geometry at once, notes that a solve is owed, and returns a
//! `Task` that runs the solver on a snapshot; the answer comes back as
//! [`FootprintEditorMsg::SketchSolved`] and is applied only if no edit has
//! happened since.
//!
//! The pieces:
//! - [`SketchSolveRequest`] / [`SolveOutcome`] — the `Send + 'static`
//!   snapshot in and the solver's answer out. [`run_solve`] is the pure
//!   function in between; it touches no editor state.
//! - [`SketchSolveSlot`] — per-editor bookkeeping: the generation counter,
//!   whether a solve is in flight, and what a rejected result must undo.
//! - [`dispatch_pending`] — turns "a solve is owed" into at most one
//!   in-flight `Task`.
//!
//! Applying a result is `updates::sketch::solved`; baking it is
//! [`super::sketch_bake`], shared with the inline path.

use crate::library::editor::footprint::state::FootprintContent;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use iced::Task;
use signex_expr::ExprError;
use signex_sketch::solver::{FullSolveOutput, Solver};
use signex_sketch::{SketchData, SolveError, parameter};
use uuid::Uuid;

use super::sketch_dispatch::apply_edit_inner;
use super::sketch_mode::SketchEdit;
use super::state::FootprintEditorState;
pub use crate::app::footprint_solve::SketchSolveSlot;
pub(crate) use crate::app::footprint_solve::{SettledTick, UnsolvedEdits};
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};
use signex_library::primitive::footprint::Footprint;

/// What the solver needs, owned: a snapshot of the sketch and the solver
/// settings, tagged with the generation it was taken at.
#[derive(Debug, Clone)]
pub struct SketchSolveRequest {
    instance: Uuid,
    generation: u64,
    footprint_idx: usize,
    sketch: SketchData,
    solver: Solver,
    purpose: SolvePurpose,
}

/// What a solve answer is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SolvePurpose {
    /// An edit's solve: the answer is baked into the footprint.
    Edit,
    /// The solve a footprint is opened with (#2468): shown, never baked,
    /// and dropped if anything solved or edited the sketch first.
    Display,
}

impl SketchSolveRequest {
    /// The generation this snapshot was taken at.
    pub fn generation(&self) -> u64 {
        self.generation
    }
}

/// The solver's answer to one [`SketchSolveRequest`].
#[derive(Debug, Clone)]
pub enum SolveOutcome {
    Solved {
        resolved: HashMap<String, f64>,
        out: Box<FullSolveOutput>,
    },
    /// A parameter expression did not parse or evaluate; nothing solved.
    ResolveFailed(ExprError),
    SolveFailed(SolveError),
}

/// Solve the snapshot and package the answer as the message that carries
/// it back to the editor. Pure: runs on whichever thread the `Task`
/// lands on, and in tests runs inline.
///
/// A panic in the solver is caught and returned as a failed solve: a
/// `Task` that panicked would never deliver its message, and the editor
/// would wait for it forever.
pub fn run_solve(request: SketchSolveRequest) -> FootprintEditorMsg {
    run_solve_with(request, solve_sketch)
}

/// [`run_solve`] for the UI thread: the redundancy pass is left out of the
/// solve and owed to [`super::sketch_redundancy_task`] (#1685).
pub fn run_solve_inline(request: SketchSolveRequest) -> FootprintEditorMsg {
    run_solve_with(request, |sketch, solver| {
        solve_resolved(sketch, |resolved| {
            solver.solve_deferring_redundancy(sketch, resolved)
        })
    })
}

/// The real solve: resolve the parameters, then run the solver.
fn solve_sketch(sketch: &SketchData, solver: &Solver) -> SolveOutcome {
    solve_resolved(sketch, |resolved| solver.solve(sketch, resolved))
}

fn solve_resolved(
    sketch: &SketchData,
    solve: impl FnOnce(&HashMap<String, f64>) -> Result<FullSolveOutput, SolveError>,
) -> SolveOutcome {
    match parameter::resolve(&sketch.parameters) {
        Err(e) => SolveOutcome::ResolveFailed(e),
        Ok(resolved) => match solve(&resolved) {
            Ok(out) => SolveOutcome::Solved {
                resolved,
                out: Box::new(out),
            },
            Err(e) => SolveOutcome::SolveFailed(e),
        },
    }
}

/// [`run_solve`] with the solving step injectable, so a panicking one can
/// be tested.
pub(super) fn run_solve_with(
    request: SketchSolveRequest,
    solve: impl FnOnce(&SketchData, &Solver) -> SolveOutcome,
) -> FootprintEditorMsg {
    let SketchSolveRequest {
        instance,
        generation,
        footprint_idx,
        sketch,
        solver,
        purpose,
    } = request;
    let outcome =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| solve(&sketch, &solver)))
            .unwrap_or_else(|payload| {
                let reason = payload
                    .downcast_ref::<&str>()
                    .map(|s| (*s).to_owned())
                    .or_else(|| payload.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "unknown panic".to_owned());
                SolveOutcome::SolveFailed(SolveError::Internal(format!(
                    "the solver panicked: {reason}"
                )))
            });
    solved_message(instance, generation, footprint_idx, purpose, outcome)
}

fn solved_message(
    instance: Uuid,
    generation: u64,
    footprint_idx: usize,
    purpose: SolvePurpose,
    outcome: SolveOutcome,
) -> FootprintEditorMsg {
    FootprintEditorMsg::SketchSolved {
        instance,
        generation,
        footprint_idx,
        purpose,
        outcome: Arc::new(outcome),
        logged: Arc::default(),
    }
}

/// Run `solve` and keep in its answer the Messages lines this thread logged
/// while it ran (the solver's warnings, #3687).
pub(super) fn with_logged_lines(solve: impl FnOnce() -> FootprintEditorMsg) -> FootprintEditorMsg {
    let caught = crate::diagnostics::Capture::begin();
    let mut msg = solve();
    if let FootprintEditorMsg::SketchSolved { logged, .. } = &mut msg {
        *logged = Arc::new(caught.finish());
    }
    msg
}

/// [`run_solve`] on tokio's blocking pool, so a CPU-bound solve does not
/// occupy an async worker. Lives in the `Task`'s future; the runtime is
/// iced's tokio executor. A display solve leaves the redundancy pass out,
/// as the inline path does, and owes it once it is shown.
async fn run_solve_blocking(request: SketchSolveRequest) -> FootprintEditorMsg {
    let (instance, generation, footprint_idx, purpose) = (
        request.instance,
        request.generation,
        request.footprint_idx,
        request.purpose,
    );
    let solve = move || {
        with_logged_lines(|| match purpose {
            SolvePurpose::Edit => run_solve(request),
            SolvePurpose::Display => run_solve_inline(request),
        })
    };
    match crate::io_ports::worker::run_job(solve).await {
        Ok(msg) => msg,
        Err(e) => solved_message(
            instance,
            generation,
            footprint_idx,
            purpose,
            SolveOutcome::SolveFailed(SolveError::Internal(format!("the solve task failed: {e}"))),
        ),
    }
}

/// Apply a drag-tick edit to the sketch without solving it: the geometry
/// moves now, the solve follows off-thread. Mirrors the first half of the
/// inline path (`mutate_solve_or_revert`): the old conflict highlight goes
/// as soon as the user moves again.
pub(super) fn apply_sketch_edit_deferred(
    state: &mut FootprintEditorState,
    content: &mut FootprintContent,
    footprint: &mut Footprint,
    edit: SketchEdit,
) {
    let before = if !content.sketch_solve.has_unsolved() {
        footprint.sketch.clone()
    } else {
        None
    };
    state.conflict.clear();
    apply_edit_inner(footprint, edit);
    content.sketch_solve.note_edit(&before);
}

/// The snapshot of the editor's sketch a solve would run on right now, or
/// `None` when it has no sketch.
pub fn snapshot_request(editor: &crate::app::FootprintDocument) -> Option<SketchSolveRequest> {
    Some(SketchSolveRequest {
        instance: editor.draft.content.sketch_solve.instance(),
        generation: editor.draft.content.sketch_solve.generation(),
        footprint_idx: editor.draft.active_idx,
        sketch: editor.primitive().sketch.clone()?,
        solver: editor.draft.content.sketch_solver.clone(),
        purpose: SolvePurpose::Edit,
    })
}

/// [`snapshot_request`] for the display solve a footprint opens with.
pub fn snapshot_display_request(
    editor: &crate::app::FootprintDocument,
) -> Option<SketchSolveRequest> {
    snapshot_request(editor).map(|request| SketchSolveRequest {
        purpose: SolvePurpose::Display,
        ..request
    })
}

/// Start the display solve of every footprint editor opened since the last
/// call (#2468).
pub(crate) fn dispatch_open_solves(
    editors: &mut HashMap<std::path::PathBuf, crate::app::FootprintDocument>,
) -> Task<LibraryMessage> {
    Task::batch(
        editors
            .iter_mut()
            .map(|(path, editor)| dispatch_open_solve(editor, path)),
    )
}

/// Start the display solve of a footprint just opened (#2468), off the UI
/// thread. Until it lands the editor shows "Sketch not solved".
pub(crate) fn dispatch_open_solve(
    editor: &mut crate::app::FootprintDocument,
    path: &Path,
) -> Task<LibraryMessage> {
    if !editor.draft.content.sketch_solve.take_open_solve() {
        return Task::none();
    }
    let Some(request) = snapshot_display_request(editor) else {
        return Task::none();
    };
    let path = path.to_path_buf();
    Task::perform(run_solve_blocking(request), move |msg| {
        LibraryMessage::PrimitiveEditorEvent {
            path: path.clone(),
            msg: PrimitiveEdit::Footprint(msg),
        }
    })
}

/// Start the solve an edit is owed, unless one is already running: while
/// a solve is in flight further edits only record that another is owed,
/// and the next call (made when the running one lands) starts the single
/// follow-up on the newest sketch.
pub(crate) fn dispatch_pending(
    editor: &mut crate::app::FootprintDocument,
    path: &Path,
) -> Task<LibraryMessage> {
    if !editor.draft.content.sketch_solve.can_start() {
        return Task::none();
    }
    let request = snapshot_request(editor);
    editor
        .draft
        .content
        .sketch_solve
        .claim(request.as_ref().map(|r| r.generation));
    let Some(request) = request else {
        return Task::none();
    };
    let path = path.to_path_buf();
    Task::perform(run_solve_blocking(request), move |msg| {
        LibraryMessage::PrimitiveEditorEvent {
            path: path.clone(),
            msg: PrimitiveEdit::Footprint(msg),
        }
    })
}

/// Take the batch `editor` owes a solve for back to its last finished
/// state, as a rejected solve is (ADR-0003 D3), and solve the sketch it
/// restored on this thread, as an unsolved settle is (ADR-0008 D11): owed
/// work that admission denied (D9). A solve still running goes stale.
/// `false` when no batch is owed.
pub(crate) fn roll_back_owed(editor: &mut crate::app::FootprintDocument) -> bool {
    if !super::updates::take_back_owed(editor) {
        return false;
    }
    super::updates::settle_pending_inline(editor);
    true
}
