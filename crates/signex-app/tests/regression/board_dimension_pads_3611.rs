//! #3611: Diameter and Radial dimensions on a pad's rim and its drill
//! hole, driven through `Signex::update`. One click places each; a move of
//! the footprint takes both with it in the same undo step; the board saves
//! the link and reads it back.

use pcb_geom::ClickMode;
use signex_app::app::{EditMsg, FileMsg, Message, Signex};
use signex_app::diagnostics;
use signex_app::keymap::AppCommandId;
use signex_app::menu_bar::MenuMessage;
use signex_app::pcb_canvas::PcbCanvasMsg;
use signex_app::test_adapter::BoardEngines;
use signex_engine::pcb::BoardCommand;
use signex_engine::pcb::dimension_refit::circle_by_id;
use signex_types::format::SnxPcb;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_dimension::BoardDimension;
use signex_types::pcb_dimension_kind::DimensionKind;
use uuid::Uuid;

const PART: Uuid = Uuid::from_u128(0x801);
const PAD: Uuid = Uuid::from_u128(0x802);

/// A 0.05 mm grid; U1 at (10, 10) with a round through pad (1.6 mm, drill
/// 0.8) at its origin.
fn board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.05, "trace_width": 0.3},
        "footprints": [{
            "uuid": PART, "reference": "U1", "position": {"x": 10.0, "y": 10.0},
            "layer": "TopCopper",
            "pads": [{"uuid": PAD, "number": "1", "pad_type": "thru", "shape": "circle",
                      "position": {"x": 0.0, "y": 0.0}, "size": {"x": 1.6, "y": 1.6},
                      "drill": {"diameter": 0.8}, "layers": ["TopCopper", "BottomCopper"],
                      "net": null}]
        }]
    }))
    .unwrap()
}

struct Fixture {
    app: Signex,
    path: std::path::PathBuf,
    _tmp: tempfile::TempDir,
}

fn open_board() -> Fixture {
    let _ = diagnostics::init_logging();
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("board.snxpcb");
    std::fs::write(&path, SnxPcb::new(board()).write_string().unwrap()).unwrap();
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let task = app.update(Message::File(FileMsg::Opened(Some(path.clone()))));
    crate::drive::drive(&mut app, task);
    // The grid alone holds the clicks, not the pad-centre snap.
    app.ui_state.pcb_snap.objects.clear();
    app.ui_state.pcb_snap.to_axes = false;
    Fixture {
        app,
        path,
        _tmp: tmp,
    }
}

fn send(app: &mut Signex, message: Message) {
    signex_app::test_adapter::saves_to_disk(app);
    let task = app.update(message);
    crate::drive::drive(app, task);
}

fn live(app: &Signex) -> PcbBoard {
    let docs = &app.document_state;
    docs.tab_board_engine(docs.active_tab)
        .map(|engine| engine.board())
        .expect("a board is open")
        .clone()
}

fn snapshot(app: &Signex) -> String {
    serde_json::to_string(&live(app)).unwrap()
}

fn place(app: &mut Signex, command: &str, x: f64, y: f64) {
    let id = AppCommandId::new(command).expect("a catalog id");
    send(app, Message::Menu(MenuMessage::Command(id)));
    send(
        app,
        Message::PcbCanvas(PcbCanvasMsg::Clicked {
            at: Point::new(x, y),
            tolerance_mm: 0.05,
            mode: ClickMode::Replace,
        }),
    );
}

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
}

fn of_kind(board: &PcbBoard, kind: DimensionKind) -> BoardDimension {
    let mut dimensions = board.free.dimensions.iter();
    let found = dimensions.find(|d| d.effective_kind() == Some(kind));
    found.expect("one of the kind").clone()
}

/// A diameter on the rim and a radial on the drill of U1's pad.
fn place_both(f: &mut Fixture) {
    place(&mut f.app, "place_board_dimension_diameter", 10.9, 10.0);
    place(&mut f.app, "place_board_dimension_radial", 10.45, 10.0);
    let board = live(&f.app);
    assert_eq!(board.free.dimensions.len(), 2, "one click each");
    let rim = of_kind(&board, DimensionKind::Diameter);
    assert_eq!(
        (rim.measures, rim.value_text().as_str()),
        (Some(PAD), "⌀1.60mm")
    );
    let hole = of_kind(&board, DimensionKind::Radial);
    assert_eq!(hole.value_text(), "R0.40mm");
    assert_ne!(hole.measures, Some(PAD), "the drill, not the rim");
}

#[test]
fn dimensions_on_a_pad_follow_its_footprint_in_one_undo_step() {
    let mut f = open_board();
    place_both(&mut f);
    let before = snapshot(&f.app);
    let path = f.path.clone();
    f.app
        .execute_board_commands(
            &path,
            vec![BoardCommand::MoveFootprint {
                footprint: PART,
                to: Point::new(20.0, 15.0),
            }],
            None,
        )
        .expect("the move applies");
    let board = live(&f.app);
    for kind in [DimensionKind::Diameter, DimensionKind::Radial] {
        let d = of_kind(&board, kind);
        assert!(
            close(d.start, Point::new(20.0, 15.0)),
            "{kind:?}: {:?}",
            d.start
        );
    }
    send(&mut f.app, Message::Edit(EditMsg::Undo));
    assert_eq!(snapshot(&f.app), before, "one undo puts all back");
}

#[test]
fn the_link_to_a_pad_is_saved_and_read_back() {
    let mut f = open_board();
    place_both(&mut f);
    send(&mut f.app, Message::File(FileMsg::Save));
    let text = std::fs::read_to_string(&f.path).unwrap();
    let saved = SnxPcb::parse(&text).unwrap().board;
    let live = live(&f.app);
    for kind in [DimensionKind::Diameter, DimensionKind::Radial] {
        let (read, placed) = (of_kind(&saved, kind), of_kind(&live, kind));
        assert_eq!(read.measures, placed.measures, "{kind:?}");
        let circle = circle_by_id(&saved, read.measures.unwrap()).expect("found after reload");
        assert!(close(circle.centre, Point::new(10.0, 10.0)), "{kind:?}");
    }
}
