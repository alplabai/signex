//! #3314: the footprint editor's pad list and sketch solve state before they
//! move from the view into the draft. Every test drives the editor through
//! the messages the app sends; only the read helpers below name where the
//! pads and the solve live, so the move changes those helpers and no
//! assertion. The owed solve settling before a save is pinned by
//! `primitive_save_tests::a_footprint_save_settles_the_drag_solve_it_owes`;
//! a recovery copy of a pad edit by the autosave regression tests; a switch
//! forgetting the centres a Polar switch minted by
//! `sch_library::footprint::pattern_kind::tests::a_switch_forgets_which_centres_a_polar_switch_minted`.

use std::path::{Path, PathBuf};

use signex_library::FootprintFile;
use signex_library::primitive::footprint::Footprint;
use signex_sketch::SketchData;
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};

use super::FootprintDocument;
use crate::app::{Message, Signex, TabInfo, TabKind};
use crate::library::editor::footprint::apply_footprint_primitive_edit;
use crate::library::editor::footprint::sketch_solve_task::{run_solve, snapshot_display_request};
use crate::library::messages::FootprintEditorMsg;

// ─── Read helpers: the only code that names where pads and solve live ───

fn pad_count(editor: &FootprintDocument) -> usize {
    editor.gui.state.pads.len()
}

fn has_solve(editor: &FootprintDocument) -> bool {
    editor.gui.state.last_solve.is_some()
}

fn solve_owed(editor: &FootprintDocument) -> bool {
    editor.gui.state.sketch_solve.is_solve_owed()
}

/// Takes the open display solve the editor owes, as the runtime does.
fn takes_open_solve(editor: &mut FootprintDocument) -> bool {
    editor.gui.state.sketch_solve.take_open_solve()
}

fn file_pad_count(editor: &FootprintDocument) -> usize {
    editor.primitive().pads.len()
}

// ─── Setup through real messages ──────────────────────────────────

fn send(editor: &mut FootprintDocument, msg: FootprintEditorMsg) {
    apply_footprint_primitive_edit(editor, msg);
}

fn place_pad(editor: &mut FootprintDocument, x_mm: f64) {
    send(editor, FootprintEditorMsg::AddPad { x_mm, y_mm: 0.0 });
}

/// An editor on a footprint whose sketch holds one free Point.
fn sketch_editor() -> (FootprintDocument, SketchEntityId) {
    let (plane, point) = (PlaneId::new(), SketchEntityId::new());
    let mut fp = Footprint::empty("Fp");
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
    let editor = FootprintDocument::new(
        PathBuf::from("Lib.snxfpt"),
        FootprintFile::from_footprint(fp),
    );
    (editor, point)
}

/// A drag tick on `point`: the geometry moves and a solve is owed.
fn drag(editor: &mut FootprintDocument, point: SketchEntityId) {
    send(
        editor,
        FootprintEditorMsg::SketchMovePoint {
            id: point,
            dx: 1.0,
            dy: 0.0,
        },
    );
}

/// The open display solve's answer, as the task would deliver it.
fn display_answer(editor: &FootprintDocument) -> FootprintEditorMsg {
    run_solve(snapshot_display_request(editor).expect("a sketch"))
}

// ─── Tests ────────────────────────────────────────────────────────

#[test]
fn a_placed_pad_is_one_undo_step_and_settles_an_owed_solve_first() {
    let (mut editor, point) = sketch_editor();
    drag(&mut editor, point);
    assert!(solve_owed(&editor), "the drag owes a solve");

    place_pad(&mut editor, 1.0);
    assert!(!solve_owed(&editor), "the pad edit settled the solve first");
    assert!(has_solve(&editor));
    assert_eq!((pad_count(&editor), file_pad_count(&editor)), (1, 1));

    assert!(editor.undo());
    assert_eq!((pad_count(&editor), file_pad_count(&editor)), (0, 0));
    assert!(!solve_owed(&editor));
    assert!(has_solve(&editor), "a step restores no solve");
    assert!(editor.redo());
    assert_eq!((pad_count(&editor), file_pad_count(&editor)), (1, 1));
}

#[test]
fn is_unchanged_since_sees_a_placed_pad_and_its_undo() {
    let (mut editor, _) = sketch_editor();
    let snap = editor.begin_edit();
    assert!(editor.is_unchanged_since(&snap));

    place_pad(&mut editor, 1.0);
    assert!(!editor.is_unchanged_since(&snap));

    assert!(editor.undo());
    assert!(editor.is_unchanged_since(&snap), "undo gave the pads back");
}

/// A footprint switch, there and back: the view is rebuilt from the file
/// each time, the solve is dropped, and no open solve is owed again.
#[test]
fn a_footprint_switch_rebuilds_pads_from_the_file_and_drops_the_solve() {
    let (mut editor, _) = sketch_editor();
    assert!(
        takes_open_solve(&mut editor),
        "opening owes a display solve"
    );
    let answer = display_answer(&editor);
    send(&mut editor, answer);
    assert!(has_solve(&editor), "the display solve landed");
    place_pad(&mut editor, 1.0);

    send(&mut editor, FootprintEditorMsg::AddNewSibling);
    assert_eq!((pad_count(&editor), file_pad_count(&editor)), (0, 0));
    assert!(!has_solve(&editor), "the switch dropped the solve");

    send(&mut editor, FootprintEditorMsg::SelectActiveIdx(0));
    assert_eq!(
        (pad_count(&editor), file_pad_count(&editor)),
        SWITCHED_BACK,
        "the placed pad after leaving its footprint and coming back"
    );
    assert!(
        !has_solve(&editor),
        "coming back does not restore the solve"
    );
    assert!(!solve_owed(&editor));
    assert!(
        !takes_open_solve(&mut editor),
        "a switch owes no open display solve, unlike opening the file"
    );
}

/// The pad list and the file's pads after the round trip above.
const SWITCHED_BACK: (usize, usize) = (1, 1);

/// An answer computed before a switch is for the editor state the switch
/// replaced; it is dropped even when footprint and generation match.
#[test]
fn a_solve_answer_from_before_a_switch_is_not_applied() {
    let (mut control, _) = sketch_editor();
    let answer = display_answer(&control);
    send(&mut control, answer);
    assert!(
        has_solve(&control),
        "the same answer lands without a switch"
    );

    let (mut editor, _) = sketch_editor();
    let stale = display_answer(&editor);
    send(&mut editor, FootprintEditorMsg::AddNewSibling);
    send(&mut editor, FootprintEditorMsg::SelectActiveIdx(0));

    send(&mut editor, stale);
    assert!(!has_solve(&editor), "the stale answer changed nothing");
}

// ─── Save through the app ─────────────────────────────────────────

fn land(app: &mut Signex, task: iced::Task<Message>) {
    for message in crate::persist::run_task::outputs(task) {
        let _ = app.update(message);
    }
}

fn app_with_footprint(dir: &Path) -> (Signex, PathBuf) {
    let mut app =
        crate::app::handlers::menu::export::tests::app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("Lib.snxfpt");
    let file = FootprintFile::from_footprint(Footprint::empty("F"));
    std::fs::write(&path, file.to_toml_string().expect("encode")).expect("write");
    app.document_state
        .footprint_editors
        .insert(path.clone(), FootprintDocument::new(path.clone(), file));
    app.document_state.tabs.push(TabInfo {
        title: "Lib".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::FootprintEditor(path.clone()),
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    (app, path)
}

#[test]
fn a_save_writes_a_placed_pad() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_footprint(dir.path());
    let _ = app.update(Message::Library(
        crate::library::messages::LibraryMessage::PrimitiveEditorEvent {
            path: path.clone(),
            msg: crate::library::messages::PrimitiveEdit::Footprint(FootprintEditorMsg::AddPad {
                x_mm: 2.5,
                y_mm: 0.0,
            }),
        },
    ));
    assert!(app.document_state.is_document_dirty(&path));

    let task = app.save_primitive_tab_at(&path).expect("save starts");
    land(&mut app, task);

    let text = std::fs::read_to_string(&path).expect("read");
    let on_disk = FootprintFile::from_toml_str(&text).expect("parse");
    assert_eq!(on_disk.footprints[0].pads.len(), 1, "the pad was written");
    assert_eq!(on_disk.footprints[0].pads[0].position[0], 2.5);
    assert!(!app.document_state.is_document_dirty(&path));
}

/// A board sketch session drives a footprint editor: it opens solved, with
/// no pads, nothing owed and nothing to save (board_sketch.rs, `open`).
#[test]
fn a_board_sketch_session_opens_solved_with_no_pads_and_nothing_owed() {
    let board: signex_types::pcb::PcbBoard =
        serde_json::from_value(serde_json::json!({ "uuid": uuid::Uuid::nil() })).expect("a board");
    let session = crate::app::BoardSketchSession::open(Path::new("Board.snxpcb"), &board);
    let editor = &session.editor;

    assert!(has_solve(editor), "solved once so the DOF row has a state");
    assert!(!solve_owed(editor));
    assert_eq!((pad_count(editor), file_pad_count(editor)), (0, 0));
    assert!(!editor.is_dirty(), "the first solve is not an edit");
    assert!(!session.has_changes());
}
