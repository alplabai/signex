//! #2722 through `Signex::update`: of overlapping objects of one kind, the
//! hover, a click and a drag all take the one on the active layer, and
//! picking another active layer turns the order round.

use std::path::{Path, PathBuf};

use pcb_geom::{ClickMode, ItemRef};
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use uuid::Uuid;

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, PcbMsg, PcbViewMsg, Signex};
use crate::pcb_canvas::{PcbCanvasMsg, SnapScope};

/// The lower id sits on the bottom, so the old id-only tie-break picked it.
const BOTTOM_PART: Uuid = Uuid::from_u128(0x10);
const TOP_PART: Uuid = Uuid::from_u128(0x20);
const BOTTOM_TRACK: Uuid = Uuid::from_u128(0x30);
const TOP_TRACK: Uuid = Uuid::from_u128(0x40);

/// Two parts at (10, 10), one per side, their bodies crossing at the
/// origin with no pad there; two tracks crossing at (30, 10).
fn board() -> PcbBoard {
    let pad = |n: u128, x: f64, y: f64, layer: &str| {
        serde_json::json!({
            "uuid": Uuid::from_u128(n), "number": n.to_string(),
            "pad_type": "smd", "shape": "rect", "position": {"x": x, "y": y},
            "size": {"x": 1.0, "y": 1.0}, "drill": null, "layers": [layer]
        })
    };
    let part = |id: Uuid, layer: &str, pads: [serde_json::Value; 2]| {
        serde_json::json!({
            "uuid": id, "reference": id.as_u128().to_string(),
            "position": {"x": 10.0, "y": 10.0}, "layer": layer, "pads": pads
        })
    };
    let track = |id: Uuid, layer: &str, start: [f64; 2], end: [f64; 2]| {
        serde_json::json!({
            "uuid": id, "start": {"x": start[0], "y": start[1]},
            "end": {"x": end[0], "y": end[1]}, "width": 0.25, "layer": layer, "net": 0
        })
    };
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "footprints": [
            part(TOP_PART, "TopCopper", [
                pad(0x21, -1.0, 0.0, "TopCopper"), pad(0x22, 1.0, 0.0, "TopCopper"),
            ]),
            part(BOTTOM_PART, "BottomCopper", [
                pad(0x11, 0.0, -1.0, "BottomCopper"), pad(0x12, 0.0, 1.0, "BottomCopper"),
            ]),
        ],
        "segments": [
            track(TOP_TRACK, "TopCopper", [28.0, 10.0], [32.0, 10.0]),
            track(BOTTOM_TRACK, "BottomCopper", [30.0, 8.0], [30.0, 12.0]),
        ]
    }))
    .unwrap()
}

fn app_with_board(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.ui_state.pcb_snap.to_grids = false;
    app.ui_state.pcb_snap.scope = SnapScope::Off;
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board());
    (app, path)
}

fn activate(app: &mut Signex, layer: CopperLayer) {
    let picked = PcbViewMsg::ActiveLayerPicked(PcbLayer::Copper(layer));
    let _ = app.update(Message::Pcb(PcbMsg::View(picked)));
}

fn hover(app: &mut Signex, x: f64, y: f64) -> Option<ItemRef> {
    let _ = app.update(Message::PcbCanvas(PcbCanvasMsg::PointerMoved {
        at: Point::new(x, y),
        zoom_pct: 100.0,
        tolerance_mm: 0.05,
    }));
    app.interaction_state.pcb_selection.hover()
}

fn click(app: &mut Signex, x: f64, y: f64) -> Vec<ItemRef> {
    let _ = app.update(Message::PcbCanvas(PcbCanvasMsg::Clicked {
        at: Point::new(x, y),
        tolerance_mm: 0.05,
        mode: ClickMode::Replace,
    }));
    let selection = app.interaction_state.pcb_selection.selection();
    selection.items().collect()
}

fn drag(app: &mut Signex, from: Point, to: Point) {
    let _ = app.update(Message::PcbCanvas(PcbCanvasMsg::FootprintDragged {
        from,
        to,
        tolerance_mm: 0.05,
        leaves_tracks: false,
    }));
    let _ = app.update(Message::PcbCanvas(PcbCanvasMsg::FootprintDropped {
        from,
        to,
    }));
}

fn part_at(app: &Signex, path: &Path, id: Uuid) -> Point {
    let board = app.document_state.pcb_board(path).expect("board");
    let part = board.footprints.iter().find(|f| f.uuid == id).unwrap();
    part.position
}

#[test]
fn hover_click_and_drag_take_the_part_on_the_active_side() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let top = ItemRef::Footprint(TOP_PART);
    let bottom = ItemRef::Footprint(BOTTOM_PART);
    assert_eq!(hover(&mut app, 10.0, 10.0), Some(top));
    assert_eq!(click(&mut app, 10.0, 10.0), [top]);

    activate(&mut app, CopperLayer::Bottom);
    assert_eq!(hover(&mut app, 10.0, 10.0), Some(bottom));
    assert_eq!(click(&mut app, 10.0, 10.0), [bottom]);

    // A press on nothing selected first: the drag takes the part a click
    // there picks, and leaves the other side's part where it is.
    click(&mut app, 50.0, 50.0);
    drag(&mut app, Point::new(10.0, 10.0), Point::new(14.0, 10.0));
    assert_eq!(part_at(&app, &path, BOTTOM_PART), Point::new(14.0, 10.0));
    assert_eq!(part_at(&app, &path, TOP_PART), Point::new(10.0, 10.0));
}

#[test]
fn crossing_tracks_pick_the_one_on_the_active_layer() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let top = ItemRef::Track(TOP_TRACK);
    let bottom = ItemRef::Track(BOTTOM_TRACK);
    assert_eq!(hover(&mut app, 30.0, 10.0), Some(top));
    assert_eq!(click(&mut app, 30.0, 10.0), [top]);

    activate(&mut app, CopperLayer::Bottom);
    assert_eq!(hover(&mut app, 30.0, 10.0), Some(bottom));
    assert_eq!(click(&mut app, 30.0, 10.0), [bottom]);

    click(&mut app, 50.0, 50.0);
    drag(&mut app, Point::new(30.0, 10.0), Point::new(30.0, 15.0));
    let board = app.document_state.pcb_board(&path).expect("board");
    let moved = |id: Uuid| board.segments.iter().find(|s| s.uuid == id).unwrap().start;
    assert_eq!(moved(BOTTOM_TRACK), Point::new(30.0, 13.0));
    assert_eq!(moved(TOP_TRACK), Point::new(28.0, 10.0));
}
