//! Gloss while routing (#3498): what a landing route's gloss cuts, and
//! every case where the unglossed draft lands instead.

use std::collections::{BTreeMap, BTreeSet};

use pcb_geom::CopperItem;
use signex_drc::DrcRules;
use signex_types::corner::CornerMode;
use signex_types::pcb::{PcbBoard, Segment};
use uuid::Uuid;

use super::tests::{A, board, pad, track};
use super::*;
use crate::pcb::BoardEngine;
use crate::pcb::items::BoardItemId;

fn seg(n: u128, a: (f64, f64), b: (f64, f64), net: u32) -> Segment {
    serde_json::from_value(track(n, a, b, net)).unwrap()
}

/// The board's track `n`, when it has one.
fn track_of(board: &PcbBoard, n: u128) -> Option<&Segment> {
    let id = Uuid::from_u128(n);
    board.segments.iter().find(|s| s.uuid == id)
}

/// Glossing `draft` on `board` with `efforts`, the corner rule 45° end,
/// fully checked, with no edge clearance written.
fn glossed(
    board: &PcbBoard,
    draft: &RouteDraft,
    efforts: RouteGloss,
    excluded: &BTreeSet<u32>,
) -> Option<RouteDraft> {
    glossed_with_edge(board, draft, efforts, excluded, &|_, _| 0)
}

/// [`glossed`] with `edge(net, layers)` the edge clearance each track keeps.
fn glossed_with_edge(
    board: &PcbBoard,
    draft: &RouteDraft,
    efforts: RouteGloss,
    excluded: &BTreeSet<u32>,
    edge: &dyn Fn(u32, u32) -> i64,
) -> Option<RouteDraft> {
    let rules = DrcRules::for_board(board, &[]).unwrap();
    let clearance = |a: &CopperItem, b: &CopperItem| rules.clearance_between(a, b);
    let gap = |a: u32, b: u32| rules.net_pair_clearance(a, b);
    let laid = BTreeMap::new();
    let ask = GlossAsk {
        efforts,
        frozen: CornerMode::Angle45End,
        laid: &laid,
        pinned: Vec::new(),
        net_gap: &gap,
        edge,
        widest_edge: 0,
        classes: &[],
        excluded,
    };
    checked_gloss(board, draft, &ask, &clearance, rules.widest_clearance())
}

fn route_weak() -> RouteGloss {
    RouteGloss {
        route: GlossEffort::Weak,
        pushed: GlossEffort::Off,
    }
}

fn pushed(effort: GlossEffort) -> RouteGloss {
    RouteGloss {
        route: GlossEffort::Off,
        pushed: effort,
    }
}

fn none() -> BTreeSet<u32> {
    BTreeSet::new()
}

/// Pads 1 (0, 0) and 2 (5, 5) of net A, joined by the old run round the
/// left and the top.
fn old_loop_board() -> PcbBoard {
    board(
        vec![pad(1, 0.0, 0.0, A), pad(2, 5.0, 5.0, A)],
        vec![
            track(11, (0.0, 0.0), (0.0, 8.0), 1),
            track(12, (0.0, 8.0), (5.0, 8.0), 1),
            track(13, (5.0, 8.0), (5.0, 5.0), 1),
        ],
    )
}

/// The new route from pad 1 right, then up to pad 2.
fn bent() -> RouteDraft {
    RouteDraft {
        tracks: vec![
            seg(100, (0.0, 0.0), (5.0, 0.0), 1),
            seg(101, (5.0, 0.0), (5.0, 5.0), 1),
        ],
        ..RouteDraft::default()
    }
}

/// Review A: loop removal reads the glossed route. Weak cuts the bend into
/// one 45° track, and the old run is still taken off against it.
#[test]
fn gloss_then_loop_removal_judges_the_glossed_route() {
    let board = old_loop_board();
    let landing = glossed(&board, &bent(), route_weak(), &none()).expect("one cut");
    assert_eq!(landing.tracks.len(), 1, "fewer tracks than the drawn route");
    let kept = &landing.tracks[0];
    let diagonal = (Point::new(0.0, 0.0), Point::new(5.0, 5.0));
    assert_eq!((kept.start, kept.end), diagonal);
    let options = LoopRemoval {
        remove: true,
        with_vias: false,
        net_antennas: true,
    };
    let removed = loop_removal(&board, &landing, &[1], options);
    let old: Vec<BoardItemId> = [11, 12, 13]
        .map(|n| BoardItemId::Segment(Uuid::from_u128(n)))
        .to_vec();
    assert_eq!(removed, old);
}

/// M1: a draft with a leg laid through obstacles is never glossed.
#[test]
fn a_mixed_mode_draft_with_ignore_obstacles_is_not_glossed() {
    let board = old_loop_board();
    let draft = RouteDraft {
        through_obstacles: true,
        ..bent()
    };
    assert!(glossed(&board, &draft, route_weak(), &none()).is_none());
}

/// B1: a net-A branch added at the bent corner after the gloss was drawn
/// pins it: the gloss made on the board as it is now cuts nothing, so no
/// stale gloss can land.
#[test]
fn a_same_net_branch_added_at_a_glossed_corner_mid_route_lands_no_stale_gloss() {
    let board = old_loop_board();
    assert!(glossed(&board, &bent(), route_weak(), &none()).is_some());
    let mut branched = board.clone();
    branched.segments.push(seg(20, (5.0, 0.0), (9.0, 0.0), 1));
    assert!(glossed(&branched, &bent(), route_weak(), &none()).is_none());
}

/// B1: the drawn draft stays unglossed; a second leg added to it through
/// the first leg's corner area is still routed on it, and a forced
/// fallback lands that draft as before.
#[test]
fn leg_two_routes_through_leg_ones_corner_area_then_a_forced_fallback_lands() {
    let board = old_loop_board();
    let mut draft = bent();
    assert!(glossed(&board, &draft, route_weak(), &none()).is_some());
    draft.add(RoutedLeg {
        tracks: vec![seg(102, (5.0, 5.0), (3.0, 3.0), 1)],
        through_obstacles: true,
        ..RoutedLeg::default()
    });
    assert_eq!(draft.tracks.len(), 3, "the draft is not glossed");
    assert!(glossed(&board, &draft, route_weak(), &none()).is_none());
    let mut engine = BoardEngine::new(board.clone(), 1);
    let landed = engine.execute_batch(draft.commands());
    assert!(landed.is_ok(), "the unglossed draft lands");
    assert_eq!(engine.board().segments.len(), board.segments.len() + 3);
}

/// Net B's run pushed into a V (a longer way round): pushed gloss cuts the
/// V back to a straight track no shorter than before the route.
fn pushed_board() -> (PcbBoard, RouteDraft) {
    let board = board(
        Vec::new(),
        vec![
            track(20, (20.0, 0.0), (25.0, 0.0), 2),
            track(21, (25.0, 0.0), (30.0, 0.0), 2),
        ],
    );
    let draft = RouteDraft {
        tracks: vec![seg(100, (0.0, 10.0), (5.0, 10.0), 1)],
        shoved: vec![
            seg(20, (20.0, 0.0), (25.0, 5.0), 2),
            seg(21, (25.0, 5.0), (30.0, 0.0), 2),
        ],
        shoved_from: vec![
            seg(20, (20.0, 0.0), (25.0, 0.0), 2),
            seg(21, (25.0, 0.0), (30.0, 0.0), 2),
        ],
        ..RouteDraft::default()
    };
    (board, draft)
}

/// B2: the glossed pushed run lands with ONE removal, no phantom track,
/// and one undo gives the board back exactly.
#[test]
fn shove_gloss_pushed_route_near_the_merged_one_one_delete_no_phantom_exact_undo() {
    let (board, draft) = pushed_board();
    let landing =
        glossed(&board, &draft, pushed(GlossEffort::Weak), &none()).expect("the V is cut");
    assert_eq!(landing.glossed_away, [Uuid::from_u128(21)]);
    let applied = landing.applied_to(&board);
    assert!(track_of(&applied, 21).is_none(), "no phantom track");
    let commands = landing.commands();
    let deletes = commands
        .iter()
        .filter(|c| matches!(c, BoardCommand::DeleteItems { .. }))
        .count();
    assert_eq!(deletes, 1);
    let before = serde_json::to_string(&board).unwrap();
    let mut engine = BoardEngine::new(board, 1);
    engine.execute_batch(commands).expect("it lands");
    let landed = engine.board();
    assert_eq!(
        track_of(landed, 20).map(|s| (s.start, s.end)),
        Some((Point::new(20.0, 0.0), Point::new(30.0, 0.0)))
    );
    assert!(track_of(landed, 21).is_none());
    engine.undo().unwrap();
    assert_eq!(serde_json::to_string(engine.board()).unwrap(), before);
}

/// C: pushed gloss never leaves a pushed net or chain shorter than before
/// the route. A run pushed with no detour (a bend it already had) cannot be
/// cut shorter.
#[test]
fn pushed_gloss_never_shortens_a_pushed_net_or_chain() {
    let (board, mut draft) = pushed_board();
    let bend = [
        seg(20, (20.0, 0.0), (25.0, 0.0), 2),
        seg(21, (25.0, 0.0), (25.0, 5.0), 2),
    ];
    let board = PcbBoard {
        segments: bend.to_vec(),
        ..board
    };
    draft.shoved = bend.to_vec();
    draft.shoved_from = bend.to_vec();
    assert!(glossed(&board, &draft, pushed(GlossEffort::Strong), &none()).is_none());
}

/// C, per chain: net B's run X is pushed longer (a V its via keeps), its
/// run Y is pushed unchanged and would be cut shorter. The net as a whole
/// would still be longer than before, but chain Y would not: no gloss.
#[test]
fn pushed_gloss_is_judged_per_chain_not_only_per_net() {
    let x_was = [
        seg(20, (20.0, 0.0), (25.0, 0.0), 2),
        seg(21, (25.0, 0.0), (30.0, 0.0), 2),
    ];
    let y = [
        seg(22, (40.0, 0.0), (45.0, 0.0), 2),
        seg(23, (45.0, 0.0), (45.0, 5.0), 2),
    ];
    let mut board = board(Vec::new(), Vec::new());
    board.segments = x_was.iter().chain(&y).cloned().collect();
    let mut via = crate::pcb::draw::new_via(&board, Uuid::from_u128(90), Point::new(25.0, 5.0));
    via.net = 2;
    board.vias.push(via);
    let x_now = [
        seg(20, (20.0, 0.0), (25.0, 5.0), 2),
        seg(21, (25.0, 5.0), (30.0, 0.0), 2),
    ];
    let draft = RouteDraft {
        tracks: vec![seg(100, (0.0, 10.0), (5.0, 10.0), 1)],
        shoved: x_now.iter().chain(&y).cloned().collect(),
        shoved_from: x_was.iter().chain(&y).cloned().collect(),
        ..RouteDraft::default()
    };
    assert!(glossed(&board, &draft, pushed(GlossEffort::Weak), &none()).is_none());
}

/// M6: an excluded pushed net (a pair's, a length group's) is never glossed,
/// nor a locked pushed track.
#[test]
fn an_excluded_or_locked_pushed_track_is_not_glossed() {
    let (board, draft) = pushed_board();
    let pair = BTreeSet::from([2]);
    assert!(glossed(&board, &draft, pushed(GlossEffort::Weak), &pair).is_none());
    let mut locked = draft.clone();
    locked.shoved[0].locked = true;
    assert!(glossed(&board, &locked, pushed(GlossEffort::Weak), &none()).is_none());
}

/// Only the route's tracks and the tracks it pushed: a bent net-B run the
/// route never pushed stays as it is.
#[test]
fn a_track_the_route_did_not_push_is_never_moved() {
    let mut board = old_loop_board();
    board.segments.push(seg(30, (20.0, 0.0), (25.0, 0.0), 2));
    board.segments.push(seg(31, (25.0, 0.0), (25.0, 5.0), 2));
    let efforts = RouteGloss {
        route: GlossEffort::Strong,
        pushed: GlossEffort::Strong,
    };
    let landing = glossed(&board, &bent(), efforts, &none()).expect("the route is cut");
    let applied = landing.applied_to(&board);
    for n in [30, 31] {
        assert_eq!(track_of(&board, n), track_of(&applied, n));
    }
}

/// m5: a route that still crosses another net after its gloss (Quick Route
/// lays through) lands unglossed: the glossed draft does not fit.
#[test]
fn a_quick_route_crossing_lands_unglossed() {
    let mut board = old_loop_board();
    board.segments.push(seg(40, (8.0, 4.0), (8.0, 6.0), 2));
    let draft = RouteDraft {
        tracks: vec![
            seg(100, (0.0, 0.0), (5.0, 0.0), 1),
            seg(101, (5.0, 0.0), (5.0, 5.0), 1),
            seg(102, (5.0, 5.0), (10.0, 5.0), 1),
        ],
        ..RouteDraft::default()
    };
    assert!(glossed(&board, &draft, route_weak(), &none()).is_none());
}

/// The gloss and the loop removal of a route on a 5 000 via net, in a
/// release build, stay within the land budget; the per-click step (the
/// checked gloss alone) within its own. Run with `cargo test --release -p
/// signex-engine -- --ignored gloss_click_and_land_within_budget`.
#[test]
#[ignore = "timing: run in release"]
fn gloss_click_and_land_within_budget() {
    let board = via_net_board(false);
    let start = std::time::Instant::now();
    let landing = glossed(&board, &bent(), route_weak(), &none()).expect("one cut");
    let click = start.elapsed();
    let options = LoopRemoval {
        remove: true,
        with_vias: false,
        net_antennas: true,
    };
    let removed = loop_removal(&board, &landing, &[1], options);
    let land = start.elapsed();
    assert_eq!(removed.len(), 3);
    assert!(click.as_millis() < 30, "per click {click:?}");
    assert!(land.as_millis() < 50, "land {land:?}");
}

/// The old loop board with 5 000 net A vias on a 2 mm grid from (20, 20),
/// under a filled net A pour when `pour`.
fn via_net_board(pour: bool) -> PcbBoard {
    let mut board = old_loop_board();
    let template = crate::pcb::draw::new_via(&board, Uuid::from_u128(1), Point::new(0.0, 0.0));
    for k in 0..5_000u128 {
        let (col, row) = ((k % 100) as f64, (k / 100) as f64);
        board.vias.push(signex_types::pcb::Via {
            uuid: Uuid::from_u128(0x10_000 + k),
            position: Point::new(20.0 + 2.0 * col, 20.0 + 2.0 * row),
            net: 1,
            ..template.clone()
        });
    }
    if pour {
        let zone: signex_types::pcb::Zone = serde_json::from_value(serde_json::json!({
            "uuid": Uuid::from_u128(40), "net": 1, "layer": "TopCopper", "fill_type": "pour",
            "outline": [{"x": 18.0, "y": 18.0}, {"x": 220.0, "y": 18.0},
                        {"x": 220.0, "y": 120.0}, {"x": 18.0, "y": 120.0}],
        }))
        .unwrap();
        board.zones.push(zone);
    }
    board
}

/// Review perf: the route's net has a filled pour on the 5 000 via board.
/// A click (the checked gloss: gloss, `draft_fits`, `islands_match` with
/// the pour filled again) and the land (the checked gloss again and loop
/// removal) stay within budget. Run with `cargo test --release -p
/// signex-engine -- --ignored gloss_with_a_poured_route_net_within_budget
/// --nocapture`.
#[test]
#[ignore = "timing: run in release"]
fn gloss_with_a_poured_route_net_within_budget() {
    let board = via_net_board(true);
    let start = std::time::Instant::now();
    assert!(glossed(&board, &bent(), route_weak(), &none()).is_some());
    let click = start.elapsed();
    let start = std::time::Instant::now();
    let landing = glossed(&board, &bent(), route_weak(), &none()).expect("one cut");
    let options = LoopRemoval {
        remove: true,
        with_vias: false,
        net_antennas: true,
    };
    let removed = loop_removal(&board, &landing, &[1], options);
    let land = start.elapsed();
    eprintln!(
        "gloss with a poured route net: click {} ms, land {} ms",
        click.as_millis(),
        land.as_millis()
    );
    assert_eq!(removed.len(), 3);
    assert!(click.as_millis() < 30, "per click {click:?}");
    assert!(land.as_millis() < 50, "land {land:?}");
}

/// Review MJ1: each glossed track keeps its own net's edge clearance. Net
/// B's pushed V glossed straight runs 0.475 mm from the board edge: with a
/// 1 mm edge rule for net B it stays a V; with no rule, or a rule for the
/// bottom layer only (the V is on top), it is glossed.
#[test]
fn a_pushed_chord_keeps_its_own_nets_edge_clearance() {
    let (mut board, draft) = pushed_board();
    let corners = [(-5.0, -0.6), (40.0, -0.6), (40.0, 20.0), (-5.0, 20.0)];
    board.outline = corners.map(|(x, y)| Point::new(x, y)).to_vec();
    let bottom = 1 << pcb_geom::layer_bit(signex_types::pcb_layer::CopperLayer::Bottom);
    let effort = pushed(GlossEffort::Weak);
    let net_b = |net: u32, _: u32| -> i64 { if net == 2 { 1_000_000 } else { 0 } };
    assert!(glossed_with_edge(&board, &draft, effort, &none(), &net_b).is_none());
    assert!(glossed(&board, &draft, effort, &none()).is_some());
    let bottom_only = |net: u32, layers: u32| -> i64 {
        if net == 2 && layers == bottom {
            1_000_000
        } else {
            0
        }
    };
    assert!(glossed_with_edge(&board, &draft, effort, &none(), &bottom_only).is_some());
}

/// [`pushed_board`] with a through slot (a part's cutout) just below net
/// B's V: glossed straight, the chord runs 0.475 mm from the slot's edge.
fn slotted_pushed_board() -> (PcbBoard, RouteDraft) {
    let (mut board, draft) = pushed_board();
    let part = serde_json::json!({
        "uuid": Uuid::from_u128(0x900), "reference": "S1", "value": "",
        "footprint_id": "Slot", "layer": "TopCopper", "rotation": 0.0,
        "position": {"x": 0.0, "y": 0.0},
        "pads": [],
        "cutouts": [{
            "uuid": Uuid::from_u128(0x901), "through": true,
            "boundary": [{"x": 22.0, "y": -1.5}, {"x": 28.0, "y": -1.5},
                         {"x": 28.0, "y": -0.6}, {"x": 22.0, "y": -0.6}]
        }]
    });
    board.footprints.push(serde_json::from_value(part).unwrap());
    (board, draft)
}

/// Review MJ1 near a slot: net B's chord across the slot's edge region is
/// refused under a 1 mm edge rule for net B (the route's net has none),
/// and glossed with no rule.
#[test]
fn a_pushed_chord_near_a_slot_keeps_its_nets_edge_clearance() {
    let (board, draft) = slotted_pushed_board();
    assert_eq!(board.cutouts().len(), 1, "the slot is a board cutout");
    let effort = pushed(GlossEffort::Weak);
    let net_b = |net: u32, _: u32| -> i64 { if net == 2 { 1_000_000 } else { 0 } };
    assert!(glossed_with_edge(&board, &draft, effort, &none(), &net_b).is_none());
    assert!(glossed(&board, &draft, effort, &none()).is_some());
}

/// A written MinEdgeClearance rule on `board`: `nets`, on `layers`, 1 mm.
fn edge_rule(board: &PcbBoard, nets: signex_drc::NetScope, layers: Option<u32>) -> DrcRules {
    edge_rule_nm(board, nets, layers, 1_000_000)
}

/// A written MinEdgeClearance rule on `board`: `nets`, on `layers`, `nm`.
fn edge_rule_nm(
    board: &PcbBoard,
    nets: signex_drc::NetScope,
    layers: Option<u32>,
    nm: i64,
) -> DrcRules {
    let rule = signex_drc::UserRule {
        name: "edge".into(),
        severity: signex_types::violation::Severity::Error,
        message: None,
        nets,
        layers,
        pair: None,
        limits: vec![signex_drc::Limit::MinEdgeClearance(nm)],
    };
    DrcRules::for_board(board, &[])
        .unwrap()
        .with_user_rules(board, &[], vec![rule])
}

/// Gloss `draft` with every rule, the edge clearance too, from `rules`, as
/// the app passes them.
fn glossed_under(
    board: &PcbBoard,
    draft: &RouteDraft,
    efforts: RouteGloss,
    rules: &DrcRules,
) -> Option<RouteDraft> {
    let clearance = |a: &CopperItem, b: &CopperItem| rules.clearance_between(a, b);
    let gap = |a: u32, b: u32| rules.net_pair_clearance(a, b);
    let edge = |net: u32, layers: u32| rules.edge_clearance(net, layers);
    let laid = BTreeMap::new();
    let none = none();
    let ask = GlossAsk {
        efforts,
        frozen: CornerMode::Angle45End,
        laid: &laid,
        pinned: Vec::new(),
        net_gap: &gap,
        edge: &edge,
        widest_edge: rules.widest_edge_clearance(),
        classes: &[],
        excluded: &none,
    };
    checked_gloss(board, draft, &ask, &clearance, rules.widest_clearance())
}

/// Review: the edge rule comes from the board's written rules, end to end:
/// a 1 mm rule for net B refuses B's chord by the slot; the same rule for
/// net A only, or for net B on the bottom layer only (B is on top), lets
/// it gloss.
#[test]
fn a_written_edge_rule_for_the_pushed_net_refuses_its_chord_by_the_slot() {
    use signex_drc::NetScope;
    let (board, draft) = slotted_pushed_board();
    let effort = pushed(GlossEffort::Weak);
    let net_b = edge_rule(&board, NetScope::Net("B".into()), None);
    assert!(glossed_under(&board, &draft, effort, &net_b).is_none());
    let net_a = edge_rule(&board, NetScope::Net("A".into()), None);
    assert!(glossed_under(&board, &draft, effort, &net_a).is_some());
    let bottom = 1 << pcb_geom::layer_bit(signex_types::pcb_layer::CopperLayer::Bottom);
    let b_bottom = edge_rule(&board, NetScope::Net("B".into()), Some(bottom));
    assert!(glossed_under(&board, &draft, effort, &b_bottom).is_some());
}

/// Review: gloss is never laxer than the design rule check, not by 1 nm.
/// A straight route glossed from two legs lies 0.3 mm (exactly the written
/// edge rule) from the board edge, or 1 nm closer. Gloss refuses exactly
/// when the check flags the joined track; a landed gloss gives the check
/// nothing to flag.
#[test]
fn gloss_refuses_at_the_edge_exactly_when_the_drc_would_flag() {
    use signex_drc::{NetScope, ViolationKind};
    let edge_flags = |b: &PcbBoard, rules: &DrcRules| {
        signex_drc::run(b, rules).count(ViolationKind::EdgeClearance)
    };
    // The track's copper reaches 0.125 mm below y = 0: an edge at
    // y = -0.425 is exactly 0.3 mm off; at y = -0.424999, 1 nm closer.
    for (y, glossable) in [(-0.425, true), (-0.424_999, false)] {
        let mut board = board(Vec::new(), Vec::new());
        let corners = [(-5.0, y), (15.0, y), (15.0, 5.0), (-5.0, 5.0)];
        board.outline = corners.map(|(x, y)| Point::new(x, y)).to_vec();
        let rules = edge_rule_nm(&board, NetScope::Board, None, 300_000);
        let draft = RouteDraft {
            tracks: vec![
                seg(100, (0.0, 0.0), (5.0, 0.0), 1),
                seg(101, (5.0, 0.0), (10.0, 0.0), 1),
            ],
            ..RouteDraft::default()
        };
        let landing = glossed_under(&board, &draft, route_weak(), &rules);
        assert_eq!(landing.is_some(), glossable, "edge at {y}");
        let mut chord = board.clone();
        chord.segments.push(seg(100, (0.0, 0.0), (10.0, 0.0), 1));
        assert_eq!(edge_flags(&chord, &rules) > 0, !glossable, "edge at {y}");
        if let Some(landing) = landing {
            let landed = landing.applied_to(&board);
            assert_eq!(edge_flags(&landed, &rules), 0, "edge at {y}");
        }
    }
}

fn both_weak() -> RouteGloss {
    RouteGloss {
        route: GlossEffort::Weak,
        pushed: GlossEffort::Weak,
    }
}

/// `board` with net `net` renamed `name` and a net `partner` added.
fn named(mut board: PcbBoard, net: u32, name: &str, partner: (u32, &str)) -> PcbBoard {
    for n in board.nets.iter_mut().filter(|n| n.number == net) {
        n.name = name.into();
    }
    board.nets.push(signex_types::pcb::NetDef {
        number: partner.0,
        name: partner.1.into(),
    });
    board
}

/// #3547 items 5 and 7: a route of one net of a differential pair glosses
/// neither its own tracks nor those it pushed, in the engine, whoever asks
/// (the caller passes no exclusion). The same route on a net of no pair
/// cuts the pushed V.
#[test]
fn a_route_of_one_net_of_a_pair_glosses_nothing_it_pushed() {
    let (board, draft) = pushed_board();
    assert!(glossed(&board, &draft, both_weak(), &none()).is_some());
    let pair = named(board, 1, "D_P", (3, "D_N"));
    assert!(glossed(&pair, &draft, both_weak(), &none()).is_none());
    let (efforts, _) = limits_of(&pair, &draft, both_weak());
    assert_eq!(efforts, RouteGloss::default(), "both efforts off");
}

/// #3547 item 7: the engine itself leaves a pushed net of a pair, and a
/// pushed length group's member, unglossed, with no exclusion passed.
#[test]
fn the_engine_leaves_pushed_pair_and_length_group_nets_alone() {
    let (board, draft) = pushed_board();
    let effort = pushed(GlossEffort::Weak);
    let pair = named(board.clone(), 2, "X_P", (4, "X_N"));
    assert!(glossed(&pair, &draft, effort, &none()).is_none());
    let mut grouped = board;
    let group = serde_json::json!({
        "uuid": Uuid::from_u128(0x700), "name": "bus", "target_mm": 10.0,
        "tolerance_mm": 1.0, "members": ["B"]
    });
    grouped
        .options
        .length_groups
        .push(serde_json::from_value(group).unwrap());
    assert!(glossed(&grouped, &draft, effort, &none()).is_none());
    let (_, excluded) = limits_of(&grouped, &draft, effort);
    assert_eq!(excluded, BTreeSet::from([2]));
}

/// [`gloss_limits`] of `draft` on `board` for a plain ask with `efforts`
/// and no exclusion passed.
fn limits_of(
    board: &PcbBoard,
    draft: &RouteDraft,
    efforts: RouteGloss,
) -> (RouteGloss, BTreeSet<u32>) {
    let laid = BTreeMap::new();
    let excluded = none();
    let zero = |_: u32, _: u32| 0;
    let ask = GlossAsk {
        efforts,
        frozen: CornerMode::Angle45End,
        laid: &laid,
        pinned: Vec::new(),
        net_gap: &zero,
        edge: &zero,
        widest_edge: 0,
        classes: &[],
        excluded: &excluded,
    };
    gloss_limits(board, draft, &ask)
}

/// Net B's run laid as `was` (before the push) and pushed into an L whose
/// chord is a 45° diagonal, as long as or longer than `was`.
fn pushed_into_an_l(was: [Segment; 2]) -> (PcbBoard, RouteDraft) {
    let board = PcbBoard {
        segments: was.to_vec(),
        ..board(Vec::new(), Vec::new())
    };
    let draft = RouteDraft {
        tracks: vec![seg(100, (0.0, 10.0), (5.0, 10.0), 1)],
        shoved: vec![
            seg(20, (20.0, 0.0), (25.0, 0.0), 2),
            seg(21, (25.0, 0.0), (25.0, 5.0), 2),
        ],
        shoved_from: was.to_vec(),
        ..RouteDraft::default()
    };
    (board, draft)
}

/// #3547 item 4: Weak pushed gloss keeps the pushed run's own corner rule,
/// read from its geometry before the push. A run laid along an axis keeps
/// 90°: its 45° chord is refused under a 45° route (Strong still cuts it).
/// A run that had a diagonal keeps 45°: the chord is cut.
#[test]
fn weak_pushed_gloss_keeps_the_pushed_runs_own_corner_rule() {
    let axis = [
        seg(20, (20.0, 0.0), (23.0, 0.0), 2),
        seg(21, (23.0, 0.0), (25.0, 0.0), 2),
    ];
    let (board, draft) = pushed_into_an_l(axis);
    assert!(glossed(&board, &draft, pushed(GlossEffort::Weak), &none()).is_none());
    assert!(glossed(&board, &draft, pushed(GlossEffort::Strong), &none()).is_some());
    let diagonal = [
        seg(20, (20.0, 0.0), (22.0, 2.0), 2),
        seg(21, (22.0, 2.0), (25.0, 2.0), 2),
    ];
    let (board, draft) = pushed_into_an_l(diagonal);
    assert!(glossed(&board, &draft, pushed(GlossEffort::Weak), &none()).is_some());
}

/// #3547 item 6 (m3): two tracks alike but for their unknown columns do not
/// merge; with equal columns they do.
#[test]
fn unlike_unknown_columns_do_not_merge() {
    let mut board = board(Vec::new(), Vec::new());
    board.segments = vec![
        seg(1, (0.0, 0.0), (5.0, 0.0), 1),
        seg(2, (5.0, 0.0), (5.0, 5.0), 1),
    ];
    let both: BTreeSet<Uuid> = [Uuid::from_u128(1), Uuid::from_u128(2)].into();
    let clearance = |_: u32, _: u32| 200_000;
    assert!(!pcb_geom::gloss(&board, &both, clearance).is_empty());
    let column: signex_types::format::UnknownColumns =
        serde_json::from_value(serde_json::json!([["x", "1"]])).unwrap();
    board.segments[1].unknown_columns = column.clone();
    assert!(pcb_geom::gloss(&board, &both, clearance).is_empty());
    board.segments[0].unknown_columns = column;
    assert!(!pcb_geom::gloss(&board, &both, clearance).is_empty());
}
