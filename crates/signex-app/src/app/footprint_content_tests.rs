//! #3314: the footprint editor's pad list and sketch solve state before they
//! move from the view into the draft. Every test drives the app through the
//! messages the GUI sends (`footprint_fixture_tests`); only that module's read
//! helpers name where the pads and the solve live, so the move changes those
//! helpers and no assertion. The owed solve settling before a save is pinned
//! by `primitive_save_tests::a_footprint_save_settles_the_drag_solve_it_owes`;
//! a recovery copy of a placed pad by the autosave regression tests; the
//! other paths that read or rebuild the pads by `footprint_paths_tests`.

use signex_library::FootprintFile;

use super::footprint_fixture_tests::{
    drag, editor, file_pad_positions, has_solve, on_disk, one_point_footprint, open_footprint,
    pad_count, pad_position, point_at, redo, save, send, send_before_the_solve_lands,
    sketch_pad_footprint, solve_owed, takes_open_solve, undo,
};
use crate::library::editor::footprint::sketch_solve_task::{run_solve, snapshot_display_request};
use crate::library::messages::FootprintEditorMsg;

fn place_pad(x_mm: f64) -> FootprintEditorMsg {
    FootprintEditorMsg::AddPad { x_mm, y_mm: 0.0 }
}

fn undo_len(app: &crate::app::Signex, path: &std::path::Path) -> usize {
    editor(app, path).draft.history.undo_len()
}

/// Pad centres in the view and in the file.
type Pads = (Vec<(f64, f64)>, Vec<(f64, f64)>);

fn pads(app: &crate::app::Signex, path: &std::path::Path) -> Pads {
    let e = editor(app, path);
    let view = (0..pad_count(e)).map(|i| pad_position(e, i)).collect();
    (view, file_pad_positions(e))
}

/// A drag tick moves a pad's centre Point but not the pad; the pad placed
/// next settles the drag's solve first, whose bake moves pad 1, so the
/// placed pad's undo step holds the baked pad. Undo removes only the placed
/// pad; a second Undo takes the drag back.
#[test]
fn a_placed_pad_settles_the_drag_solve_before_its_undo_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (fp, centre) = sketch_pad_footprint("Fp");
    let (mut app, path) =
        open_footprint(dir.path(), "Lib.snxfpt", &FootprintFile::from_footprint(fp));
    send_before_the_solve_lands(&mut app, &path, drag(centre, 2.0));
    assert_eq!(
        point_at(editor(&app, &path), centre),
        (2.0, 0.0),
        "the tick moved the Point"
    );
    assert_eq!(pads(&app, &path), (vec![], vec![]), "but baked no pad");
    assert!(solve_owed(editor(&app, &path)), "the drag owes a solve");

    send(&mut app, &path, place_pad(10.0));
    let placed = pads(&app, &path);
    assert_eq!(placed.0, placed.1, "the view and the file agree");
    assert!(
        placed.0.contains(&(2.0, 0.0)),
        "the settled solve baked pad 1: {placed:?}"
    );
    assert_eq!(placed.0.len(), 2, "and the placed pad");
    assert!(!solve_owed(editor(&app, &path)));
    assert_eq!(undo_len(&app, &path), 2, "the drag and the pad");

    undo(&mut app);
    assert_eq!(
        pads(&app, &path),
        (vec![(2.0, 0.0)], vec![(2.0, 0.0)]),
        "the placed pad's step holds the baked pad"
    );
    assert_eq!(undo_len(&app, &path), 1);
    assert!(!solve_owed(editor(&app, &path)));
    assert!(has_solve(editor(&app, &path)), "a step restores no solve");

    undo(&mut app);
    assert_eq!(
        point_at(editor(&app, &path), centre),
        (0.0, 0.0),
        "the drag is undone"
    );
    assert_eq!(pads(&app, &path), (vec![], vec![]));
    assert_eq!(undo_len(&app, &path), 0);

    redo(&mut app);
    redo(&mut app);
    assert_eq!(pads(&app, &path), placed);
    let after = editor(&app, &path);
    assert!(!solve_owed(after), "a redo owes no solve");
    assert!(has_solve(after));
}

#[test]
fn is_unchanged_since_sees_a_placed_pad_and_its_undo() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (fp, _) = one_point_footprint("Fp");
    let (mut app, path) =
        open_footprint(dir.path(), "Lib.snxfpt", &FootprintFile::from_footprint(fp));
    let snap = app
        .document_state
        .footprint_editors
        .get_mut(&path)
        .expect("open")
        .begin_edit();
    assert!(editor(&app, &path).is_unchanged_since(&snap));

    send(&mut app, &path, place_pad(1.0));
    assert!(!editor(&app, &path).is_unchanged_since(&snap));

    undo(&mut app);
    assert!(
        editor(&app, &path).is_unchanged_since(&snap),
        "undo gave the pads back"
    );
}

/// A footprint switch, there and back: the view is rebuilt from the file
/// each time, the solve is dropped, and a sketched footprint owes its
/// display solve again, so the readout comes back. The old pin (no open
/// solve owed after a switch) was the issue's "may be wrong" behaviour;
/// fixed in #3343.
#[test]
fn a_footprint_switch_rebuilds_pads_from_the_file_and_re_solves_a_sketch() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (fp, _) = one_point_footprint("Fp");
    let (mut app, path) =
        open_footprint(dir.path(), "Lib.snxfpt", &FootprintFile::from_footprint(fp));
    assert!(
        has_solve(editor(&app, &path)),
        "the open display solve landed"
    );
    send(&mut app, &path, place_pad(1.0));

    send(&mut app, &path, FootprintEditorMsg::AddNewSibling);
    let on_sibling = editor(&app, &path);
    assert_eq!(
        (pad_count(on_sibling), file_pad_positions(on_sibling).len()),
        (0, 0)
    );
    assert!(!has_solve(on_sibling), "the switch dropped the solve");

    send(&mut app, &path, FootprintEditorMsg::SelectActiveIdx(0));
    let back = editor(&app, &path);
    assert_eq!(
        (pad_count(back), file_pad_positions(back).len()),
        SWITCHED_BACK,
        "the placed pad after leaving its footprint and coming back"
    );
    assert!(
        has_solve(back),
        "coming back owes the open display solve, which landed"
    );
    assert!(!solve_owed(back));
    let editor_mut = app
        .document_state
        .footprint_editors
        .get_mut(&path)
        .expect("open");
    assert!(
        !takes_open_solve(editor_mut),
        "the switch's open solve was taken when it was started"
    );
}

/// The pad list and the file's pads after the round trip above.
const SWITCHED_BACK: (usize, usize) = (1, 1);

/// An answer computed before a switch is for the editor state the switch
/// replaced; it is dropped even when footprint and generation match.
#[test]
fn a_solve_answer_from_before_a_switch_is_not_applied() {
    let dir = tempfile::tempdir().expect("tempdir");
    let file = FootprintFile::from_footprint(one_point_footprint("Fp").0);
    let display_answer = |app: &crate::app::Signex, path: &std::path::Path| {
        run_solve(snapshot_display_request(editor(app, path)).expect("a sketch"))
    };
    // The switch back owes a display solve (#3343); its task is not run
    // here, so no solve has landed but the answer under test.
    let away_and_back = |app: &mut crate::app::Signex, path: &std::path::Path| {
        send_before_the_solve_lands(app, path, FootprintEditorMsg::AddNewSibling);
        send_before_the_solve_lands(app, path, FootprintEditorMsg::SelectActiveIdx(0));
    };
    let (mut control, control_path) = open_footprint(dir.path(), "Control.snxfpt", &file);
    away_and_back(&mut control, &control_path);
    let answer = display_answer(&control, &control_path);
    send(&mut control, &control_path, answer);
    assert!(
        has_solve(editor(&control, &control_path)),
        "an answer for the current state lands"
    );

    let (mut app, path) = open_footprint(dir.path(), "Lib.snxfpt", &file);
    away_and_back(&mut app, &path);
    let stale = display_answer(&app, &path);
    away_and_back(&mut app, &path);
    assert!(!has_solve(editor(&app, &path)));

    send(&mut app, &path, stale);
    assert!(
        !has_solve(editor(&app, &path)),
        "the stale answer changed nothing"
    );
}

#[test]
fn a_save_writes_a_placed_pad() {
    let dir = tempfile::tempdir().expect("tempdir");
    let file = FootprintFile::from_footprint(signex_library::Footprint::empty("F"));
    let (mut app, path) = open_footprint(dir.path(), "Lib.snxfpt", &file);
    send(&mut app, &path, place_pad(2.5));
    assert!(app.document_state.is_document_dirty(&path));

    save(&mut app);

    let written = on_disk(&path);
    assert_eq!(written.footprints[0].pads.len(), 1, "the pad was written");
    assert_eq!(written.footprints[0].pads[0].position[0], 2.5);
    assert!(!app.document_state.is_document_dirty(&path));
}

/// A board sketch session drives a footprint editor: it opens solved, with
/// no pads, nothing owed and nothing to save (board_sketch.rs, `open`).
#[test]
fn a_board_sketch_session_opens_solved_with_no_pads_and_nothing_owed() {
    let board: signex_types::pcb::PcbBoard =
        serde_json::from_value(serde_json::json!({ "uuid": uuid::Uuid::nil() })).expect("a board");
    let session =
        crate::app::BoardSketchSession::open(std::path::Path::new("Board.snxpcb"), &board);
    let editor = &session.editor;

    assert!(has_solve(editor), "solved once so the DOF row has a state");
    assert!(!solve_owed(editor));
    assert_eq!(
        (pad_count(editor), file_pad_positions(editor).len()),
        (0, 0)
    );
    assert!(!editor.is_dirty(), "the first solve is not an edit");
    assert!(!session.has_changes());
}
