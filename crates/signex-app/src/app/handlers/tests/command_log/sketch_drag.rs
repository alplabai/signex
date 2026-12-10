//! The footprint canvas's sketch drag as `footprint_sketch_move` (SS-0b
//! part 4, #3720; Hakan 2026-12-10): its ticks join one row whose `by` is
//! their sum, the row replays on the sketch as it found it, each tick meets
//! admission, and a drag sent as the editor's own message keeps its
//! `move_selection` row.

use std::path::{Path, PathBuf};

use signex_library::FootprintFile;
use signex_sketch::id::SketchEntityId;

use super::fixtures::{assert_not_replayable, failure, newest, replay};
use crate::app::footprint_fixture_tests::{editor, one_point_footprint, open_footprint, point_at};
use crate::app::path_ops::settle;
use crate::app::{EditMsg, Message, Signex};
use crate::library::messages::{FootprintEditorMsg, LibraryMessage};

/// An app with a footprint open whose sketch holds one free Point at the
/// origin.
fn app_with_sketch(dir: &Path) -> (Signex, PathBuf, SketchEntityId) {
    let _ = crate::diagnostics::init_logging();
    let (footprint, point) = one_point_footprint("F");
    let file = FootprintFile::from_footprint(footprint);
    let (app, path) = open_footprint(dir, "f.snxfpt", &file);
    (app, path, point)
}

fn tick(point: SketchEntityId, (dx, dy): (f64, f64)) -> FootprintEditorMsg {
    FootprintEditorMsg::SketchMovePoint { id: point, dx, dy }
}

/// One canvas drag tick on the footprint at `path`, settled.
fn canvas_tick(app: &mut Signex, path: &Path, point: SketchEntityId, by: (f64, f64)) {
    let tick = tick(point, by);
    let path = path.to_path_buf();
    settle(
        app,
        Message::Library(LibraryMessage::SketchDragTicked { path, tick }),
    );
}

/// The drag sent as the editor's own message, as a board sketch sends it.
fn editor_tick(app: &mut Signex, path: &Path, point: SketchEntityId, by: (f64, f64)) {
    crate::app::footprint_fixture_tests::send(app, path, tick(point, by));
}

fn rows_named(app: &Signex, command: &str) -> usize {
    let log = &app.ui_state.command_log.log;
    log.rows().filter(|row| row.command == command).count()
}

fn operand(app: &Signex, name: &str) -> Option<String> {
    let row = newest(app);
    row.operands
        .get(name)
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

/// Undo until the point is back at the origin (a drag may be several steps).
fn undo_the_drag(app: &mut Signex, path: &Path, point: SketchEntityId) {
    for _ in 0..8 {
        if point_at(editor(app, path), point) == (0.0, 0.0) {
            return;
        }
        settle(app, Message::Edit(EditMsg::Undo));
    }
    assert_eq!(point_at(editor(app, path), point), (0.0, 0.0), "undone");
}

#[test]
fn a_canvas_drag_of_three_ticks_is_one_footprint_sketch_move_row_with_their_summed_offset() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, path, point) = app_with_sketch(dir.path());

    canvas_tick(&mut app, &path, point, (0.5, 0.0));
    canvas_tick(&mut app, &path, point, (0.25, 0.5));
    canvas_tick(&mut app, &path, point, (0.25, 0.25));

    assert_eq!(point_at(editor(&app, &path), point), (1.0, 0.75));
    assert_eq!(
        rows_named(&app, "footprint_sketch_move"),
        1,
        "one drag, one row"
    );
    assert_eq!(rows_named(&app, "move_selection"), 0);
    assert_eq!(operand(&app, "by").as_deref(), Some("1,0.75"));
    assert_eq!(operand(&app, "entity"), Some(point.0.to_string()));
}

#[test]
fn a_replayed_canvas_drag_row_puts_the_point_where_the_drag_left_it() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, path, point) = app_with_sketch(dir.path());
    canvas_tick(&mut app, &path, point, (0.5, 0.0));
    canvas_tick(&mut app, &path, point, (0.25, 0.5));
    let seq = newest(&app).seq;
    undo_the_drag(&mut app, &path, point);

    replay(&mut app, seq);

    assert_eq!(point_at(editor(&app, &path), point), (0.75, 0.5));
    let row = newest(&app);
    assert_eq!(row.command, "footprint_sketch_move");
    assert!(!row.outcome.is_failed(), "{:?}", row.outcome);
}

/// For `every_listed_command_is_refused_once_its_target_changed`: a drag
/// replayed on its own result would move the point on, so it is refused.
pub(super) fn refused_once_its_sketch_changed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, path, point) = app_with_sketch(dir.path());
    canvas_tick(&mut app, &path, point, (0.5, 0.0));
    let seq = newest(&app).seq;

    replay(&mut app, seq);

    assert_eq!(
        point_at(editor(&app, &path), point),
        (0.5, 0.0),
        "not moved on"
    );
    assert!(failure(&newest(&app)).contains("changed after"));
}

#[test]
fn a_drag_sent_as_the_editor_message_keeps_its_one_move_selection_row_refused_as_before() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, path, point) = app_with_sketch(dir.path());
    editor_tick(&mut app, &path, point, (0.5, 0.0));
    editor_tick(&mut app, &path, point, (0.25, 0.0));
    assert_eq!(rows_named(&app, "move_selection"), 1, "one drag, one row");
    assert_eq!(rows_named(&app, "footprint_sketch_move"), 0);
    let seq = newest(&app).seq;
    undo_the_drag(&mut app, &path, point);

    replay(&mut app, seq);

    assert_eq!(point_at(editor(&app, &path), point), (0.0, 0.0));
    assert_not_replayable(&app);
}

#[test]
fn a_canvas_drag_tick_admission_denies_changes_nothing_and_logs_no_row() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, path, point) = app_with_sketch(dir.path());
    app.document_state.admission.forget_membership();
    let rows = app.ui_state.command_log.log.rows().len();
    let mark = crate::diagnostics::newest_entry_id();

    canvas_tick(&mut app, &path, point, (0.5, 0.0));

    assert_eq!(point_at(editor(&app, &path), point), (0.0, 0.0));
    assert_eq!(app.ui_state.command_log.log.rows().len(), rows);
    let said = crate::diagnostics::entries_since(mark).entries;
    assert!(
        said.iter()
            .any(|entry| entry.message.contains("footprint_sketch_move")),
        "{said:?}"
    );
}
