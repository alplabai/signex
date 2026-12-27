//! #2906: the diameter, centre-mark, angular, baseline, datum and leader
//! dimensions on a board, driven through `Signex::update`. Each kind's
//! command arms its tool and its clicks place it as one undo step; a
//! diameter, centre mark, angular dimension and leader follow what they
//! measure when it moves, in the same undo step; the board saves every
//! kind and reads it back.

use pcb_geom::ClickMode;
use signex_app::app::{ContextMenuMsg, EditMsg, FileMsg, Message, Signex};
use signex_app::diagnostics;
use signex_app::keymap::AppCommandId;
use signex_app::menu_bar::MenuMessage;
use signex_app::pcb_canvas::PcbCanvasMsg;
use signex_app::test_adapter::BoardEngines;
use signex_engine::pcb::{BoardCommand, BoardItem};
use signex_types::format::{SNXPCB_FORMAT_V1_20, SnxPcb};
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_dimension::BoardDimension;
use signex_types::pcb_dimension_kind::DimensionKind;
use uuid::Uuid;

const TRACK: Uuid = Uuid::from_u128(0x701);
const LINE: Uuid = Uuid::from_u128(0x702);
const CIRCLE: Uuid = Uuid::from_u128(0x703);
const TARGET: Uuid = Uuid::from_u128(0x704);

/// A track along y = 0 from the origin and a drawn line up x = 0 from it;
/// a drawn circle of radius 5 round (20, 20); a track from (30, 30) to
/// (40, 30) for a leader to point at.
fn board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 1.0, "trace_width": 0.3},
        "segments": [
            {"uuid": TRACK, "start": {"x": 0.0, "y": 0.0}, "end": {"x": 10.0, "y": 0.0},
             "width": 0.3, "layer": "TopCopper", "net": 0},
            {"uuid": TARGET, "start": {"x": 30.0, "y": 30.0}, "end": {"x": 40.0, "y": 30.0},
             "width": 0.3, "layer": "TopCopper", "net": 0}
        ],
        "graphics": [
            {"uuid": LINE, "graphic_type": "line", "layer": "TopSilkscreen", "width": 0.2,
             "start": {"x": 0.0, "y": 0.0}, "end": {"x": 0.0, "y": 10.0}, "center": null},
            {"uuid": CIRCLE, "graphic_type": "circle", "layer": "TopSilkscreen", "width": 0.2,
             "start": null, "end": {"x": 25.0, "y": 20.0},
             "center": {"x": 20.0, "y": 20.0}, "radius": 5.0}
        ]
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
    // The grid alone holds the clicks: this test is about the kinds, not
    // the object and axis snaps (#2879).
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

fn run(app: &mut Signex, command: &str) {
    let id = AppCommandId::new(command).expect("a catalog id");
    send(app, Message::Menu(MenuMessage::Command(id)));
}

fn click(app: &mut Signex, x: f64, y: f64) {
    send(
        app,
        Message::PcbCanvas(PcbCanvasMsg::Clicked {
            at: Point::new(x, y),
            tolerance_mm: 0.05,
            mode: ClickMode::Replace,
        }),
    );
}

fn right_click(app: &mut Signex) {
    send(app, Message::ContextMenu(ContextMenuMsg::Show(5.0, 5.0)));
}

fn double_click(app: &mut Signex, x: f64, y: f64) {
    let at = Point::new(x, y);
    send(
        app,
        Message::PcbCanvas(PcbCanvasMsg::DoubleClicked {
            at,
            tolerance_mm: 0.05,
        }),
    );
}

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
}

fn last(app: &Signex) -> BoardDimension {
    live(app).free.dimensions.last().expect("placed").clone()
}

/// Replace `item` on the board, as an edit elsewhere would.
fn replace(f: &mut Fixture, item: BoardItem) {
    let path = f.path.clone();
    f.app
        .execute_board_commands(
            &path,
            vec![BoardCommand::ReplaceItems { items: vec![item] }],
            None,
        )
        .expect("the edit applies");
}

/// A placement command, the kind it places and its clicks in mm.
type KindClicks = (&'static str, DimensionKind, &'static [(f64, f64)]);

/// Place each kind with its clicks: one undo step each.
fn place_every_kind(f: &mut Fixture) {
    let kinds: [KindClicks; 6] = [
        (
            "place_board_dimension_diameter",
            DimensionKind::Diameter,
            &[(20.0, 25.0)],
        ),
        (
            "place_board_dimension_center_mark",
            DimensionKind::CenterMark,
            &[(20.0, 25.0)],
        ),
        (
            "place_board_dimension_angular",
            DimensionKind::Angular,
            &[(5.0, 0.0), (0.0, 5.0), (3.0, 4.0)],
        ),
        (
            "place_board_dimension_baseline",
            DimensionKind::Baseline,
            &[(50.0, 50.0), (54.0, 50.0), (60.0, 50.0)],
        ),
        (
            "place_board_dimension_datum",
            DimensionKind::Datum,
            &[(50.0, 60.0), (53.0, 62.0), (58.0, 59.0)],
        ),
        (
            "place_board_dimension_leader",
            DimensionKind::Leader,
            &[(30.0, 30.0), (32.0, 33.0)],
        ),
    ];
    for (command, kind, clicks) in kinds {
        let before = snapshot(&f.app);
        let count = live(&f.app).free.dimensions.len();
        run(&mut f.app, command);
        for &(x, y) in clicks {
            click(&mut f.app, x, y);
        }
        match kind {
            DimensionKind::Baseline | DimensionKind::Datum => right_click(&mut f.app),
            DimensionKind::Leader => double_click(&mut f.app, 36.0, 33.0),
            _ => {}
        }
        assert_eq!(live(&f.app).free.dimensions.len(), count + 1, "{command}");
        assert_eq!(last(&f.app).effective_kind(), Some(kind), "{command}");
        let placed = snapshot(&f.app);
        send(&mut f.app, Message::Edit(EditMsg::Undo));
        assert_eq!(snapshot(&f.app), before, "{command}: one undo step");
        send(&mut f.app, Message::Edit(EditMsg::Redo));
        assert_eq!(snapshot(&f.app), placed, "{command}: redo");
        // With no clicks held, a right-click ends the tool.
        right_click(&mut f.app);
    }
}

fn of_kind(board: &PcbBoard, kind: DimensionKind) -> BoardDimension {
    let mut dimensions = board.free.dimensions.iter();
    let found = dimensions.find(|d| d.effective_kind() == Some(kind));
    found.expect("one of the kind").clone()
}

#[test]
fn each_new_kind_places_in_one_step_and_its_value_follows_what_it_measures() {
    let mut f = open_board();
    place_every_kind(&mut f);
    let board = live(&f.app);
    assert_eq!(
        of_kind(&board, DimensionKind::Diameter).value_text(),
        "⌀10.00mm"
    );
    assert_eq!(
        of_kind(&board, DimensionKind::Angular).value_text(),
        "90.00°"
    );
    assert_eq!(
        of_kind(&board, DimensionKind::Leader).measures,
        Some(TARGET)
    );

    // The circle grows to radius 6 and moves left: both on it follow.
    let mut circle = board.graphics[1].clone();
    circle.center = Some(Point::new(10.0, 20.0));
    circle.end = Some(Point::new(16.0, 20.0));
    let before = snapshot(&f.app);
    replace(&mut f, BoardItem::Graphic(circle));
    let board = live(&f.app);
    let diameter = of_kind(&board, DimensionKind::Diameter);
    assert_eq!(diameter.value_text(), "⌀12.00mm");
    assert!(close(
        of_kind(&board, DimensionKind::CenterMark).start,
        Point::new(10.0, 20.0)
    ));
    send(&mut f.app, Message::Edit(EditMsg::Undo));
    assert_eq!(snapshot(&f.app), before, "one undo puts all back");

    // The drawn line leans to 45 degrees: the angle reads 45.
    let mut line = live(&f.app).graphics[0].clone();
    line.end = Some(Point::new(10.0, 10.0));
    replace(&mut f, BoardItem::Graphic(line));
    let angular = of_kind(&live(&f.app), DimensionKind::Angular);
    assert_eq!(angular.value_text(), "45.00°");

    // The track the leader points at moves 2 mm right: the tip goes too.
    let mut target = live(&f.app).segments[1].clone();
    target.start = Point::new(32.0, 30.0);
    target.end = Point::new(42.0, 30.0);
    replace(&mut f, BoardItem::Segment(target));
    let leader = of_kind(&live(&f.app), DimensionKind::Leader);
    assert!(close(leader.start, Point::new(32.0, 30.0)), "{leader:?}");
    assert!(close(leader.end, Point::new(36.0, 33.0)), "the text stays");
}

#[test]
fn every_new_kind_is_saved_and_read_back() {
    let mut f = open_board();
    place_every_kind(&mut f);
    send(&mut f.app, Message::File(FileMsg::Save));
    let text = std::fs::read_to_string(&f.path).unwrap();
    assert!(
        text.starts_with(&format!("format = \"{SNXPCB_FORMAT_V1_20}\"")),
        "{text}"
    );
    let saved = SnxPcb::parse(&text).unwrap().board;
    let live = live(&f.app);
    assert_eq!(saved.free.dimensions.len(), 6);
    for kind in &DimensionKind::ALL[4..] {
        let (read, placed) = (of_kind(&saved, *kind), of_kind(&live, *kind));
        assert_eq!(read.measures, placed.measures, "{kind:?}");
        assert_eq!(read.measures_2, placed.measures_2, "{kind:?}");
        assert_eq!(read.points.len(), placed.points.len(), "{kind:?}");
        assert_eq!(read.origin.is_some(), placed.origin.is_some(), "{kind:?}");
        assert_eq!(read.value_texts(), placed.value_texts(), "{kind:?}");
        assert!(close(read.start, placed.start) && close(read.end, placed.end));
    }
}
