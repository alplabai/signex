//! The planning functions on a board alone, with no app: the search step and
//! the pours a route's gloss reads.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use signex_drc::DrcRules;
use signex_engine::pcb::route::{GlossEffort, RouteDraft, RouteGloss};
use signex_types::corner::CornerMode;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::gloss::{GlossInputs, checked_route_gloss};
use super::search_grid_mm;

/// A coarse view grid does not coarsen the walkaround's search.
#[test]
fn the_route_search_step_does_not_grow_with_a_coarse_grid() {
    let on = |grid: f64| {
        let board: PcbBoard = serde_json::from_value(json!({
            "uuid": Uuid::from_u128(1), "setup": {"grid_size": grid}
        }))
        .unwrap();
        search_grid_mm(&board)
    };
    assert_eq!(on(5.08), signex_types::pcb::PCB_GRID_MM);
    assert_eq!(on(0.1), 0.1);
}

/// A footprint holding one round 1 mm top pad at (`x`, `y`) on net A.
fn pad(n: u128, x: f64, y: f64) -> Value {
    json!({
        "uuid": Uuid::from_u128(0x100 + n), "reference": format!("P{n}"), "value": "",
        "footprint_id": "Pad", "layer": "TopCopper", "rotation": 0.0,
        "position": {"x": x, "y": y},
        "pads": [{
            "uuid": Uuid::from_u128(0x200 + n), "number": "1", "pad_type": "smd",
            "shape": "circle", "position": {"x": 0.0, "y": 0.0}, "size": {"x": 1.0, "y": 1.0},
            "drill": null, "layers": ["TopCopper"], "net": {"number": 1, "name": "A"}
        }]
    })
}

fn net_a_track(n: u128, a: (f64, f64), b: (f64, f64)) -> Value {
    json!({"uuid": Uuid::from_u128(n), "start": {"x": a.0, "y": a.1},
           "end": {"x": b.0, "y": b.1}, "width": 0.25, "layer": "TopCopper", "net": 1})
}

/// Net A's pads at (0, 0) and (5, 5) on a board with a chamfered corner,
/// the edge x - y = 6.5 from (4.5, -2) to (9, 2.5). A net A pour strip
/// runs along it, 1.2 mm deep, so it reaches the corner at (5, 0), 1.06 mm
/// from the edge, but not the diagonal from pad to pad, 4.6 mm from it. A
/// stub inside the strip touches no track of the route.
fn chamfered_strip_board() -> PcbBoard {
    serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2},
        "nets": [{"number": 1, "name": "A"}],
        "outline": [{"x": -3.0, "y": -2.0}, {"x": 4.5, "y": -2.0},
                    {"x": 9.0, "y": 2.5}, {"x": 9.0, "y": 9.0},
                    {"x": -3.0, "y": 9.0}],
        "footprints": [pad(1, 0.0, 0.0), pad(2, 5.0, 5.0)],
        "segments": [net_a_track(20, (7.3, 1.5), (7.7, 1.9))],
        "zones": [{"uuid": Uuid::from_u128(40), "net": 1, "net_name": "A",
                   "layer": "TopCopper", "fill_type": "pour",
                   "outline": [{"x": 4.5, "y": -2.0}, {"x": 9.0, "y": 2.5},
                               {"x": 8.15, "y": 3.35}, {"x": 3.65, "y": -1.15}]}]
    }))
    .expect("a board")
}

/// #4382: route gloss reads the pours as the board fills them. The bend
/// from pad 1 right to (5, 0) and up to pad 2 is cut into one diagonal.
/// With no edge rule the strip joins the stub to the corner before the
/// gloss and not after, so the islands differ and the gloss is refused.
/// With a 1.5 mm edge rule the strip fills to nothing, the stub is loose
/// before and after, and the gloss lands.
#[test]
fn route_gloss_reads_the_pours_with_the_rules_edge_gap() {
    let board = chamfered_strip_board();
    let draft = RouteDraft {
        tracks: vec![
            serde_json::from_value(net_a_track(100, (0.0, 0.0), (5.0, 0.0))).unwrap(),
            serde_json::from_value(net_a_track(101, (5.0, 0.0), (5.0, 5.0))).unwrap(),
        ],
        ..Default::default()
    };
    let glossed = |rules: &DrcRules| {
        let laid = BTreeMap::new();
        let inputs = GlossInputs {
            board: &board,
            rules,
            classes: &[],
            efforts: RouteGloss {
                route: GlossEffort::Weak,
                pushed: GlossEffort::Off,
            },
            frozen: CornerMode::Angle45End,
            laid: &laid,
            pinned: Vec::new(),
        };
        checked_route_gloss(&inputs, &draft)
    };
    let plain = DrcRules::for_board(&board, &[]).unwrap();
    assert!(
        glossed(&plain).is_none(),
        "no edge rule: the gloss would cut the stub off the strip"
    );
    let rule = signex_drc::UserRule {
        name: "edge".into(),
        severity: signex_types::violation::Severity::Error,
        message: None,
        nets: signex_drc::NetScope::Board,
        layers: None,
        pair: None,
        limits: vec![signex_drc::Limit::MinEdgeClearance(1_500_000)],
    };
    let ruled = DrcRules::for_board(&board, &[])
        .unwrap()
        .with_user_rules(&board, &[], vec![rule]);
    assert!(
        glossed(&ruled).is_some(),
        "1.5 mm from the edge takes the strip: the stub is loose either way"
    );
}
