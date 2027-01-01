//! #3549 item 16: Paste, Paste Special and Duplicate on a board refuse a
//! part whose own layer, pads or copper drawings are on a copper layer the
//! board lacks, as they refuse tracks, vias and the other items (#3508).
//! Driven through `Signex::update` as the menu and keys drive them.

use std::path::{Path, PathBuf};

use pcb_geom::{ClickMode, ItemRef};
use signex_engine::pcb::{BoardClipboard, BoardItemId};
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;
use crate::pcb_canvas::PcbCanvasMsg;
use crate::test_scope::OwnLines;

const J1: Uuid = Uuid::from_u128(0x10);

/// J1 at (10, 10): a through-hole pad on the top and bottom copper and one
/// in the library's all-copper form, and a line on the top silkscreen. The
/// board lists no layers, so it has two copper layers.
fn two_layer_board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "footprints": [{
            "uuid": J1, "reference": "J1", "position": {"x": 10.0, "y": 10.0},
            "layer": "TopCopper",
            "pads": [
                {"uuid": Uuid::from_u128(0x11), "number": "1", "pad_type": "thru",
                 "shape": "circle", "position": {"x": 0.0, "y": 0.0},
                 "size": {"x": 1.6, "y": 1.6}, "drill": {"diameter": 0.9},
                 "layers": ["TopCopper", "BottomCopper"], "net": null},
                {"uuid": Uuid::from_u128(0x12), "number": "2", "pad_type": "thru",
                 "shape": "circle", "position": {"x": 2.54, "y": 0.0},
                 "size": {"x": 1.6, "y": 1.6}, "drill": {"diameter": 0.9},
                 "layers": ["*.Cu", "*.Mask"], "net": null}
            ],
            "graphics": [{"graphic_type": "line", "layer": "TopSilkscreen", "width": 0.15,
                          "start": {"x": -1.0, "y": -1.0}, "end": {"x": 3.5, "y": -1.0}}]
        }]
    }))
    .unwrap()
}

/// [`two_layer_board`] with six copper layers. Each test names its own
/// inner layer, so its Messages line is its own in the shared ring.
fn six_layer_board() -> PcbBoard {
    let mut board = two_layer_board();
    board.layers = serde_json::from_value(serde_json::json!([
        {"id": 0, "name": "TopCopper", "layer_type": "signal"},
        {"id": 1, "name": "Inner1Copper", "layer_type": "signal"},
        {"id": 2, "name": "Inner2Copper", "layer_type": "signal"},
        {"id": 3, "name": "Inner3Copper", "layer_type": "signal"},
        {"id": 4, "name": "Inner4Copper", "layer_type": "signal"},
        {"id": 31, "name": "BottomCopper", "layer_type": "signal"}
    ]))
    .unwrap();
    board
}

/// [`six_layer_board`] with J1's first pad on `inner` too.
fn part_with_a_pad_on(inner: &str) -> PcbBoard {
    let mut board = six_layer_board();
    board.footprints[0].pads[0].layers =
        vec!["TopCopper".into(), inner.into(), "BottomCopper".into()];
    board
}

fn app_with(dir: &Path, board: PcbBoard) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path)
}

fn live(app: &Signex, path: &Path) -> String {
    serde_json::to_string(app.document_state.pcb_board(path).expect("board")).unwrap()
}

fn footprint_count(app: &Signex, path: &Path) -> usize {
    app.document_state
        .pcb_board(path)
        .expect("board")
        .footprints
        .len()
}

fn run(app: &mut Signex, id: &str) {
    let command = AppCommandId::new(id).expect("a catalog id");
    let _ = app.update(Message::Menu(MenuMessage::Command(command)));
}

/// Paste the clipboard at (40, 40) by a pointer move and a click.
fn paste_at_cursor(app: &mut Signex) {
    run(app, "paste");
    let at = Point::new(40.0, 40.0);
    let _ = app.update(Message::PcbCanvas(PcbCanvasMsg::PointerMoved {
        at,
        zoom_pct: 100.0,
        tolerance_mm: 0.05,
    }));
    let _ = app.update(Message::PcbCanvas(PcbCanvasMsg::Clicked {
        at,
        tolerance_mm: 0.05,
        mode: ClickMode::Replace,
    }));
}

fn copy_of_j1(source: &PcbBoard) -> BoardClipboard {
    BoardClipboard::copy(source, &[BoardItemId::Footprint(J1)], 1.0)
        .unwrap()
        .expect("the part is copied")
}

/// How many Messages lines from `command` name `layer` as missing.
fn said_missing(caught: &OwnLines, command: &str, layer: &str) -> usize {
    let wanted = format!("{command}: nothing was pasted. The copy holds an item on {layer}");
    (caught.messages().into_iter())
        .map(|line| line.replace(['\u{2068}', '\u{2069}'], ""))
        .filter(|line| line.contains(&wanted))
        .count()
}

/// Run `paste` on a two-layer board with the clipboard holding J1 of
/// `source`: the board is unchanged and clean, and Messages names `layer`.
fn assert_refused(source: &PcbBoard, command: &str, layer: &str, paste: impl Fn(&mut Signex)) {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), two_layer_board());
    app.interaction_state.pcb_clipboard = Some(copy_of_j1(source));
    // The paste is handled in `update`, on this thread.
    let caught = OwnLines::begin();
    let unchanged = live(&app, &path);
    paste(&mut app);
    assert_eq!(
        live(&app, &path),
        unchanged,
        "{command}: nothing was pasted"
    );
    assert_eq!(app.document_state.dirty_document_count(), 0, "{command}");
    assert_eq!(
        said_missing(&caught, command, layer),
        1,
        "{command}: names {layer}"
    );
}

#[test]
fn a_part_with_a_pad_on_a_missing_inner_layer_is_not_pasted() {
    let source = part_with_a_pad_on("Inner3Copper");
    assert_refused(&source, "Paste", "Inner3Copper", paste_at_cursor);
    assert_refused(&source, "Paste Special", "Inner3Copper", |app| {
        run(app, "smart_paste")
    });
}

#[test]
fn a_part_with_a_copper_drawing_on_a_missing_inner_layer_is_not_pasted() {
    let mut source = six_layer_board();
    source.footprints[0].graphics[0].layer = "Inner4Copper".into();
    assert_refused(&source, "Paste", "Inner4Copper", paste_at_cursor);
}

/// A board that lost a copper layer one of its parts' pads still names
/// (the Layer Stack removed it): Duplicate of that part is refused too.
#[test]
fn duplicate_of_a_part_on_a_layer_the_board_lacks_is_refused() {
    let mut board = part_with_a_pad_on("Inner2Copper");
    board.layers.clear();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), board);
    app.select_pcb_items(&[ItemRef::Footprint(J1)]);
    // The Duplicate is handled in `update`, on this thread.
    let caught = OwnLines::begin();
    let unchanged = live(&app, &path);
    run(&mut app, "duplicate");
    assert_eq!(live(&app, &path), unchanged, "nothing was duplicated");
    assert_eq!(app.document_state.dirty_document_count(), 0);
    assert_eq!(said_missing(&caught, "Duplicate", "Inner2Copper"), 1);
}

/// A through-hole part of a two-layer board names only the outer copper (or
/// all copper in the library's form): it pastes onto a two-layer board.
#[test]
fn a_two_layer_through_hole_part_pastes_onto_a_two_layer_board() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), two_layer_board());
    app.interaction_state.pcb_clipboard = Some(copy_of_j1(&two_layer_board()));
    paste_at_cursor(&mut app);
    assert_eq!(footprint_count(&app, &path), 2, "Paste placed the part");
    run(&mut app, "smart_paste");
    assert_eq!(footprint_count(&app, &path), 3, "Paste Special placed it");
}
