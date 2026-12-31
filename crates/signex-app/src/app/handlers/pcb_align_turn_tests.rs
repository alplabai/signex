//! What a person's align, rotate and flip do on a board that refuses them,
//! with a pad selected and with snapping off (#2326): pinned before the
//! commands take their targets by id, and the same after.

use std::path::{Path, PathBuf};

use pcb_geom::ItemRef;
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use crate::active_bar::ActiveBarAction;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, Signex};
use crate::test_scope::OwnLines;

const A: Uuid = Uuid::from_u128(0x10);
const B: Uuid = Uuid::from_u128(0x20);
const LOCKED: Uuid = Uuid::from_u128(0x30);
const LOCKED_REF: &str = "U2326AT";

/// A at (2, 3), B at (8, 9), a locked one at (20, 9), one pad each.
fn board(newer: bool) -> PcbBoard {
    let footprint = |id: Uuid, reference: &str, x: f64, y: f64| {
        serde_json::json!({
            "uuid": id, "reference": reference, "position": {"x": x, "y": y},
            "layer": "TopCopper", "locked": id == LOCKED,
            "pads": [{"uuid": pad_of(id), "number": "1", "pad_type": "smd", "shape": "rect",
                      "position": {"x": 0.0, "y": 0.0}, "size": {"x": 1.0, "y": 1.0},
                      "drill": null, "layers": ["TopCopper"]}]
        })
    };
    let mut board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "footprints": [
            footprint(A, "U1", 2.0, 3.0),
            footprint(B, "U2", 8.0, 9.0),
            footprint(LOCKED, LOCKED_REF, 20.0, 9.0),
        ]
    }))
    .expect("a board");
    if newer {
        board.unknown.newer_minor_source = Some("snxpcb/9.9".into());
    }
    board
}

fn pad_of(footprint: Uuid) -> Uuid {
    Uuid::from_u128(footprint.as_u128() + 0x100)
}

fn app_with(dir: &Path, newer: bool) -> (Signex, PathBuf) {
    // Messages takes a line only once the logger runs.
    let _ = crate::diagnostics::init_logging();
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board(newer));
    (app, path)
}

fn live(app: &Signex, path: &Path) -> String {
    serde_json::to_string(app.document_state.pcb_board(path).expect("board")).unwrap()
}

fn position(app: &Signex, path: &Path, id: Uuid) -> Point {
    let board = app.document_state.pcb_board(path).expect("board");
    let found = board.footprints.iter().find(|f| f.uuid == id);
    found.expect("the footprint").position
}

fn steps(app: &Signex, path: &Path) -> usize {
    let engine = app.document_state.board_engine(path).expect("engine");
    engine.undo_len()
}

/// The word a refusal starts with, and the gesture.
type Gesture = (&'static str, fn(&mut Signex));

const GESTURES: [Gesture; 5] = [
    ("Align", |app| {
        let _ = app.handle_active_bar_action(ActiveBarAction::AlignLeft);
    }),
    ("Rotate", |app| edit(app, EditMsg::RotateSelectedClockwise)),
    ("Flip", |app| edit(app, EditMsg::MirrorSelectedX)),
    ("Flip", |app| edit(app, EditMsg::MirrorSelectedY)),
    ("Flip", |app| edit(app, EditMsg::FlipSelection)),
];

fn edit(app: &mut Signex, msg: EditMsg) {
    let _ = app.dispatch_edit_message(msg);
}

/// The refusals Messages took in `caught`; a long one is cut at its end.
fn refused_since(caught: &OwnLines) -> Vec<String> {
    (caught.messages().into_iter())
        .filter(|line| {
            ["Align: ", "Rotate: ", "Flip: "]
                .iter()
                .any(|what| line.starts_with(what))
        })
        .collect()
}

#[test]
fn a_locked_footprint_or_no_selection_refuses_the_whole_run_and_says_why() {
    let nothing = "nothing is selected that this can act on".to_string();
    for (what, run) in GESTURES {
        for (items, why) in [
            (
                vec![ItemRef::Footprint(A), ItemRef::Footprint(LOCKED)],
                format!("{LOCKED_REF} is locked"),
            ),
            (Vec::new(), nothing.clone()),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let (mut app, path) = app_with(dir.path(), false);
            app.select_pcb_items(&items);
            let before = live(&app, &path);
            // The gesture is dispatched directly, on this thread.
            let caught = OwnLines::begin();

            run(&mut app);

            let line = format!("{what}: {why}; nothing changed");
            assert_eq!(refused_since(&caught), [line]);
            assert_eq!(live(&app, &path), before, "{what}");
            assert_eq!(steps(&app, &path), 0, "{what}");
        }
    }
}

#[test]
fn a_read_only_and_a_held_board_refuse_and_say_why() {
    for (what, run) in GESTURES {
        for newer in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let (app, path) = app_with(dir.path(), newer);
            let (host, book) = holder_host();
            let mut app = app.with_extensions(host);
            if !newer {
                hold(&book, &path);
            }
            app.select_pcb_items(&[ItemRef::Footprint(A), ItemRef::Footprint(B)]);
            let before = live(&app, &path);
            // The gesture is dispatched directly, on this thread.
            let caught = OwnLines::begin();

            run(&mut app);

            let said = refused_since(&caught);
            let why = if newer {
                "opened read-only"
            } else {
                HELD_REASON
            };
            assert_eq!(said.len(), 1, "{what} {newer}: {said:?}");
            assert!(said[0].starts_with(&format!("{what}: ")), "{said:?}");
            assert!(said[0].contains(why), "{said:?}");
            assert_eq!(live(&app, &path), before, "{what} {newer}");
        }
    }
}

/// Footprints already in line are silent, a read-only board included.
#[test]
fn footprints_already_in_line_say_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), true);
    app.select_pcb_items(&[ItemRef::Footprint(A)]);
    // The gesture is dispatched directly, on this thread.
    let caught = OwnLines::begin();
    let _ = app.handle_active_bar_action(ActiveBarAction::AlignLeft);
    assert_eq!(refused_since(&caught), Vec::<String>::new());
    assert_eq!(steps(&app, &path), 0);
}

#[test]
fn a_selected_pad_stands_for_its_footprint() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), false);
    let pad = ItemRef::Pad {
        footprint: A,
        pad: pad_of(A),
    };
    app.select_pcb_items(&[pad, ItemRef::Footprint(B)]);
    let _ = app.handle_active_bar_action(ActiveBarAction::AlignLeft);
    assert_eq!(position(&app, &path, B), Point::new(2.0, 9.0));
    assert_eq!(steps(&app, &path), 1);
    let left: Vec<ItemRef> = {
        let selection = app.interaction_state.pcb_selection.selection();
        selection.items().collect()
    };
    assert_eq!(left.len(), 2, "the selection stays");
}

/// Two footprints turn about the exact centre of their origins with snapping
/// off, and about the grid point next to it with snapping on.
#[test]
fn a_group_turn_is_on_the_grid_only_while_the_person_snaps() {
    for snaps in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = app_with(dir.path(), false);
        app.ui_state.snap_enabled = snaps;
        app.select_pcb_items(&[ItemRef::Footprint(A), ItemRef::Footprint(B)]);
        edit(&mut app, EditMsg::RotateSelectedClockwise);
        let at = position(&app, &path, A);
        // About (5, 6), A goes from (2, 3) to (8, 3).
        let exact = (at.x - 8.0).abs() < 1e-9 && (at.y - 3.0).abs() < 1e-9;
        assert_eq!(exact, !snaps, "snaps {snaps}: {at:?}");
        assert_eq!(steps(&app, &path), 1);
    }
}
