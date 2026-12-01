//! #2582: arcs, strings, dimensions, drawings and copper areas lock from
//! the header lock of their Properties panel, the board menu and an agent;
//! while locked the panel says so and Delete and a field edit change
//! nothing. Each lock is one board undo step.

use std::path::{Path, PathBuf};

use pcb_geom::{ItemRef, PickKind};
use signex_engine::pcb::BoardItemId;
use signex_engine::pcb::lock::is_locked;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_arc::TrackArc;
use signex_types::pcb_dimension::LinearDimension;
use uuid::Uuid;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, Message, Signex};
use crate::dock::DockMessage;
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;
use crate::panels::pcb_primitive_properties::{Editability, PrimitiveField, PrimitiveTarget};
use crate::panels::{PanelMsg, PcbPrimitiveMsg};

const POUR: Uuid = Uuid::from_u128(0x301);
const TEXT: Uuid = Uuid::from_u128(0x401);
const SECOND_TEXT: Uuid = Uuid::from_u128(0x402);
const ARC: Uuid = Uuid::from_u128(0x501);
const DIMENSION: Uuid = Uuid::from_u128(0x601);
const DRAWING: Uuid = Uuid::from_u128(0x701);

/// A pour, a string, an arc, a dimension and a line drawing, apart.
fn board() -> PcbBoard {
    let mut board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "nets": [{"number": 1, "name": "GND"}],
        "zones": [{"uuid": POUR, "net": 1, "net_name": "GND", "layer": "TopCopper",
                   "fill_type": "pour",
                   "outline": [{"x": 30.0, "y": 0.0}, {"x": 40.0, "y": 0.0},
                               {"x": 40.0, "y": 10.0}, {"x": 30.0, "y": 10.0}]}],
        "texts": [{"uuid": TEXT, "text": "rev A", "position": {"x": 50.0, "y": 0.0},
                   "layer": "TopSilkscreen", "font_size": 1.0}],
        "graphics": [{"uuid": DRAWING, "graphic_type": "line", "layer": "TopSilkscreen",
                      "width": 0.1, "start": {"x": 0.0, "y": 40.0},
                      "end": {"x": 5.0, "y": 40.0}}]
    }))
    .unwrap();
    board.free.arcs.push(TrackArc {
        uuid: ARC,
        start: Point::new(60.0, 0.0),
        mid: Point::new(62.0, 2.0),
        end: Point::new(64.0, 0.0),
        width: 0.2,
        layer: "TopSilkscreen".into(),
        net: 0,
        locked: false,
        end_cap: Default::default(),
    });
    board.free.dimensions.push(LinearDimension::new(
        DIMENSION,
        Point::new(0.0, 20.0),
        Point::new(10.0, 20.0),
        2.0,
    ));
    board
}

/// Each lockable kind of the board: how a selection names it, its board
/// id, and a field of its panel a typed value edits.
fn kinds(board: &PcbBoard) -> Vec<(ItemRef, BoardItemId, PrimitiveField)> {
    let pour = PickKind::of_zone(&board.zones[0]).expect("a pour is picked");
    let drawing = PickKind::of_graphic(board.graphics[0].kind().expect("a line"));
    vec![
        (
            ItemRef::Zone {
                zone: POUR,
                kind: pour,
            },
            BoardItemId::Zone(POUR),
            PrimitiveField::Clearance,
        ),
        (
            ItemRef::Text(TEXT),
            BoardItemId::Text(TEXT),
            PrimitiveField::X,
        ),
        (ItemRef::Arc(ARC), BoardItemId::Arc(ARC), PrimitiveField::X),
        (
            ItemRef::Dimension(DIMENSION),
            BoardItemId::Dimension(DIMENSION),
            PrimitiveField::StartX,
        ),
        (
            ItemRef::Graphic {
                graphic: DRAWING,
                kind: drawing,
            },
            BoardItemId::Graphic(DRAWING),
            PrimitiveField::StartX,
        ),
    ]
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

fn snapshot(app: &Signex, path: &Path) -> String {
    serde_json::to_string(board_of(app, path)).unwrap()
}

fn run(app: &mut Signex, command: &str) {
    let id = AppCommandId::new(command).expect("a catalog id");
    let _ = app.update(Message::Menu(MenuMessage::Command(id)));
}

fn panel(app: &mut Signex, msg: PcbPrimitiveMsg) {
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::PcbPrimitive(
        msg,
    ))));
}

fn target(path: &Path, item: ItemRef) -> PrimitiveTarget {
    PrimitiveTarget {
        board: path.to_path_buf(),
        items: vec![item],
    }
}

fn type_value(app: &mut Signex, target: &PrimitiveTarget, field: PrimitiveField) {
    panel(
        app,
        PcbPrimitiveMsg::FieldTyped {
            target: target.clone(),
            field,
            text: "1.5".into(),
        },
    );
    panel(
        app,
        PcbPrimitiveMsg::FieldSubmitted {
            target: target.clone(),
            field,
        },
    );
}

#[test]
fn each_kind_locks_from_its_header_and_refuses_edits_and_delete_until_unlocked() {
    for (item, id, field) in kinds(&board()) {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = app_with_board(dir.path());
        let shown = target(&path, item);
        panel(
            &mut app,
            PcbPrimitiveMsg::LockToggled {
                target: shown.clone(),
                locked: true,
            },
        );
        assert!(is_locked(board_of(&app, &path), id), "{id:?} locks");

        app.select_pcb_items(&[item]);
        let facts = app
            .pcb_primitive_facts(&path, &board_of(&app, &path).clone())
            .expect("the panel shows the item");
        assert_eq!(facts.common().editability, Editability::ItemLocked);
        assert_eq!(facts.common().locked, Some(true), "the header lock is on");
        assert!(facts.common().can_toggle_lock(), "the header lock is live");

        let locked = snapshot(&app, &path);
        type_value(&mut app, &shown, field);
        run(&mut app, "delete_selection");
        assert_eq!(
            snapshot(&app, &path),
            locked,
            "{id:?}: a locked item is neither edited nor deleted"
        );

        panel(
            &mut app,
            PcbPrimitiveMsg::LockToggled {
                target: shown.clone(),
                locked: false,
            },
        );
        assert!(!is_locked(board_of(&app, &path), id), "{id:?} unlocks");
        let facts = app
            .pcb_primitive_facts(&path, &board_of(&app, &path).clone())
            .expect("the panel shows the item");
        assert_eq!(facts.common().editability, Editability::Editable);
        assert_eq!(facts.common().locked, Some(false));

        let _ = app.update(Message::Edit(EditMsg::Undo));
        assert!(
            is_locked(board_of(&app, &path), id),
            "{id:?}: the unlock is one step"
        );
    }
}

#[test]
fn the_board_menu_and_an_agent_lock_every_kind() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let kinds = kinds(board_of(&app, &path));
    let items: Vec<ItemRef> = kinds.iter().map(|(item, _, _)| *item).collect();
    app.select_pcb_items(&items);
    run(&mut app, "lock_board_items");
    for (_, id, _) in &kinds {
        assert!(is_locked(board_of(&app, &path), *id), "{id:?} locks");
    }

    let ids = format!("ids={TEXT},{POUR}");
    let id = AppCommandId::new("unlock_board_items").unwrap();
    let document = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&id, &[document.as_str(), ids.as_str()]).unwrap();
    match app.run_operands(&id, &args).0 {
        CommandOutcome::Answered(answer) => assert_eq!(answer["locked"], false),
        other => panic!("unlock_board_items answered nothing: {other:?}"),
    }
    let board = board_of(&app, &path);
    assert!(!is_locked(board, BoardItemId::Text(TEXT)));
    assert!(!is_locked(board, BoardItemId::Zone(POUR)));
    assert!(is_locked(board, BoardItemId::Arc(ARC)), "the others stay");
}

/// A selection of a locked and an unlocked string shows the header lock
/// mixed, with the count in its tooltip.
#[test]
fn a_partly_locked_selection_shows_the_lock_mixed() {
    let dir = tempfile::tempdir().unwrap();
    let mut board = board();
    let mut second = board.texts[0].clone();
    second.uuid = SECOND_TEXT;
    second.position = Point::new(50.0, 10.0);
    second.locked = true;
    board.texts.push(second);
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    app.select_pcb_items(&[ItemRef::Text(TEXT), ItemRef::Text(SECOND_TEXT)]);
    let facts = app
        .pcb_primitive_facts(&path, &board_of(&app, &path).clone())
        .expect("the string panel");
    assert_eq!(facts.common().locked, None);
    assert_eq!(facts.common().locked_count, Some((1, 2)));
    assert_eq!(facts.common().editability, Editability::ItemLocked);
}
