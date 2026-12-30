//! #4240: the vias at a routed track's ends. A route of a given net that
//! starts on a pad off its layer starts with a via there, from the command
//! and from the Track tool alike; a route that ends where a via of its net
//! already reaches its layer adds none, and a via of another net, or one
//! that stops short of the route's layer, does not count.

use std::path::Path;

use serde_json::{Value, json};
use signex_types::pcb::Point;
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use uuid::Uuid;

use super::route_order_tests::{answered, around_board, document, headless, open, point, track};
use super::tests::{board_of, click, run};
use crate::app::{Message, PcbMsg, PcbViewMsg, Signex};

/// A via at (`x`, `y`) on `net`, through the board or of `kind` over
/// `layers`.
fn via(n: u128, x: f64, y: f64, net: u32, kind: &str, layers: [&str; 2]) -> Value {
    json!({
        "uuid": Uuid::from_u128(0x300 + n), "position": {"x": x, "y": y},
        "diameter": 0.8, "drill": 0.4, "layers": layers, "net": net, "via_type": kind
    })
}

/// [`around_board`] (net A's top-only pads P1 at (0, 0) and P2 at
/// (10, 0)) with `vias`.
fn board_with(vias: Vec<Value>) -> Value {
    let mut board = around_board(Vec::new(), Vec::new());
    board["vias"] = json!(vias);
    board
}

/// The vias of the board: where, and on which net.
fn vias(app: &Signex, path: &Path) -> Vec<(Point, u32)> {
    let board = board_of(app, path);
    board.vias.iter().map(|v| (v.position, v.net)).collect()
}

/// `command` from (`a`) to (`b`) on the bottom layer, net A given.
fn route_on_bottom(app: &mut Signex, path: &Path, command: &str, a: (f64, f64), b: (f64, f64)) {
    let operands = vec![
        document(path),
        point(app, path, "start", a.0, a.1),
        point(app, path, "end", b.0, b.1),
        "layer=BottomCopper".into(),
        "net=A".into(),
    ];
    let _ = answered(headless(app, command, &operands));
}

#[test]
fn a_route_with_a_given_net_starts_with_a_via_on_a_pad_off_its_layer() {
    for command in [
        "place_board_route",
        "place_board_track",
        "place_board_quick_route",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = open(dir.path(), board_with(Vec::new()));
        route_on_bottom(&mut app, &path, command, (0.0, 0.0), (5.0, 0.0));
        assert_eq!(
            vias(&app, &path),
            [(Point::new(0.0, 0.0), 1)],
            "{command}: one via at the start, on net A"
        );
        let board = board_of(&app, &path);
        assert!(
            board.segments.iter().all(|s| s.layer == "BottomCopper"),
            "{command}: the route runs on the bottom"
        );
    }
}

/// The Track tool with net A set in its form, on the bottom layer, from
/// P1: the run starts with a via, as the command's does.
#[test]
fn the_track_tool_with_a_net_set_starts_with_a_via_on_a_pad_off_its_layer() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), board_with(Vec::new()));
    run(&mut app, "place_board_track");
    app.interaction_state.pcb_tool_defaults.track_net = Some(1);
    let bottom = PcbLayer::Copper(CopperLayer::Bottom);
    let _ = app.update(Message::Pcb(PcbMsg::View(PcbViewMsg::ActiveLayerPicked(
        bottom,
    ))));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 5.0, 0.0);
    assert_eq!(vias(&app, &path), [(Point::new(0.0, 0.0), 1)]);
    let board = board_of(&app, &path);
    assert!(
        board
            .segments
            .iter()
            .all(|s| s.layer == "BottomCopper" && s.net == 1)
    );
}

#[test]
fn a_route_ending_on_a_via_of_its_net_that_reaches_its_layer_adds_none() {
    let dir = tempfile::tempdir().unwrap();
    let through = via(1, 10.0, 0.0, 1, "through", ["TopCopper", "BottomCopper"]);
    let (mut app, path) = open(dir.path(), board_with(vec![through]));
    route_on_bottom(
        &mut app,
        &path,
        "place_board_track",
        (5.0, 0.0),
        (10.0, 0.0),
    );
    assert_eq!(
        vias(&app, &path),
        [(Point::new(10.0, 0.0), 1)],
        "no second via"
    );
}

#[test]
fn a_via_of_another_net_or_short_of_the_layer_does_not_suppress_the_end_via() {
    let other_net = via(2, 10.0, 0.0, 2, "through", ["TopCopper", "BottomCopper"]);
    let short = via(3, 10.0, 0.0, 1, "blind", ["TopCopper", "Inner1Copper"]);
    for existing in [other_net, short] {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = open(dir.path(), board_with(vec![existing.clone()]));
        route_on_bottom(
            &mut app,
            &path,
            "place_board_track",
            (5.0, 0.0),
            (10.0, 0.0),
        );
        let placed = vias(&app, &path);
        assert_eq!(placed.len(), 2, "{existing}: {placed:?}");
        assert!(
            placed.contains(&(Point::new(10.0, 0.0), 1)),
            "{existing}: {placed:?}"
        );
    }
}

/// #4240 review: a net-A blind via from Inner1 to Bottom under P2, a Top
/// pad, reaches the route's layer but not the pad: the route on Bottom
/// still ends with its own via, so the pad is connected.
#[test]
fn a_via_of_the_net_that_does_not_reach_the_pad_does_not_suppress_the_end_via() {
    let under = via(4, 10.0, 0.0, 1, "blind", ["Inner1Copper", "BottomCopper"]);
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), board_with(vec![under]));
    route_on_bottom(
        &mut app,
        &path,
        "place_board_track",
        (5.0, 0.0),
        (10.0, 0.0),
    );
    let placed = vias(&app, &path);
    assert_eq!(placed.len(), 2, "{placed:?}");
}

/// #4240 review: a net-A route given on Bottom and started on a Top track
/// of net A (not a pad) starts with a via there too.
#[test]
fn a_given_net_route_started_on_its_track_off_the_layer_starts_with_a_via() {
    let stub = track(21, (20.0, 0.0), (25.0, 0.0), 1);
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), around_board(Vec::new(), vec![stub]));
    route_on_bottom(
        &mut app,
        &path,
        "place_board_track",
        (22.0, 0.0),
        (22.0, 5.0),
    );
    assert_eq!(vias(&app, &path), [(Point::new(22.0, 0.0), 1)]);
}
