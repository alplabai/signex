//! #4324: a placed rectangle on a paste layer shows a Filled box in its
//! Properties panel; ticking it fills the drawing in one board undo step,
//! and Undo empties it again. A line has no Filled row.

use std::path::{Path, PathBuf};

use pcb_geom::{ItemRef, PickKind};
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, Message, Signex};
use crate::dock::DockMessage;
use crate::panels::pcb_primitive_properties::{PcbPrimitiveFacts, PrimitiveTarget};
use crate::panels::{PanelMsg, PcbPrimitiveMsg};

const RECT: Uuid = Uuid::from_u128(0x4324);
const LINE: Uuid = Uuid::from_u128(0x4325);

/// A rectangle on the top paste and a line on the top silkscreen.
fn board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "graphics": [
            {"uuid": RECT, "graphic_type": "rect", "layer": "TopPaste", "width": 0.0,
             "start": {"x": 0.0, "y": 0.0}, "end": {"x": 2.0, "y": 1.0}},
            {"uuid": LINE, "graphic_type": "line", "layer": "TopSilkscreen", "width": 0.1,
             "start": {"x": 0.0, "y": 5.0}, "end": {"x": 5.0, "y": 5.0}}
        ]
    }))
    .unwrap()
}

fn app_with_board(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board());
    (app, path)
}

fn board_of<'a>(app: &'a Signex, path: &Path) -> &'a PcbBoard {
    app.document_state.pcb_board(path).expect("board")
}

fn item(board: &PcbBoard, id: Uuid) -> ItemRef {
    let g = board
        .graphics
        .iter()
        .find(|g| g.uuid == id)
        .expect("drawing");
    ItemRef::Graphic {
        graphic: id,
        kind: PickKind::of_graphic(g.kind().expect("a kind")),
    }
}

/// The drawing facts the panel shows for `id` selected.
fn shown(app: &mut Signex, path: &Path, id: Uuid) -> (bool, Option<bool>) {
    let board = board_of(app, path).clone();
    app.select_pcb_items(&[item(&board, id)]);
    match app.pcb_primitive_facts(path, &board) {
        Some(PcbPrimitiveFacts::Graphic(f)) => (f.takes_fill, f.filled),
        other => panic!("the drawing panel, not {other:?}"),
    }
}

fn filled(app: &Signex, path: &Path) -> bool {
    let board = board_of(app, path);
    board.graphics.iter().any(|g| g.uuid == RECT && g.filled)
}

#[test]
fn a_paste_rectangle_is_filled_from_its_panel_and_undone_in_one_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    assert_eq!(shown(&mut app, &path, RECT), (true, Some(false)));
    assert!(!shown(&mut app, &path, LINE).0, "a line has no Filled row");

    let board = board_of(&app, &path).clone();
    let target = PrimitiveTarget {
        board: path.clone(),
        items: vec![item(&board, RECT)],
    };
    let toggled = PcbPrimitiveMsg::GraphicFilledToggled { target, on: true };
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::PcbPrimitive(
        toggled,
    ))));
    assert!(filled(&app, &path));
    assert_eq!(shown(&mut app, &path, RECT), (true, Some(true)));

    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert!(!filled(&app, &path), "one undo step empties it");
}
