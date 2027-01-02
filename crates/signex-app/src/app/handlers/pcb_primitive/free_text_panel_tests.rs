//! #4582: a footprint's free text in the String panel, through
//! `Signex::update`: its face and mirror are set as one board undo step
//! each; a locked footprint shows its rows locked.

use std::path::{Path, PathBuf};

use pcb_geom::ItemRef;
use signex_types::pcb::{Footprint, FpGraphic, Point};
use signex_types::pcb_free::free_pad_frame;
use signex_types::project::SetupProfile;
use uuid::Uuid;

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, Signex};
use crate::dock::DockMessage;
use crate::panels::pcb_primitive_properties::{
    Editability, PcbPrimitiveFacts, PrimitiveFlag, PrimitiveTarget, TextFacts,
};
use crate::panels::{PanelMsg, PcbPrimitiveMsg};

const J5: Uuid = Uuid::from_u128(0x4582);
const TEXT: ItemRef = ItemRef::FreeText {
    footprint: J5,
    index: 0,
};

fn free_text() -> FpGraphic {
    FpGraphic {
        graphic_type: "text".into(),
        layer: "TopSilkscreen".into(),
        width: 0.12,
        start: None,
        end: None,
        center: None,
        mid: None,
        radius: 0.0,
        points: Vec::new(),
        text: "ABC".into(),
        font_size: 1.0,
        position: Some(Point::new(0.0, 3.0)),
        rotation: 0.0,
        fill: String::new(),
        text_style: Default::default(),
    }
}

/// J5 at (10, 10) drawing the free text "ABC".
fn app_with_free_text(dir: &Path, locked: bool) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let mut board = SetupProfile::Standard.pcb(2).new_board();
    board.footprints.push(Footprint {
        uuid: J5,
        reference: "J5".into(),
        position: Point::new(10.0, 10.0),
        locked,
        graphics: vec![free_text()],
        ..free_pad_frame()
    });
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path)
}

fn send(app: &mut Signex, msg: PcbPrimitiveMsg) {
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::PcbPrimitive(
        msg,
    ))));
}

fn target(path: &Path) -> PrimitiveTarget {
    PrimitiveTarget {
        board: path.to_path_buf(),
        items: vec![TEXT],
    }
}

fn shown(app: &mut Signex, path: &Path) -> TextFacts {
    let board = app.document_state.pcb_board(path).expect("board").clone();
    app.select_pcb_items(&[TEXT]);
    match app.pcb_primitive_facts(path, &board) {
        Some(PcbPrimitiveFacts::Text(f)) => f,
        other => panic!("the String panel, not {other:?}"),
    }
}

fn drawn(app: &Signex, path: &Path) -> FpGraphic {
    let board = app.document_state.pcb_board(path).expect("board");
    board.footprints[0].graphics[0].clone()
}

fn undo_len(app: &Signex, path: &Path) -> usize {
    app.document_state
        .board_engine(path)
        .expect("board")
        .undo_len()
}

#[test]
fn the_string_panel_sets_a_free_texts_face_and_mirror() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_free_text(dir.path(), false);
    let facts = shown(&mut app, &path);
    assert!(facts.in_footprint);
    assert_eq!(facts.text.as_deref(), Some("ABC"));
    assert_eq!(facts.common.editability, Editability::Editable);
    let inverted = PcbPrimitiveMsg::FlagToggled {
        target: target(&path),
        flag: PrimitiveFlag::Inverted,
        on: true,
    };
    send(&mut app, inverted);
    assert!(drawn(&app, &path).text_style.face.inverted);
    assert_eq!(undo_len(&app, &path), 1);
    let mirror = PcbPrimitiveMsg::StringMirrorPicked {
        target: target(&path),
        own: Some(true),
    };
    send(&mut app, mirror);
    assert_eq!(drawn(&app, &path).text_style.mirrored, Some(true));
    assert_eq!(undo_len(&app, &path), 2);
    assert_eq!(shown(&mut app, &path).mirror, Some(Some(true)));
    assert_eq!(drawn(&app, &path).text, "ABC", "its words stay");
}

#[test]
fn a_free_text_of_a_locked_footprint_shows_locked_and_keeps_its_face() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_free_text(dir.path(), true);
    let locked = shown(&mut app, &path).common.editability;
    assert_eq!(locked, Editability::Locked);
    let inverted = PcbPrimitiveMsg::FlagToggled {
        target: target(&path),
        flag: PrimitiveFlag::Inverted,
        on: true,
    };
    send(&mut app, inverted);
    assert!(!drawn(&app, &path).text_style.face.inverted);
    assert_eq!(undo_len(&app, &path), 0);
}
