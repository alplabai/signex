//! Loop removal (#3498): what a landing route takes off, and every case
//! where it keeps the old copper.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use signex_types::pcb::{PcbBoard, Point, Segment, Via};
use uuid::Uuid;

use super::tests::{A, B, board, pad, track};
use super::*;
use crate::pcb::BoardEngine;
use crate::pcb::draw::new_via;
use crate::pcb::items::BoardItemId;

fn seg(n: u128, a: (f64, f64), b: (f64, f64), net: u32) -> Segment {
    serde_json::from_value(track(n, a, b, net)).unwrap()
}

fn on() -> LoopRemoval {
    LoopRemoval {
        remove: true,
        with_vias: false,
        net_antennas: false,
    }
}

fn with_antennas() -> LoopRemoval {
    LoopRemoval {
        net_antennas: true,
        ..on()
    }
}

fn with_vias() -> LoopRemoval {
    LoopRemoval {
        with_vias: true,
        ..on()
    }
}

/// Pads 1 (0, 0) and 2 (10, 0) of net A.
fn pads() -> Vec<Value> {
    vec![pad(1, 0.0, 0.0, A), pad(2, 10.0, 0.0, A)]
}

/// The old run from pad 1 up, across and down to pad 2.
fn old_run() -> Vec<Value> {
    vec![
        track(11, (0.0, 0.0), (0.0, 5.0), 1),
        track(12, (0.0, 5.0), (10.0, 5.0), 1),
        track(13, (10.0, 5.0), (10.0, 0.0), 1),
    ]
}

/// The new route straight from pad 1 to pad 2.
fn straight() -> RouteDraft {
    RouteDraft {
        tracks: vec![seg(100, (0.0, 0.0), (10.0, 0.0), 1)],
        ..RouteDraft::default()
    }
}

fn tracks(ids: &[u128]) -> Vec<BoardItemId> {
    ids.iter()
        .map(|&n| BoardItemId::Segment(Uuid::from_u128(n)))
        .collect()
}

fn removal(board: &PcbBoard, draft: &RouteDraft, options: LoopRemoval) -> Vec<BoardItemId> {
    loop_removal(board, draft, &[1], options)
}

fn via(board: &PcbBoard, n: u128, at: (f64, f64)) -> Via {
    Via {
        net: 1,
        ..new_via(board, Uuid::from_u128(n), Point::new(at.0, at.1))
    }
}

#[test]
fn a_route_duplicating_a_connection_removes_the_old_path() {
    let board = board(pads(), old_run());
    assert_eq!(removal(&board, &straight(), on()), tracks(&[11, 12, 13]));
}

/// The removal lands with the route as one step, and one undo puts the old
/// run back and takes the route off.
#[test]
fn the_route_and_the_removal_are_one_undo_step() {
    let board = board(pads(), old_run());
    let draft = straight();
    let mut commands = draft.commands();
    let items = removal(&board, &draft, on());
    commands.push(crate::pcb::BoardCommand::DeleteItems { items });
    let before = serde_json::to_string(&board).unwrap();
    let mut engine = BoardEngine::new(board, 1);
    engine.execute_batch(commands).expect("it lands");
    let ids: Vec<u128> = (engine.board().segments.iter())
        .map(|s| s.uuid.as_u128())
        .collect();
    assert_eq!(ids, [100]);
    engine.undo().unwrap();
    assert_eq!(serde_json::to_string(engine.board()).unwrap(), before);
}

#[test]
fn off_removes_nothing() {
    let board = board(pads(), old_run());
    let off = LoopRemoval {
        remove: false,
        ..with_antennas()
    };
    assert!(removal(&board, &straight(), off).is_empty());
}

/// A branch off the old run to a third pad makes it another topology.
#[test]
fn a_different_topology_is_kept() {
    let mut segments = old_run();
    segments.push(track(14, (5.0, 5.0), (5.0, 8.0), 1));
    let mut footprints = pads();
    footprints.push(pad(3, 5.0, 8.0, A));
    let board = board(footprints, segments);
    assert!(removal(&board, &straight(), with_antennas()).is_empty());
}

#[test]
fn a_path_through_a_pad_is_kept() {
    let segments = vec![
        track(11, (0.0, 0.0), (0.0, 5.0), 1),
        track(12, (0.0, 5.0), (5.0, 5.0), 1),
        track(15, (5.0, 5.0), (10.0, 5.0), 1),
        track(13, (10.0, 5.0), (10.0, 0.0), 1),
    ];
    let mut footprints = pads();
    footprints.push(pad(3, 5.0, 5.0, A));
    let board = board(footprints, segments);
    assert!(removal(&board, &straight(), with_antennas()).is_empty());
}

/// The old run dives to the bottom through two vias.
fn via_run() -> PcbBoard {
    let mut bottom = track(12, (0.0, 5.0), (10.0, 5.0), 1);
    bottom["layer"] = json!("BottomCopper");
    let mut board = board(
        pads(),
        vec![
            track(11, (0.0, 0.0), (0.0, 5.0), 1),
            bottom,
            track(13, (10.0, 5.0), (10.0, 0.0), 1),
        ],
    );
    let vias = [via(&board, 21, (0.0, 5.0)), via(&board, 22, (10.0, 5.0))];
    board.vias.extend(vias);
    board
}

#[test]
fn with_vias_off_keeps_an_old_path_through_a_via() {
    assert!(removal(&via_run(), &straight(), on()).is_empty());
}

#[test]
fn with_vias_on_removes_it_with_the_via() {
    let mut expected = tracks(&[11, 12, 13]);
    expected.extend([21, 22].map(|n| BoardItemId::Via(Uuid::from_u128(n))));
    expected.sort();
    assert_eq!(removal(&via_run(), &straight(), with_vias()), expected);
}

/// A via that also carries the net on to an inner track is a junction.
#[test]
fn a_via_that_connects_on_another_layer_is_kept_even_with_vias_on() {
    let mut board = via_run();
    let mut inner = seg(16, (0.0, 5.0), (-4.0, 5.0), 1);
    inner.layer = "Inner1Copper".into();
    board.segments.push(inner);
    assert!(removal(&board, &straight(), with_vias()).is_empty());
}

/// A via into a layer the stack pours as a plane is never taken off.
#[test]
fn a_via_into_a_plane_layer_is_never_removed() {
    let mut board = via_run();
    board.layers.push(
        serde_json::from_value(json!({"id": 31, "name": "BottomCopper", "layer_type": "plane"}))
            .unwrap(),
    );
    assert!(removal(&board, &straight(), with_vias()).is_empty());
}

/// A dead-ended stub off the old run is a junction unless antennas go too.
#[test]
fn net_antennas_go_with_the_removed_path() {
    let mut segments = old_run();
    segments.push(track(14, (5.0, 5.0), (5.0, 7.0), 1));
    let board = board(pads(), segments);
    assert!(removal(&board, &straight(), on()).is_empty());
    assert_eq!(
        removal(&board, &straight(), with_antennas()),
        tracks(&[11, 12, 13, 14])
    );
}

#[test]
fn a_locked_stub_keeps_its_old_path() {
    let mut segments = old_run();
    segments.push(track(14, (5.0, 5.0), (5.0, 7.0), 1));
    let mut board = board(pads(), segments);
    board.segments[3].locked = true;
    assert!(removal(&board, &straight(), with_antennas()).is_empty());
}

/// A stub elsewhere on the net, here off pad 1, is never touched.
#[test]
fn antennas_elsewhere_on_the_net_are_never_touched() {
    let mut segments = old_run();
    segments.push(track(20, (0.0, 0.0), (-3.0, 0.0), 1));
    let board = board(pads(), segments);
    assert_eq!(
        removal(&board, &straight(), with_antennas()),
        tracks(&[11, 12, 13])
    );
}

/// The route ending on a via: the via is the end and stays.
#[test]
fn an_end_via_is_never_pruned() {
    let mut board = board(vec![pad(1, 0.0, 0.0, A)], old_run());
    let end = via(&board, 22, (10.0, 0.0));
    board.vias.push(end);
    let all = LoopRemoval {
        with_vias: true,
        ..with_antennas()
    };
    assert_eq!(removal(&board, &straight(), all), tracks(&[11, 12, 13]));
}

#[test]
fn a_locked_track_keeps_its_old_path() {
    let mut board = board(pads(), old_run());
    board.segments[1].locked = true;
    assert!(removal(&board, &straight(), with_antennas()).is_empty());
}

/// Net B's copper over the old run is neither taken off nor in the way.
#[test]
fn other_nets_are_never_removed() {
    let mut segments = old_run();
    segments.push(track(31, (0.0, 0.0), (0.0, 5.0), 2));
    segments.push(track(32, (0.0, 5.0), (10.0, 5.0), 2));
    let board = board(pads(), segments);
    assert_eq!(removal(&board, &straight(), on()), tracks(&[11, 12, 13]));
}

fn zone(fill_type: &str, net: u32) -> signex_types::pcb::Zone {
    serde_json::from_value(json!({
        "uuid": Uuid::from_u128(40), "net": net, "layer": "TopCopper", "fill_type": fill_type,
        "outline": [{"x": 4.0, "y": 4.0}, {"x": 6.0, "y": 4.0}, {"x": 6.0, "y": 6.0},
                    {"x": 4.0, "y": 6.0}],
    }))
    .unwrap()
}

/// Copper on a zone of its net (a pour, a solid region, a teardrop) stays.
#[test]
fn copper_on_a_same_net_zone_is_kept() {
    for fill_type in ["pour", "solid", "teardrop"] {
        let mut board = board(pads(), old_run());
        board.zones.push(zone(fill_type, 1));
        assert!(
            removal(&board, &straight(), with_antennas()).is_empty(),
            "{fill_type}"
        );
    }
}

/// A zone the geometry cannot hold is copper of the net nobody can see.
#[test]
fn a_net_with_rejected_geometry_removes_nothing() {
    let mut board = board(pads(), old_run());
    let mut odd = zone("solid", 1);
    odd.outline.truncate(1);
    board.zones.push(odd);
    assert!(removal(&board, &straight(), on()).is_empty());
}

#[test]
fn a_track_on_an_unknown_layer_token_removes_nothing() {
    let mut board = board(pads(), old_run());
    let mut odd = seg(17, (20.0, 0.0), (25.0, 0.0), 1);
    odd.layer = "NoSuchLayer".into();
    board.segments.push(odd);
    assert!(removal(&board, &straight(), on()).is_empty());
}

/// Copper drawn on the board over the old run is copper the net graph
/// does not hold: the run stays.
#[test]
fn a_chain_over_a_copper_graphic_is_kept() {
    let mut board = board(pads(), old_run());
    board.graphics.push(
        serde_json::from_value(json!({
            "uuid": Uuid::from_u128(50), "graphic_type": "line", "layer": "TopCopper",
            "width": 0.1, "start": {"x": 5.0, "y": 4.0}, "end": {"x": 5.0, "y": 6.0}
        }))
        .unwrap(),
    );
    assert!(removal(&board, &straight(), on()).is_empty());
}

/// The route runs along track 11 (#2492): the track is the route's and is
/// never taken off, so nothing is.
#[test]
fn a_route_along_a_covered_track_never_removes_the_cover() {
    let board = board(pads(), old_run());
    let draft = RouteDraft {
        covers: vec![seg(11, (0.0, 0.0), (0.0, 5.0), 1)],
        ..straight()
    };
    let removed = removal(&board, &draft, on());
    assert!(!removed.contains(&BoardItemId::Segment(Uuid::from_u128(11))));
}

/// A route that crosses the old run keeps it.
#[test]
fn a_route_crossing_the_old_path_keeps_it() {
    let board = board(pads(), old_run());
    let draft = RouteDraft {
        tracks: vec![
            seg(100, (0.0, 0.0), (5.0, 0.0), 1),
            seg(101, (5.0, 0.0), (5.0, 7.0), 1),
            seg(102, (5.0, 7.0), (12.0, 7.0), 1),
            seg(103, (12.0, 7.0), (12.0, 0.0), 1),
            seg(104, (12.0, 0.0), (10.0, 0.0), 1),
        ],
        ..RouteDraft::default()
    };
    assert!(removal(&board, &draft, on()).is_empty());
}

#[test]
fn two_parallel_old_paths_both_go() {
    let mut segments = old_run();
    segments.extend([
        track(21, (0.0, 0.0), (0.0, -5.0), 1),
        track(22, (0.0, -5.0), (10.0, -5.0), 1),
        track(23, (10.0, -5.0), (10.0, 0.0), 1),
    ]);
    let board = board(pads(), segments);
    let removed = removal(&board, &straight(), on());
    assert_eq!(removed, tracks(&[11, 12, 13, 21, 22, 23]));
    let once: BTreeSet<_> = removed.iter().collect();
    assert_eq!(once.len(), removed.len(), "each id once");
}

/// Net B's pads and old run 20 mm up, and the pair's draft.
fn pair_board(b_branch: bool) -> (PcbBoard, RouteDraft) {
    let mut footprints = pads();
    footprints.extend([pad(3, 0.0, 20.0, B), pad(4, 10.0, 20.0, B)]);
    let mut segments = old_run();
    segments.extend([
        track(41, (0.0, 20.0), (0.0, 25.0), 2),
        track(42, (0.0, 25.0), (10.0, 25.0), 2),
        track(43, (10.0, 25.0), (10.0, 20.0), 2),
    ]);
    if b_branch {
        segments.push(track(44, (5.0, 25.0), (5.0, 28.0), 2));
        footprints.push(pad(5, 5.0, 28.0, B));
    }
    let draft = RouteDraft {
        tracks: vec![
            seg(100, (0.0, 0.0), (10.0, 0.0), 1),
            seg(101, (0.0, 20.0), (10.0, 20.0), 2),
        ],
        ..RouteDraft::default()
    };
    (board(footprints, segments), draft)
}

#[test]
fn a_pair_removes_each_members_old_path() {
    let (board, draft) = pair_board(false);
    assert_eq!(
        loop_removal(&board, &draft, &[1, 2], on()),
        tracks(&[11, 12, 13, 41, 42, 43])
    );
}

#[test]
fn a_pair_with_one_member_kept_removes_neither() {
    let (board, draft) = pair_board(true);
    assert!(loop_removal(&board, &draft, &[1, 2], on()).is_empty());
}

/// A single-net route whose draft holds another net (here none) is not
/// one route of one net.
#[test]
fn a_draft_of_two_nets_removes_nothing() {
    let board = board(pads(), old_run());
    let mut draft = straight();
    draft.tracks.push(seg(101, (20.0, 0.0), (21.0, 0.0), 0));
    assert!(removal(&board, &draft, on()).is_empty());
}

/// A Top route over a bottom-side pad, with no via, does not touch it: that
/// end has no pad or via, so nothing is a duplicate.
#[test]
fn a_route_over_an_off_layer_pad_without_a_via_removes_nothing() {
    let mut board = board(pads(), old_run());
    let far = &mut board.footprints[1];
    far.layer = "BottomCopper".into();
    far.pads[0].layers = vec!["BottomCopper".into()];
    assert!(removal(&board, &straight(), on()).is_empty());
}

/// An inner-layer route ending inside a via's outer size but outside its
/// smaller inner copper does not reach it.
#[test]
fn an_inner_layer_route_inside_the_outer_pad_only_removes_nothing() {
    let mut board = board(vec![pad(1, 0.0, 0.0, A)], old_run());
    let end = Via {
        diameter: 1.0,
        layer_sizes: Some(signex_types::pcb::LayerSizes::TopMiddleBottom {
            top: 1.0,
            middle: 0.3,
            bottom: 1.0,
        }),
        ..via(&board, 22, (10.0, 0.0))
    };
    board.vias.push(end);
    let start = via(&board, 23, (0.0, 0.0));
    board.vias.push(start);
    let mut inner = seg(100, (0.0, 0.0), (9.6, 0.0), 1);
    inner.layer = "Inner1Copper".into();
    inner.width = 0.1;
    let draft = RouteDraft {
        tracks: vec![inner],
        ..RouteDraft::default()
    };
    assert!(removal(&board, &draft, with_antennas()).is_empty());
}

#[test]
fn two_pads_at_an_end_give_no_end_item() {
    let mut footprints = pads();
    footprints.push(pad(3, 10.6, 0.0, A));
    let board = board(footprints, old_run());
    assert!(removal(&board, &straight(), on()).is_empty());
}

/// A route ending on a track never counts as a duplicate (Caner
/// 2026-12-04, D4).
#[test]
fn a_route_ending_on_a_track_removes_nothing() {
    let board = board(vec![pad(1, 0.0, 0.0, A)], old_run());
    assert!(removal(&board, &straight(), with_antennas()).is_empty());
}

/// Closing a guard ring onto its own track joins no pad or via.
#[test]
fn closing_a_guard_ring_removes_nothing() {
    let ring = vec![
        track(11, (0.0, 0.0), (0.0, 5.0), 1),
        track(12, (0.0, 5.0), (10.0, 5.0), 1),
        track(13, (10.0, 5.0), (10.0, 0.0), 1),
        track(14, (10.0, 0.0), (6.0, 0.0), 1),
        track(15, (0.0, 0.0), (4.0, 0.0), 1),
    ];
    let board = board(Vec::new(), ring);
    let draft = RouteDraft {
        tracks: vec![seg(100, (4.0, 0.0), (6.0, 0.0), 1)],
        ..RouteDraft::default()
    };
    assert!(removal(&board, &draft, with_antennas()).is_empty());
}

/// Two pieces of route with a gap between them do not join pad 1 and pad
/// 2 by themselves: the old run stays.
#[test]
fn the_route_alone_must_join_its_ends() {
    let board = board(pads(), old_run());
    let draft = RouteDraft {
        tracks: vec![
            seg(100, (0.0, 0.0), (4.0, 0.0), 1),
            seg(101, (6.0, 0.0), (10.0, 0.0), 1),
        ],
        ..RouteDraft::default()
    };
    assert!(removal(&board, &draft, on()).is_empty());
}

/// Two tracks under a pour with no fill are not joined by it: taking the
/// track between them off splits them.
#[test]
fn an_unfilled_pour_does_not_glue_the_island_check() {
    let mut board = board(
        Vec::new(),
        vec![
            track(10, (4.5, 4.5), (5.0, 4.5), 1),
            track(11, (5.0, 4.5), (5.5, 4.5), 1),
            track(12, (5.5, 4.5), (5.5, 5.5), 1),
        ],
    );
    let mut pour = zone("pour", 1);
    pour.shelved = true;
    board.zones.push(pour);
    let nets = BTreeSet::from([1]);
    let graph = pcb_geom::net_graph(&board, &nets).unwrap();
    let middle = graph
        .index_of(pcb_geom::ItemRef::Track(Uuid::from_u128(11)))
        .unwrap();
    let check = graph.keeps_islands(&board, &BTreeSet::from([middle]));
    assert!(!check.kept);
    assert_eq!(check.pours_filled, 0, "a shelved pour is not filled");
}

/// A split the items' own contacts find is healed by a filled pour of the
/// net: kept. Only the net's pour is filled; net B's pour, filled after
/// it, is not.
#[test]
fn a_filled_pour_of_the_net_heals_a_split_and_only_it_is_filled() {
    let mut board = board(
        Vec::new(),
        vec![
            track(10, (4.5, 4.5), (5.0, 4.5), 1),
            track(11, (5.0, 4.5), (5.5, 4.5), 1),
            track(12, (5.5, 4.5), (5.5, 5.5), 1),
        ],
    );
    board.zones.push(zone("pour", 1));
    let mut far = zone("pour", 2);
    far.uuid = Uuid::from_u128(41);
    for p in &mut far.outline {
        p.x += 30.0;
    }
    board.zones.push(far);
    let graph = pcb_geom::net_graph(&board, &BTreeSet::from([1])).unwrap();
    let middle = graph
        .index_of(pcb_geom::ItemRef::Track(Uuid::from_u128(11)))
        .unwrap();
    let check = graph.keeps_islands(&board, &BTreeSet::from([middle]));
    assert!(check.kept, "the fill joins tracks 10 and 12");
    assert_eq!(check.pours_filled, 1, "net A's pour only");
}

/// #4382: the same split, on a board whose outline is the pour's own, with
/// a 0.75 mm board-edge gap: the fill shrinks to (4.75, 4.75)..(5.25, 5.25),
/// which tracks 10 (up to y 4.625) and 12 (from x 5.375) do not reach, so it
/// heals nothing and the island check says split.
#[test]
fn a_pour_cut_back_by_its_edge_gap_heals_no_split() {
    let mut board = board(
        Vec::new(),
        vec![
            track(10, (4.5, 4.5), (5.0, 4.5), 1),
            track(11, (5.0, 4.5), (5.5, 4.5), 1),
            track(12, (5.5, 4.5), (5.5, 5.5), 1),
        ],
    );
    board.zones.push(zone("pour", 1));
    board.outline = board.zones[0].outline.clone();
    let graph = pcb_geom::net_graph(&board, &BTreeSet::from([1])).unwrap();
    let middle = graph
        .index_of(pcb_geom::ItemRef::Track(Uuid::from_u128(11)))
        .unwrap();
    let removed = BTreeSet::from([middle]);
    assert!(graph.keeps_islands(&board, &removed).kept, "no gap: healed");
    let gaps = pcb_geom::EdgeGaps::of_pours(&board, |_, _| 750_000);
    let check = graph.keeps_islands_keeping_edges(&board, &removed, &gaps);
    assert!(
        !check.kept,
        "0.75 mm in from the edge the fill misses both tracks"
    );
}

/// Review (2026-12-04): a route that touches pad 1 and crosses the first
/// old track away from the pad keeps the old run.
#[test]
fn a_route_crossing_the_first_old_track_keeps_it() {
    let board = board(pads(), old_run());
    let draft = RouteDraft {
        tracks: vec![
            seg(100, (0.4, 0.0), (-0.6, 6.0), 1),
            seg(101, (-0.6, 6.0), (11.0, 6.0), 1),
            seg(102, (11.0, 6.0), (11.0, 0.0), 1),
            seg(103, (11.0, 0.0), (10.0, 0.0), 1),
        ],
        ..RouteDraft::default()
    };
    assert!(removal(&board, &draft, with_antennas()).is_empty());
}

/// Review (2026-12-04): a route leaving pad 1 about 6° off the first old
/// track runs beside it for some 2 mm outside the pad, every contact point
/// still in the pad. It parts at less than `MIN_END_ANGLE_DEG`: the old run
/// stays, as for a crossing.
#[test]
fn a_route_leaving_the_pad_at_a_shallow_angle_beside_the_old_track_keeps_it() {
    let board = board(pads(), old_run());
    let draft = RouteDraft {
        tracks: vec![
            seg(100, (0.0, 0.0), (0.3, 3.0), 1),
            seg(101, (0.3, 3.0), (5.0, 3.0), 1),
            seg(102, (5.0, 3.0), (5.0, 0.0), 1),
            seg(103, (5.0, 0.0), (10.0, 0.0), 1),
        ],
        ..RouteDraft::default()
    };
    assert!(removal(&board, &draft, with_antennas()).is_empty());
    // The same route leaving pad 1 square to the old track removes it.
    let square = RouteDraft {
        tracks: vec![
            seg(100, (0.0, 0.0), (3.0, 0.0), 1),
            seg(101, (3.0, 0.0), (3.0, 3.0), 1),
            seg(102, (3.0, 3.0), (5.0, 3.0), 1),
            seg(103, (5.0, 3.0), (5.0, 0.0), 1),
            seg(104, (5.0, 0.0), (10.0, 0.0), 1),
        ],
        ..RouteDraft::default()
    };
    assert_eq!(
        removal(&board, &square, with_antennas()),
        tracks(&[11, 12, 13])
    );
}
