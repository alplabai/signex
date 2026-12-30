//! #2906 — the Diameter, Center Mark, Angular, Baseline, Datum and Leader
//! tools through the app: their click sequences, what refuses a click,
//! how Esc, a right-click and a double-click finish a listed one, and each
//! placement one undo step.

use std::path::{Path, PathBuf};

use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_dimension::BoardDimension;
use signex_types::pcb_dimension_kind::DimensionKind;
use signex_types::pcb_dimension_value::DimensionValue;
use uuid::Uuid;

use super::tests::{board_of, click, escape, grid_only, hover, live, right_click, undo};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::pcb_tools::BoardPlaceTool;
use crate::app::{Message, Signex};
use crate::pcb_canvas::PcbCanvasMsg;

const TRACK: Uuid = Uuid::from_u128(0x10);
const LINE: Uuid = Uuid::from_u128(0x11);
const CIRCLE: Uuid = Uuid::from_u128(0x12);
const TARGET: Uuid = Uuid::from_u128(0x13);

/// A 1 mm grid; a track along y = 0 from the origin and a drawn line up
/// x = 0 from it; a drawn circle of radius 5 round (20, 20); a track from
/// (30, 30) to (40, 30) for a leader to point at.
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

/// The board open with `kind`'s tool armed, the grid alone holding the
/// clicks.
fn armed(dir: &Path, kind: DimensionKind) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board());
    grid_only(&mut app);
    app.arm_board_tool(BoardPlaceTool::Dimension(kind));
    (app, path)
}

fn placed(app: &Signex, path: &Path) -> Vec<BoardDimension> {
    board_of(app, path).free.dimensions.clone()
}

fn note(app: &Signex) -> Option<String> {
    app.own_board_tool()
        .and_then(|session| session.note.clone())
}

fn clicks_kept(app: &Signex) -> usize {
    app.own_board_tool()
        .map_or(0, |session| session.points.len())
}

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
}

#[test]
fn a_diameter_and_a_centre_mark_take_one_click_on_the_circle() {
    for kind in [DimensionKind::Diameter, DimensionKind::CenterMark] {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = armed(dir.path(), kind);
        let before = live(&app, &path);
        click(&mut app, 60.0, 60.0);
        assert!(placed(&app, &path).is_empty(), "{kind:?}: no circle there");
        assert!(note(&app).is_some(), "{kind:?}: said why");
        hover(&mut app, 20.0, 25.0);
        let ghost = app.board_tool_preview().expect("a preview");
        assert_eq!(ghost.free.dimensions.len(), 1, "{kind:?} on the circle");
        click(&mut app, 20.0, 25.0);
        let dims = placed(&app, &path);
        assert_eq!(dims.len(), 1, "{kind:?}: one click places it");
        let measures = dims[0].measures;
        assert_eq!(
            (dims[0].effective_kind(), measures),
            (Some(kind), Some(CIRCLE))
        );
        assert!(close(dims[0].start, Point::new(20.0, 20.0)));
        undo(&mut app);
        assert_eq!(live(&app, &path), before, "{kind:?}: one undo step");
    }
}

#[test]
fn an_angular_dimension_takes_two_edges_then_the_arc() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = armed(dir.path(), DimensionKind::Angular);
    let before = live(&app, &path);
    click(&mut app, 20.0, 25.0);
    assert_eq!(clicks_kept(&app), 0, "an arc is not straight");
    assert!(note(&app).is_some());
    click(&mut app, 5.0, 0.0);
    assert_eq!(clicks_kept(&app), 1, "the track is the first edge");
    assert_eq!(note(&app), None, "a kept click clears the note");
    click(&mut app, 8.0, 0.0);
    assert_eq!(clicks_kept(&app), 1, "the same edge again is refused");
    assert!(note(&app).is_some());
    click(&mut app, 0.0, 5.0);
    assert_eq!(clicks_kept(&app), 2, "the drawn line is the second");
    hover(&mut app, 3.0, 4.0);
    let ghost = app.board_tool_preview().expect("a preview");
    assert_eq!(
        ghost.free.dimensions.len(),
        1,
        "the arc follows the pointer"
    );
    click(&mut app, 3.0, 4.0);
    let dims = placed(&app, &path);
    assert_eq!(dims.len(), 1);
    let d = &dims[0];
    assert_eq!(d.effective_kind(), Some(DimensionKind::Angular));
    assert_eq!((d.measures, d.measures_2), (Some(TRACK), Some(LINE)));
    assert!(close(d.start, Point::new(5.0, 0.0)) && close(d.end, Point::new(0.0, 5.0)));
    assert!(matches!(d.value(), DimensionValue::Angle(a) if (a - 90.0).abs() < 1e-9));
    assert_eq!(clicks_kept(&app), 0, "the next one starts afresh");
    undo(&mut app);
    assert_eq!(live(&app, &path), before, "one undo step");
}

/// Each refused edge click says why and places nothing.
#[test]
fn an_angular_dimension_says_why_an_edge_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = armed(dir.path(), DimensionKind::Angular);
    let before = live(&app, &path);
    click(&mut app, 20.0, 25.0);
    let not_straight = "Angular: pick two straight edges (tracks or lines)";
    assert_eq!(note(&app).as_deref(), Some(not_straight));
    click(&mut app, 5.0, 0.0);
    click(&mut app, 35.0, 30.0);
    let parallel = "Angular: the two edges are parallel, so there is no angle";
    assert_eq!(note(&app).as_deref(), Some(parallel));
    assert_eq!(clicks_kept(&app), 1, "the first edge stays picked");
    assert_eq!(live(&app, &path), before);
}

#[test]
fn a_baseline_takes_its_points_until_esc() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = armed(dir.path(), DimensionKind::Baseline);
    let before = live(&app, &path);
    click(&mut app, 50.0, 50.0);
    escape(&mut app);
    assert!(
        placed(&app, &path).is_empty(),
        "the base alone measures nothing"
    );
    assert!(app.own_board_tool().is_some(), "Esc dropped the base only");
    for x in [50.0, 54.0, 60.0] {
        click(&mut app, x, 50.0);
    }
    assert!(placed(&app, &path).is_empty(), "clicks add points");
    hover(&mut app, 65.0, 50.0);
    assert_eq!(
        app.board_tool_preview()
            .expect("a preview")
            .free
            .dimensions
            .len(),
        1
    );
    escape(&mut app);
    let dims = placed(&app, &path);
    assert_eq!(dims.len(), 1, "Esc places it");
    assert_eq!(dims[0].effective_kind(), Some(DimensionKind::Baseline));
    assert_eq!(dims[0].value(), DimensionValue::Lengths(vec![4.0, 10.0]));
    assert_eq!(dims[0].measures, None, "free points");
    assert!(app.own_board_tool().is_some(), "the tool stays armed");
    undo(&mut app);
    assert_eq!(live(&app, &path), before, "one undo step");
}

#[test]
fn a_datum_measures_its_features_from_the_first_click_along_x() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = armed(dir.path(), DimensionKind::Datum);
    for (x, y) in [(50.0, 50.0), (53.0, 52.0), (58.0, 49.0)] {
        click(&mut app, x, y);
    }
    right_click(&mut app);
    let dims = placed(&app, &path);
    assert_eq!(dims.len(), 1, "a right-click places it");
    assert_eq!(dims[0].origin, Some(Point::new(50.0, 50.0)));
    assert_eq!(dims[0].axis, None, "X");
    assert_eq!(dims[0].value(), DimensionValue::Lengths(vec![3.0, 8.0]));
}

#[test]
fn a_leader_points_at_the_object_under_its_tip_and_a_double_click_places_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = armed(dir.path(), DimensionKind::Leader);
    let before = live(&app, &path);
    for (x, y) in [(30.0, 30.0), (32.0, 33.0), (36.0, 33.0)] {
        click(&mut app, x, y);
    }
    let double = PcbCanvasMsg::DoubleClicked {
        at: Point::new(36.0, 33.0),
        tolerance_mm: 0.05,
    };
    let _ = app.update(Message::PcbCanvas(double));
    let dims = placed(&app, &path);
    assert_eq!(dims.len(), 1, "the double-click places it");
    let leader = &dims[0];
    assert_eq!(leader.effective_kind(), Some(DimensionKind::Leader));
    assert_eq!(leader.measures, Some(TARGET), "the track under the tip");
    assert_eq!(leader.start, Point::new(30.0, 30.0));
    assert_eq!(leader.points, vec![Point::new(32.0, 33.0)], "one elbow");
    assert_eq!(leader.end, Point::new(36.0, 33.0), "the text's place");
    assert_eq!(leader.text, None, "written in Properties afterwards");
    undo(&mut app);
    assert_eq!(live(&app, &path), before, "one undo step");

    // A tip on bare board points at nothing.
    click(&mut app, 60.0, 60.0);
    click(&mut app, 64.0, 62.0);
    escape(&mut app);
    assert_eq!(placed(&app, &path)[0].measures, None);
}
