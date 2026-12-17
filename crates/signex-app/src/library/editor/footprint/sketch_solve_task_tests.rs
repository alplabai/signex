//! Solver faults and in-flight bookkeeping of the off-thread solve (#1047).

use signex_library::{Footprint, FootprintFile};
use signex_sketch::SketchData;
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};

use super::sketch_solve_task::{SolveOutcome, dispatch_pending, run_solve_with, snapshot_request};
use super::sketch_warning::SketchWarning;
use super::updates::apply_footprint_primitive_edit;
use crate::library::messages::FootprintEditorMsg;
use signex_sketch::SolveError;

/// An editor with one free point, and a tick that moves it.
fn point_editor(
    stem: &str,
) -> (
    crate::app::FootprintDocument,
    std::path::PathBuf,
    FootprintEditorMsg,
) {
    let path = std::path::PathBuf::from(format!("{stem}.snxfpt"));
    let plane = PlaneId::new();
    let point = SketchEntityId::new();
    let mut fp = Footprint::empty(stem);
    fp.sketch = Some(SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        entities: vec![Entity::new(
            point,
            plane,
            EntityKind::Point { x: 0.0, y: 0.0 },
        )],
        ..SketchData::default()
    });
    let editor =
        crate::app::FootprintDocument::new(path.clone(), FootprintFile::from_footprint(fp));
    let tick = FootprintEditorMsg::SketchMovePoint {
        id: point,
        dx: 1.0,
        dy: 0.0,
    };
    (editor, path, tick)
}

#[test]
fn a_superseded_solve_keeps_the_slot_until_its_stale_answer_lands() {
    let (mut editor, path, tick) = point_editor("keep-slot");
    apply_footprint_primitive_edit(&mut editor, tick.clone());
    let _task = dispatch_pending(&mut editor, &path);
    let running = run_solve_with(snapshot_request(&editor).expect("a sketch"), |_, _| {
        SolveOutcome::SolveFailed(SolveError::Internal("stale".into()))
    });

    // An undo (or any inline solve) makes the running solve stale, but the
    // task still occupies the blocking pool.
    editor.draft.content.sketch_solve.supersede();
    assert!(
        editor.draft.content.sketch_solve.is_in_flight(),
        "the slot is held until the stale answer arrives"
    );
    apply_footprint_primitive_edit(&mut editor, tick);
    let _none = dispatch_pending(&mut editor, &path);
    assert!(
        editor.draft.content.sketch_solve.is_solve_owed(),
        "the new tick waits for the slot instead of starting a second solve"
    );

    apply_footprint_primitive_edit(&mut editor, running);
    assert!(
        !editor.draft.content.sketch_solve.is_in_flight(),
        "the stale answer frees the slot"
    );
    let _follow_up = dispatch_pending(&mut editor, &path);
    assert!(
        editor.draft.content.sketch_solve.is_in_flight(),
        "the wanted follow-up starts on the newest sketch"
    );
}

#[test]
fn a_panicking_solve_becomes_a_reported_failure_and_frees_the_slot() {
    let path = std::path::PathBuf::from("panic.snxfpt");
    let plane = PlaneId::new();
    let point = SketchEntityId::new();
    let mut fp = Footprint::empty("panic");
    fp.sketch = Some(SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        entities: vec![Entity::new(
            point,
            plane,
            EntityKind::Point { x: 0.0, y: 0.0 },
        )],
        ..SketchData::default()
    });
    let mut editor =
        crate::app::FootprintDocument::new(path.clone(), FootprintFile::from_footprint(fp));
    let tick = || FootprintEditorMsg::SketchMovePoint {
        id: point,
        dx: 1.0,
        dy: 0.0,
    };

    apply_footprint_primitive_edit(&mut editor, tick());
    let _task = dispatch_pending(&mut editor, &path);
    assert!(editor.draft.content.sketch_solve.is_in_flight());

    let request = snapshot_request(&editor).expect("a sketch");
    let message = run_solve_with(request, |_, _| panic!("injected solver fault"));
    apply_footprint_primitive_edit(&mut editor, message);

    assert!(
        !editor.draft.content.sketch_solve.is_in_flight(),
        "the slot must be free for the next solve"
    );
    assert!(
        editor.gui.state.solve_warnings.iter().any(|w| matches!(
            w,
            SketchWarning::EditFailed(e)
                if e.contains("solver panicked") && e.contains("injected solver fault")
        )),
        "the failure reaches the Properties strip: {:?}",
        editor.gui.state.solve_warnings
    );

    apply_footprint_primitive_edit(&mut editor, tick());
    let _again = dispatch_pending(&mut editor, &path);
    assert!(
        editor.draft.content.sketch_solve.is_in_flight(),
        "a later drag tick starts a new solve"
    );
}

/// #2468 — a footprint opens unsolved and owes one display solve, run off
/// the update thread; its answer is shown without baking or dirtying.
#[test]
fn the_open_solve_is_shown_without_baking_or_dirtying() {
    use super::sketch_solve_task::{run_solve_inline, snapshot_display_request};
    let (mut editor, path, _) = point_editor("open-solve");
    assert!(
        editor.draft.content.last_solve.is_none(),
        "nothing solves in update"
    );
    let file_before = editor.draft.file.clone();
    let _task = super::sketch_solve_task::dispatch_open_solve(&mut editor, &path);
    assert!(
        !editor.draft.content.sketch_solve.take_open_solve(),
        "the open solve is started once"
    );
    let answer = run_solve_inline(snapshot_display_request(&editor).expect("a sketch"));
    apply_footprint_primitive_edit(&mut editor, answer);
    assert!(
        editor.draft.content.last_solve.is_some(),
        "the solve is shown"
    );
    assert!(
        !editor.is_dirty(),
        "showing a solve leaves the document clean"
    );
    assert_eq!(editor.draft.file, file_before, "nothing is baked");
}

/// #2468 — an open solve that lands after an edit moved the sketch is stale
/// and changes nothing.
#[test]
fn a_stale_open_solve_is_ignored() {
    use super::sketch_solve_task::{run_solve_inline, snapshot_display_request};
    let (mut editor, _path, tick) = point_editor("stale-open-solve");
    let answer = run_solve_inline(snapshot_display_request(&editor).expect("a sketch"));
    // The user drags before the open solve lands: the generation moves.
    apply_footprint_primitive_edit(&mut editor, tick);
    let after_edit = editor.draft.file.clone();
    let dirty = editor.is_dirty();
    apply_footprint_primitive_edit(&mut editor, answer);
    assert!(
        editor.draft.content.last_solve.is_none(),
        "a stale answer is not shown"
    );
    assert_eq!(editor.draft.file, after_edit, "nor baked");
    assert_eq!(editor.is_dirty(), dirty, "nor does it touch the dirty flag");
}

/// Two reads of a solver's clock a few ms apart, in ms.
fn clock_span_ms(solver: &signex_sketch::solver::Solver) -> u128 {
    let before = (solver.clock)();
    std::thread::sleep(std::time::Duration::from_millis(5));
    let after = (solver.clock)();
    (after - before).as_millis()
}

#[test]
fn the_editors_solver_reads_the_host_clock() {
    // #3223: a solver left at `Solver::default()` carries the standing
    // `NO_CLOCK`, and the Elapsed row and the DOF card show 0 ms.
    let (editor, _path, _tick) = point_editor("host-clock");
    assert!(
        clock_span_ms(&editor.draft.content.sketch_solver) >= 5,
        "the editor's solver clock advances with real time"
    );
}

#[test]
fn an_empty_editors_solver_reads_the_host_clock() {
    let content = crate::library::editor::footprint::state::FootprintContent::empty();
    assert!(
        clock_span_ms(&content.sketch_solver) >= 5,
        "the empty editor's solver clock advances with real time"
    );
}

/// #3687: what the solver logs on its worker comes back in its answer, so
/// the agent moves that owed the solve report it; another thread's line
/// does not.
#[test]
fn a_solve_answer_keeps_the_lines_its_worker_logged() {
    let _ = crate::diagnostics::init_logging();
    let (mut editor, path, tick) = point_editor("worker-lines");
    apply_footprint_primitive_edit(&mut editor, tick);
    let _task = dispatch_pending(&mut editor, &path);
    let request = snapshot_request(&editor).expect("a sketch");

    let answer = std::thread::spawn(move || {
        super::sketch_solve_task::with_logged_lines(|| {
            run_solve_with(request, |_, _| {
                crate::diagnostics::log_warning("solve-3687 the solver's warning");
                SolveOutcome::SolveFailed(SolveError::Internal("warned".into()))
            })
        })
    })
    .join()
    .expect("the worker answered");
    crate::diagnostics::log_warning("solve-3687 the UI thread meanwhile");

    let FootprintEditorMsg::SketchSolved { logged, .. } = answer else {
        panic!("the worker answered with a solve");
    };
    let said: Vec<&str> = logged.iter().map(|line| line.message.as_str()).collect();
    assert_eq!(said, ["solve-3687 the solver's warning"]);
}

/// A Personal-mode save lands while a drag's solve is pending: the version
/// it bumped and the model it embedded, as `settle_saved_editor` hands them
/// to the draft (#3935).
fn land_a_save(editor: &mut crate::app::FootprintDocument) -> signex_library::EmbeddedModels {
    let uuid = editor.draft.file.footprints[0].uuid;
    let versions = std::collections::HashMap::from([(uuid, "0.0.2".to_string())]);
    let mut models = signex_library::EmbeddedModels::default();
    models.insert_step("m.step", b"ISO-10303-21;\nEND-ISO-10303-21;\n");
    editor.draft.take_saved_versions(&versions);
    editor.draft.take_saved_models(&models);
    models
}

/// (version, models) of the live file and of every undo and redo step.
fn every_state(
    editor: &crate::app::FootprintDocument,
) -> Vec<(String, signex_library::EmbeddedModels)> {
    let history = &editor.draft.history;
    let steps = history.undo_steps().iter().chain(history.redo_steps());
    std::iter::once(&editor.draft.file)
        .chain(steps.map(|step| &step.file))
        .map(|file| (file.footprints[0].version.clone(), file.models.clone()))
        .collect()
}

/// #3935: the batch's first step, held aside while the solve runs, is what
/// an accepted solve keeps in the history; a save landing meanwhile reaches
/// it, so Undo to it gives the saved version and models, not older ones.
#[test]
fn a_save_landing_mid_drag_reaches_the_step_an_accepted_solve_keeps() {
    let (mut editor, path, tick) = point_editor("accept-mid-save");
    apply_footprint_primitive_edit(&mut editor, FootprintEditorMsg::SetName("Saved".into()));
    apply_footprint_primitive_edit(&mut editor, tick);
    let _task = dispatch_pending(&mut editor, &path);
    let models = land_a_save(&mut editor);

    let answer =
        super::sketch_solve_task::run_solve_inline(snapshot_request(&editor).expect("a sketch"));
    apply_footprint_primitive_edit(&mut editor, answer);
    assert!(
        !editor.draft.content.sketch_solve.has_unsolved(),
        "the solve settled the batch"
    );
    assert!(editor.undo(), "the drag is one undo step");
    assert_eq!(editor.draft.file.footprints[0].name, "Saved");
    for state in every_state(&editor) {
        assert_eq!(state, ("0.0.2".to_string(), models.clone()));
    }
}

/// #3935: a rejected batch gives back the redo stack its first tick
/// parked; a save landing meanwhile reaches it, so Redo never brings back
/// the version the library moved past.
#[test]
fn a_save_landing_mid_drag_reaches_the_redo_steps_a_rejection_gives_back() {
    let (mut editor, path, tick) = point_editor("reject-mid-save");
    apply_footprint_primitive_edit(&mut editor, FootprintEditorMsg::SetName("Undone".into()));
    assert!(editor.undo());
    apply_footprint_primitive_edit(&mut editor, tick);
    assert!(
        !editor.draft.history.can_redo(),
        "the tick parked the redo stack"
    );
    let _task = dispatch_pending(&mut editor, &path);
    let models = land_a_save(&mut editor);

    let rejected = run_solve_with(snapshot_request(&editor).expect("a sketch"), |_, _| {
        SolveOutcome::SolveFailed(SolveError::OverConstrained(vec![
            signex_sketch::id::ConstraintId::new(),
        ]))
    });
    apply_footprint_primitive_edit(&mut editor, rejected);
    assert_eq!(
        editor.draft.history.redo_len(),
        1,
        "the rejection gave the redo stack back"
    );
    for state in every_state(&editor) {
        assert_eq!(state, ("0.0.2".to_string(), models.clone()));
    }
    assert!(editor.redo());
    assert_eq!(editor.draft.file.footprints[0].name, "Undone");
    assert_eq!(editor.draft.file.footprints[0].version, "0.0.2");
}

/// A two-step undo history, full, then a two-tick drag: each tick pushes a
/// pre-drag step off the bottom, so the batch holds both as evicted. Its
/// solve is started, then a save lands. Returns the save's models.
fn overflowing_drag_then_a_save(
    stem: &str,
) -> (
    crate::app::FootprintDocument,
    signex_library::EmbeddedModels,
) {
    let (mut editor, path, tick) = point_editor(stem);
    editor.draft.history.set_cap(2);
    editor.push_history();
    editor.push_history();
    apply_footprint_primitive_edit(&mut editor, tick.clone());
    apply_footprint_primitive_edit(&mut editor, tick);
    assert_eq!(editor.draft.history.undo_len(), 2, "the drag overflowed");
    let _task = dispatch_pending(&mut editor, &path);
    let models = land_a_save(&mut editor);
    (editor, models)
}

/// #3935: a rejection puts the pre-drag steps the drag evicted back in the
/// history; a save landing meanwhile reaches them.
#[test]
fn a_save_landing_mid_drag_reaches_the_evicted_steps_a_rejection_gives_back() {
    let (mut editor, models) = overflowing_drag_then_a_save("reject-evicted");
    let rejected = run_solve_with(snapshot_request(&editor).expect("a sketch"), |_, _| {
        SolveOutcome::SolveFailed(SolveError::OverConstrained(vec![
            signex_sketch::id::ConstraintId::new(),
        ]))
    });
    apply_footprint_primitive_edit(&mut editor, rejected);
    assert_eq!(
        editor.draft.history.undo_len(),
        2,
        "both evicted pre-drag steps are back"
    );
    for state in every_state(&editor) {
        assert_eq!(state, ("0.0.2".to_string(), models.clone()));
    }
}

/// #3935: an accepted solve rebuilds the history from the evicted pre-drag
/// steps and the batch's first step; a save landing meanwhile reaches the
/// evicted step it keeps.
#[test]
fn a_save_landing_mid_drag_reaches_the_evicted_step_an_accepted_solve_keeps() {
    let (mut editor, models) = overflowing_drag_then_a_save("accept-evicted");
    let answer =
        super::sketch_solve_task::run_solve_inline(snapshot_request(&editor).expect("a sketch"));
    apply_footprint_primitive_edit(&mut editor, answer);
    assert!(
        !editor.draft.content.sketch_solve.has_unsolved(),
        "the solve settled the batch"
    );
    assert_eq!(
        editor.draft.history.undo_len(),
        2,
        "the newer evicted step, then the drag's one step"
    );
    for state in every_state(&editor) {
        assert_eq!(state, ("0.0.2".to_string(), models.clone()));
    }
}
