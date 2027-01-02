//! #4503 review: the String panel's Mirror row through `Signex::update`:
//! each pick is one board undo step, and By side removes the string's own
//! mirror again.

use std::path::{Path, PathBuf};

use pcb_geom::ItemRef;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, Signex};
use crate::dock::DockMessage;
use crate::panels::pcb_primitive_properties::{PcbPrimitiveFacts, PrimitiveTarget};
use crate::panels::{PanelMsg, PcbPrimitiveMsg};

const STRING: Uuid = Uuid::from_u128(0x4503);

/// One string on the bottom silkscreen, following its side.
fn app_with_string(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "texts": [{
            "uuid": STRING,
            "text": "LOGO",
            "position": { "x": 0.0, "y": 0.0 },
            "layer": "BottomSilkscreen",
            "font_size": 1.0,
        }],
    }))
    .unwrap();
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path)
}

fn pick(app: &mut Signex, path: &Path, own: Option<bool>) {
    let target = PrimitiveTarget {
        board: path.to_path_buf(),
        items: vec![ItemRef::Text(STRING)],
    };
    let picked = PcbPrimitiveMsg::StringMirrorPicked { target, own };
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::PcbPrimitive(
        picked,
    ))));
}

fn mirrored(app: &Signex, path: &Path) -> Option<bool> {
    app.document_state.pcb_board(path).expect("board").texts[0].mirrored
}

fn undo_len(app: &Signex, path: &Path) -> usize {
    app.document_state
        .board_engine(path)
        .expect("board")
        .undo_len()
}

/// The mirror the panel shows for the selected string.
fn shown(app: &mut Signex, path: &Path) -> Option<Option<bool>> {
    let board = app.document_state.pcb_board(path).expect("board").clone();
    app.select_pcb_items(&[ItemRef::Text(STRING)]);
    match app.pcb_primitive_facts(path, &board) {
        Some(PcbPrimitiveFacts::Text(f)) => f.mirror,
        other => panic!("the String panel, not {other:?}"),
    }
}

#[test]
fn the_mirror_row_sets_the_strings_own_mirror_and_by_side_removes_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_string(dir.path());
    assert_eq!(shown(&mut app, &path), Some(None), "by its side");
    pick(&mut app, &path, Some(false));
    assert_eq!(mirrored(&app, &path), Some(false));
    assert_eq!(undo_len(&app, &path), 1);
    assert_eq!(shown(&mut app, &path), Some(Some(false)));
    pick(&mut app, &path, None);
    assert_eq!(undo_len(&app, &path), 2);
    assert_eq!(mirrored(&app, &path), None, "By side removes it");
    assert_eq!(shown(&mut app, &path), Some(None));
}
