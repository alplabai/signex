//! #4170: a board edit, Undo, Redo or group take-back whose rollback fails
//! leaves the board part-edited. The board engine moves its revision and
//! forgets its save point; the app's unsaved mark, its revision and the
//! canvas follow, so the tab, Save, autosave, close and quit all treat the
//! board as unsaved. The failure is planted with the engine's test seam
//! (`BoardEngine::fail_next_rollback`, the `test-support` feature).

use std::path::{Path, PathBuf};

use signex_engine::pcb::{BoardCommand, BoardCommandError};
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::document_files::save_async_tests::press_save;
use crate::app::document::{Document as _, DocumentKey};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::pcb_edit::{BoardEditError, CheckedStep};
use crate::app::{EditMsg, Message, Signex};

const FP: u128 = 0xa;

/// One footprint with one pad, so the canvas draws where it sits.
fn board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "outline": [{"x": 0.0, "y": 0.0}, {"x": 40.0, "y": 0.0}, {"x": 40.0, "y": 20.0}],
        "footprints": [{
            "uuid": Uuid::from_u128(FP), "reference": "U", "position": {"x": 5.0, "y": 1.0},
            "rotation": 0.0, "layer": "TopCopper",
            "pads": [{
                "uuid": Uuid::from_u128(0xa1), "number": "1", "pad_type": "smd",
                "shape": "rect", "position": {"x": 0.1, "y": 0.0},
                "size": {"x": 1.0, "y": 1.0}, "drill": null, "layers": ["TopCopper"],
                "net": {"number": 1, "name": "N1"}
            }]
        }]
    }))
    .unwrap()
}

fn app_with_board(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board());
    assert_eq!(app.active_tab_path().as_deref(), Some(path.as_path()));
    (app, path)
}

fn move_to(x: f64) -> Vec<BoardCommand> {
    vec![BoardCommand::MoveFootprint {
        footprint: Uuid::from_u128(FP),
        to: Point { x, y: 1.0 },
    }]
}

fn dirty(app: &Signex, path: &Path) -> bool {
    let key = DocumentKey::Pcb(path.to_path_buf());
    let by_document = app.document(&key).expect("document").is_dirty();
    let by_set = app.document_state.is_document_dirty(path);
    assert_eq!(by_document, by_set, "the Document query and the set agree");
    by_set
}

/// The pads the main canvas draws.
fn drawn_pads(app: &Signex) -> String {
    let canvas = &app.interaction_state.pcb_canvas;
    format!("{:?}", canvas.active_renderer_snapshot().map(|s| &s.pads))
}

fn engine_revision(app: &Signex, path: &Path) -> u64 {
    app.document_state.board_engine(path).unwrap().revision()
}

fn refused_as_rollback(result: Result<impl std::fmt::Debug, BoardEditError>) {
    assert!(
        matches!(
            result,
            Err(BoardEditError::Refused(BoardCommandError::RollbackFailed(
                _
            )))
        ),
        "{result:?}"
    );
}

fn grouped_step(app: &mut Signex, path: &Path, x: f64) -> signex_engine::UndoGroupId {
    let group = app.mint_undo_group();
    let step = CheckedStep {
        label: "Command client: move",
        expected_revision: engine_revision(app, path),
    };
    app.execute_board_commands_grouped(path, move_to(x), step, group)
        .expect("the grouped step");
    group
}

/// A path to a failed rollback: `setup` leaves the board saved, `fail`
/// runs the step whose rollback the engine cannot finish.
struct Case {
    name: &'static str,
    setup: fn(&mut Signex, &Path) -> Option<signex_engine::UndoGroupId>,
    fail: fn(&mut Signex, &Path, Option<signex_engine::UndoGroupId>),
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            name: "edit",
            setup: |_, _| None,
            fail: |app, path, _| {
                refused_as_rollback(app.execute_board_commands(path, move_to(7.0), None))
            },
        },
        Case {
            name: "grouped edit",
            setup: |_, _| None,
            fail: |app, path, _| {
                let step = CheckedStep {
                    label: "Command client: move",
                    expected_revision: engine_revision(app, path),
                };
                let group = app.mint_undo_group();
                refused_as_rollback(app.execute_board_commands_grouped(
                    path,
                    move_to(7.0),
                    step,
                    group,
                ));
            },
        },
        Case {
            name: "undo",
            setup: |app, path| {
                app.execute_board_commands(path, move_to(7.0), None)
                    .unwrap();
                press_save(app);
                None
            },
            fail: |app, _, _| {
                let _ = app.update(Message::Edit(EditMsg::Undo));
            },
        },
        Case {
            name: "redo",
            setup: |app, path| {
                app.execute_board_commands(path, move_to(7.0), None)
                    .unwrap();
                let _ = app.update(Message::Edit(EditMsg::Undo));
                None
            },
            fail: |app, _, _| {
                let _ = app.update(Message::Edit(EditMsg::Redo));
            },
        },
        Case {
            name: "group take-back",
            setup: |app, path| {
                let group = grouped_step(app, path, 7.0);
                press_save(app);
                Some(group)
            },
            fail: |app, path, group| {
                refused_as_rollback(app.discard_board_group(path, group.unwrap()));
            },
        },
    ]
}

/// Each path starts from a saved board and ends in a failed rollback: the
/// board reads unsaved, the app holds the engine's revision, the canvas
/// shows the part-edited board, closing the tab keeps it and quitting asks
/// to save. Fails on the base code, where every one of these returned on the
/// error before the app followed the engine: the board read saved over
/// changed content, and closing the tab dropped it without asking.
#[test]
fn a_failed_rollback_leaves_the_board_unsaved_shown_and_asked_about() {
    for case in cases() {
        let name = case.name;
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = app_with_board(dir.path());
        let group = (case.setup)(&mut app, &path);
        assert!(!dirty(&app, &path), "{name}: the board starts saved");
        app.sync_pcb_canvas_from_visible_board();
        let (pads, revision) = (drawn_pads(&app), engine_revision(&app, &path));

        (app.document_state.board_engine_mut(&path).unwrap()).fail_next_rollback();
        (case.fail)(&mut app, &path, group);

        assert!(engine_revision(&app, &path) > revision, "{name}: it failed");
        assert!(dirty(&app, &path), "{name}: the board reads unsaved");
        let held = app.document_state.pcb_revisions[&path];
        assert_eq!(held, engine_revision(&app, &path), "{name}: revision");
        assert_ne!(drawn_pads(&app), pads, "{name}: the canvas shows it");

        let _ = app.close_tab_parking_dirty(0);
        assert!(app.document_state.holds_pcb(&path), "{name}: kept on close");
        assert!(dirty(&app, &path), "{name}: still unsaved once closed");
        let _ = app.handle_app_quit_requested();
        assert!(app.ui_state.app_quit_confirm.is_some(), "{name}: quit asks");
    }
}
