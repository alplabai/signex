//! The footprint canvas's sketch drag as `footprint_sketch_move` (SS-0b
//! part 4, #3720; Hakan 2026-12-10): its ticks join one row whose `by` is
//! their sum, Replay refuses that row as every editor row (2026-11-22,
//! #2840), each tick meets admission, and a drag sent as the editor's own
//! message keeps its `move_selection` row.

use std::path::{Path, PathBuf};

use signex_library::FootprintFile;
use signex_sketch::id::SketchEntityId;

use super::fixtures::{assert_not_replayable, newest, replay};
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
fn a_canvas_drag_is_one_row_and_its_replay_is_refused() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, path, point) = app_with_sketch(dir.path());
    canvas_tick(&mut app, &path, point, (0.5, 0.0));
    let row = newest(&app);
    assert_eq!(row.command, "footprint_sketch_move");
    canvas_tick(&mut app, &path, point, (0.25, 0.0));
    assert_eq!(newest(&app).seq, row.seq, "one drag, one row");
    undo_the_drag(&mut app, &path, point);

    replay(&mut app, row.seq);

    assert_eq!(
        point_at(editor(&app, &path), point),
        (0.0, 0.0),
        "editor rows are off the list"
    );
    assert_not_replayable(&app);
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

/// #3076 (review of #3805): a canvas drag tick on a footprint an extension
/// holds is refused before it runs, as the pad drag is: nothing moves and
/// the Command Log gets no `footprint_sketch_move` row.
#[test]
fn a_canvas_drag_tick_on_a_held_footprint_moves_nothing_and_logs_no_row() {
    use crate::app::document_lease::tests::{hold, holder_host};
    let dir = tempfile::tempdir().expect("temp dir");
    let (app, path, point) = app_with_sketch(dir.path());
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    hold(&book, &path);

    canvas_tick(&mut app, &path, point, (0.5, 0.0));

    assert_eq!(point_at(editor(&app, &path), point), (0.0, 0.0));
    assert_eq!(rows_named(&app, "footprint_sketch_move"), 0);
}

/// A tick more than two seconds after the last one, by the app's clock,
/// starts a row of its own: it is another drag.
#[test]
fn a_canvas_tick_after_the_drag_paused_two_seconds_starts_a_new_row() {
    use crate::io_ports::Clock;
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, path, point) = app_with_sketch(dir.path());
    let start = chrono::Local::now();
    app.ui_state.io.clock = Clock::Fixed(start);
    canvas_tick(&mut app, &path, point, (0.5, 0.0));
    app.ui_state.io.clock = Clock::Fixed(start + chrono::TimeDelta::seconds(1));
    canvas_tick(&mut app, &path, point, (0.5, 0.0));
    assert_eq!(rows_named(&app, "footprint_sketch_move"), 1, "one drag");

    app.ui_state.io.clock = Clock::Fixed(start + chrono::TimeDelta::seconds(4));
    canvas_tick(&mut app, &path, point, (0.25, 0.0));

    assert_eq!(rows_named(&app, "footprint_sketch_move"), 2);
    assert_eq!(operand(&app, "by").as_deref(), Some("0.25,0"));
}
