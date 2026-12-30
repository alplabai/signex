//! #4418 — a click tool of the board and its command make the same object:
//! each test places one by clicks on one board and by operands on a copy of
//! it. Only the ids of the new objects differ.

use std::path::{Path, PathBuf};

use serde_json::Value;
use signex_types::pcb::{Pad, PcbBoard, Point, Zone};
use signex_types::pcb_arc::TrackArc;
use signex_types::pcb_dimension::BoardDimension;
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};
use uuid::Uuid;

use super::tests::{board_of, click, escape, grid_only, run};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, PcbMsg, PcbViewMsg, Signex};
use crate::keymap::AppCommandId;

const TRACK: Uuid = Uuid::from_u128(0x10);
const LINE: Uuid = Uuid::from_u128(0x11);
const CIRCLE: Uuid = Uuid::from_u128(0x12);
const TARGET: Uuid = Uuid::from_u128(0x13);
const POUR: Uuid = Uuid::from_u128(0x14);

/// The tool, the kind it draws, its clicks and the operands of the command.
type DimensionCase = (&'static str, &'static str, Vec<(f64, f64)>, Vec<String>);

/// Where the board counts from, so a command's points are not the board's.
const ORIGIN: Point = Point { x: 5.0, y: 40.0 };

/// A 1 mm grid; a net-3 track along y = 0 and a drawn line up x = 0 from the
/// same point; a drawn circle of radius 5 round (20, 20); a free track from
/// (30, 30); a pour over (50, 50)..(60, 60).
fn board() -> PcbBoard {
    let at = |x: f64, y: f64| serde_json::json!({"x": x, "y": y});
    let mut board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 1.0, "trace_width": 0.3, "clearance": 0.2},
        "nets": [{"number": 3, "name": "GND"}],
        "segments": [
            {"uuid": TRACK, "start": at(0.0, 0.0), "end": at(10.0, 0.0),
             "width": 0.5, "layer": "TopCopper", "net": 3},
            {"uuid": TARGET, "start": at(30.0, 30.0), "end": at(40.0, 30.0),
             "width": 0.3, "layer": "TopCopper", "net": 0}
        ],
        "graphics": [
            {"uuid": LINE, "graphic_type": "line", "layer": "TopSilkscreen", "width": 0.2,
             "start": at(0.0, 0.0), "end": at(0.0, 10.0), "center": null},
            {"uuid": CIRCLE, "graphic_type": "circle", "layer": "TopSilkscreen", "width": 0.2,
             "start": null, "end": at(25.0, 20.0), "center": at(20.0, 20.0), "radius": 5.0}
        ],
        "zones": [{"uuid": POUR, "net": 3, "net_name": "GND", "layer": "TopCopper",
                   "fill_type": "pour", "thermal_relief": false,
                   "outline": [at(50.0, 50.0), at(60.0, 50.0), at(60.0, 60.0), at(50.0, 60.0)]}]
    }))
    .expect("the fixture board");
    board.options.origin.at = ORIGIN;
    board
}

fn open(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board());
    grid_only(&mut app);
    (app, path)
}

/// The board after `ids` ran and the board was clicked at `clicks`; Esc
/// places a shape that takes any number of points.
fn by_clicks(layer: Option<PcbLayer>, ids: &[&str], clicks: &[(f64, f64)]) -> PcbBoard {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = open(dir.path());
    if let Some(layer) = layer {
        let picked = PcbViewMsg::ActiveLayerPicked(layer);
        let _ = app.update(Message::Pcb(PcbMsg::View(picked)));
    }
    for id in ids {
        run(&mut app, id);
    }
    for &(x, y) in clicks {
        click(&mut app, x, y);
    }
    escape(&mut app);
    board_of(&app, &path).clone()
}

/// The board after the command `id` ran on it with `operands`.
fn by_command(id: &str, operands: &[String]) -> PcbBoard {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = open(dir.path());
    let command = AppCommandId::new(id).expect("a catalog id");
    let document = format!("document={}", path.display());
    let mut texts = vec![document.as_str()];
    texts.extend(operands.iter().map(String::as_str));
    let args = CommandArgs::parse_operands(&command, &texts).expect("operands parse");
    let outcome = app.run_operands_settled(&command, &args).0;
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{id} {operands:?}: {outcome:?}"
    );
    board_of(&app, &path).clone()
}

/// `name=x,y` for the point (x, y) of the board, from its origin with Y up.
fn at(name: &str, x: f64, y: f64) -> String {
    format!("{name}={},{}", x - ORIGIN.x, ORIGIN.y - y)
}

/// `points=..` for `points` of the board.
fn points(points: &[(f64, f64)]) -> String {
    let typed: Vec<String> = points
        .iter()
        .map(|&(x, y)| format!("{},{}", x - ORIGIN.x, ORIGIN.y - y))
        .collect();
    format!("points={}", typed.join(";"))
}

/// What the tools of this unit place, the ids of the new objects left out.
#[derive(Debug, PartialEq)]
struct Objects {
    pads: Vec<Pad>,
    arcs: Vec<TrackArc>,
    dimensions: Vec<BoardDimension>,
    texts: Vec<Value>,
    zones: Vec<Zone>,
}

fn objects(mut board: PcbBoard) -> Objects {
    board
        .free
        .pads
        .iter_mut()
        .for_each(|o| o.uuid = Uuid::nil());
    board
        .free
        .arcs
        .iter_mut()
        .for_each(|o| o.uuid = Uuid::nil());
    (board.free.dimensions.iter_mut()).for_each(|o| o.uuid = Uuid::nil());
    board.texts.iter_mut().for_each(|o| o.uuid = Uuid::nil());
    (board.zones.iter_mut())
        .filter(|zone| zone.uuid != POUR)
        .for_each(|zone| zone.uuid = Uuid::nil());
    Objects {
        pads: board.free.pads,
        arcs: board.free.arcs,
        dimensions: board.free.dimensions,
        texts: (board.texts.iter())
            .map(|text| serde_json::to_value(text).expect("a string as JSON"))
            .collect(),
        zones: board.zones,
    }
}

/// Both boards changed, and to the same objects.
fn assert_same(clicked: PcbBoard, commanded: PcbBoard, what: &str) {
    let (clicked, commanded) = (objects(clicked), objects(commanded));
    assert_ne!(clicked, objects(board()), "{what}: the click placed it");
    assert_eq!(clicked, commanded, "{what}");
}

fn silkscreen() -> PcbLayer {
    PcbLayer::Technical(TechnicalLayer::SilkscreenTop)
}

#[test]
fn a_pad_by_click_and_by_command_are_the_same_pad() {
    // On the net-3 track: both take the net under them.
    assert_same(
        by_clicks(None, &["place_board_pad"], &[(4.0, 0.0)]),
        by_command(
            "add_board_pad",
            &[at("at", 4.0, 0.0), "layer=TopCopper".into()],
        ),
        "a surface pad",
    );
    assert_same(
        by_clicks(Some(silkscreen()), &["place_board_pad"], &[(4.0, 6.0)]),
        by_command(
            "add_board_pad",
            &[at("at", 4.0, 6.0), "layer=TopSilkscreen".into()],
        ),
        "a through-hole pad",
    );
}

#[test]
fn a_string_by_click_and_by_command_are_the_same_string() {
    assert_same(
        by_clicks(Some(silkscreen()), &["place_board_string"], &[(4.0, 6.0)]),
        by_command(
            "add_board_string",
            &[
                at("at", 4.0, 6.0),
                "layer=TopSilkscreen".into(),
                "text=String".into(),
            ],
        ),
        "a string",
    );
}

/// The Arc tool in its any-angle mode takes the start, the end, then a point
/// on the arc.
#[test]
fn an_arc_by_click_and_by_command_are_the_same_arc() {
    let tool = ["place_board_arc", "cycle_arc_mode", "cycle_arc_mode"];
    assert_same(
        by_clicks(None, &tool, &[(0.0, 0.0), (6.0, 0.0), (3.0, 2.0)]),
        by_command(
            "add_board_arc",
            &[
                "layer=TopCopper".into(),
                at("start", 0.0, 0.0),
                at("through", 3.0, 2.0),
                at("end", 6.0, 0.0),
            ],
        ),
        "an arc",
    );
}

#[test]
fn a_slice_by_click_and_by_command_cut_the_same_pieces() {
    assert_same(
        by_clicks(
            None,
            &["place_board_slice_pour"],
            &[(53.0, 45.0), (53.0, 65.0)],
        ),
        by_command(
            "slice_board_pours",
            &[
                "layer=TopCopper".into(),
                at("start", 53.0, 45.0),
                at("end", 53.0, 65.0),
            ],
        ),
        "a slice",
    );
}

#[test]
fn a_dimension_of_each_kind_by_click_and_by_command_is_the_same_dimension() {
    let along = [at("start", 1.0, 3.0), at("end", 6.0, 5.0)];
    let circle = [format!("target={CIRCLE}"), at("at", 20.0, 25.0)];
    let listed = [(50.0, 5.0), (54.0, 7.0), (60.0, 9.0)];
    let leader = [(30.0, 30.0), (36.0, 33.0)];
    let cases: Vec<DimensionCase> = vec![
        (
            "place_board_dimension",
            "aligned",
            vec![(1.0, 3.0), (6.0, 5.0), (6.0, 8.0)],
            [along.to_vec(), vec![at("at", 6.0, 8.0)]].concat(),
        ),
        (
            "place_board_dimension_horizontal",
            "horizontal",
            vec![(1.0, 3.0), (6.0, 5.0), (6.0, 8.0)],
            [along.to_vec(), vec![at("at", 6.0, 8.0)]].concat(),
        ),
        (
            "place_board_dimension_vertical",
            "vertical",
            vec![(1.0, 3.0), (6.0, 5.0), (9.0, 5.0)],
            [along.to_vec(), vec![at("at", 9.0, 5.0)]].concat(),
        ),
        (
            "place_board_dimension_radial",
            "radial",
            vec![(20.0, 25.0)],
            circle.to_vec(),
        ),
        (
            "place_board_dimension_diameter",
            "diameter",
            vec![(20.0, 25.0)],
            circle.to_vec(),
        ),
        (
            "place_board_dimension_center_mark",
            "center_mark",
            vec![(20.0, 25.0)],
            circle.to_vec(),
        ),
        (
            "place_board_dimension_angular",
            "angular",
            vec![(5.0, 0.0), (0.0, 5.0), (3.0, 4.0)],
            vec![format!("target={TRACK},{LINE}"), at("at", 3.0, 4.0)],
        ),
        (
            "place_board_dimension_baseline",
            "baseline",
            listed.to_vec(),
            vec![points(&listed)],
        ),
        (
            "place_board_dimension_datum",
            "datum",
            listed.to_vec(),
            vec![points(&listed)],
        ),
        (
            "place_board_dimension_leader",
            "leader",
            leader.to_vec(),
            vec![points(&leader), format!("target={TARGET}")],
        ),
    ];
    for (tool, kind, clicks, measured) in cases {
        let mut operands = vec![format!("kind={kind}"), "layer=TopCopper".to_string()];
        operands.extend(measured);
        assert_same(
            by_clicks(None, &[tool], &clicks),
            by_command("add_board_dimension", &operands),
            kind,
        );
    }
}
