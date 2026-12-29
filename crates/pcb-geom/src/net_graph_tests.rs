//! The touch graph of loop removal (#3498).

use std::collections::BTreeSet;

use signex_types::pcb::{LayerSizes, Point, Via, ViaType};
use uuid::Uuid;

use super::*;
use crate::route::test_board::{board, pad_at, track_at};

fn nets(of: &[u32]) -> BTreeSet<u32> {
    of.iter().copied().collect()
}

/// Tracks joined end to end, a pad under one end and a T into a track's
/// side are neighbours; another net's track is not in the graph.
#[test]
fn touching_copper_of_the_nets_asked_are_neighbours() {
    let board = board(
        vec![pad_at(1, 0.0, 0.0, 1.0, 1)],
        vec![
            track_at(10, (0.0, 0.0), (5.0, 0.0), 1),
            track_at(11, (5.0, 0.0), (10.0, 0.0), 1),
            track_at(12, (7.0, 0.0), (7.0, 3.0), 1),
            track_at(13, (0.0, 1.0), (10.0, 1.0), 2),
        ],
    );
    let graph = net_graph(&board, &nets(&[1])).expect("every item is seen");
    assert_eq!(graph.nodes.len(), 4);
    let at = |n: u128| graph.index_of(ItemRef::Track(Uuid::from_u128(n))).unwrap();
    assert!(
        graph
            .index_of(ItemRef::Track(Uuid::from_u128(13)))
            .is_none()
    );
    assert_eq!(
        graph.neighbours[at(11)],
        [at(10), at(12)].into_iter().collect()
    );
    assert_eq!(
        graph.neighbours[at(10)].len(),
        2,
        "the pad and the next track"
    );
    assert!(!graph.on_zone[at(10)]);
    let run: BTreeSet<usize> = [at(10), at(11)].into_iter().collect();
    assert!(!graph.touches_foreign(&board, &run));
}

/// A track on a layer token that is not copper is an item of the net the
/// graph cannot see: no graph.
#[test]
fn a_track_on_an_unknown_layer_token_gives_no_graph() {
    let mut odd = track_at(11, (5.0, 0.0), (10.0, 0.0), 1);
    odd.layer = "NoSuchLayer".into();
    let board = board(
        Vec::new(),
        vec![track_at(10, (0.0, 0.0), (5.0, 0.0), 1), odd],
    );
    assert!(net_graph(&board, &nets(&[1])).is_none());
    assert!(
        net_graph(&board, &nets(&[2])).is_some(),
        "another net is seen"
    );
}

/// A via touches by the copper it has on the shared layer: an inner track
/// ending inside its outer size but outside its smaller inner size does
/// not touch it.
#[test]
fn a_via_touches_an_inner_track_only_by_its_inner_copper() {
    let via = Via {
        uuid: Uuid::from_u128(20),
        position: Point::new(0.0, 0.0),
        diameter: 1.0,
        drill: 0.3,
        layers: vec!["TopCopper".into(), "BottomCopper".into()],
        net: 1,
        via_type: ViaType::Through,
        locked: false,
        layer_sizes: Some(LayerSizes::TopMiddleBottom {
            top: 1.0,
            middle: 0.4,
            bottom: 1.0,
        }),
        removed_rings: Vec::new(),
        unknown_columns: Default::default(),
        attributes: Default::default(),
    };
    let mut inner = track_at(10, (0.45, 0.0), (3.0, 0.0), 1);
    inner.layer = "Inner1Copper".into();
    inner.width = 0.1;
    let mut board = board(
        Vec::new(),
        vec![inner, track_at(11, (0.45, 1.0), (0.45, 3.0), 1)],
    );
    board.vias.push(via);
    let graph = net_graph(&board, &nets(&[1])).unwrap();
    let via = graph.index_of(ItemRef::Via(Uuid::from_u128(20))).unwrap();
    let inner = graph.index_of(ItemRef::Track(Uuid::from_u128(10))).unwrap();
    assert!(
        !graph.neighbours[via].contains(&inner),
        "0.45 mm is outside 0.2 mm"
    );
    let mut on_top = board.clone();
    on_top.segments[0].layer = "TopCopper".into();
    let graph = net_graph(&on_top, &nets(&[1])).unwrap();
    assert!(
        graph.neighbours[via].contains(&inner),
        "inside the 0.5 mm top copper"
    );
}

/// Taking off a track in the middle of a run splits its island; taking off
/// one of two parallel tracks does not.
#[test]
fn keeps_islands_says_whether_a_removal_splits_copper() {
    let board = board(
        vec![pad_at(1, 0.0, 0.0, 1.0, 1), pad_at(2, 10.0, 0.0, 1.0, 1)],
        vec![
            track_at(10, (0.0, 0.0), (10.0, 0.0), 1),
            track_at(11, (0.0, 0.0), (0.0, 3.0), 1),
            track_at(12, (0.0, 3.0), (10.0, 3.0), 1),
            track_at(13, (10.0, 3.0), (10.0, 0.0), 1),
        ],
    );
    let graph = net_graph(&board, &nets(&[1])).unwrap();
    let at = |n: u128| graph.index_of(ItemRef::Track(Uuid::from_u128(n))).unwrap();
    let loop_side: BTreeSet<usize> = [at(11), at(12), at(13)].into_iter().collect();
    assert!(graph.keeps_islands(&board, &loop_side).kept);
    let both: BTreeSet<usize> = [at(10), at(12)].into_iter().collect();
    assert!(
        !graph.keeps_islands(&board, &both).kept,
        "pad 2 would be cut off"
    );
}

/// The graph is stricter than the ratsnest, never looser: every pair it
/// joins, the ratsnest's islands join too.
#[test]
fn every_edge_of_the_graph_is_joined_by_the_ratsnest() {
    let mut inner = track_at(14, (0.45, 0.0), (3.0, 0.0), 1);
    inner.layer = "Inner1Copper".into();
    let mut board = board(
        vec![pad_at(1, 0.0, 0.0, 1.0, 1), pad_at(2, 10.0, 0.0, 1.0, 1)],
        vec![
            track_at(10, (0.0, 0.0), (5.0, 0.0), 1),
            track_at(11, (5.0, 0.0), (10.0, 0.0), 1),
            track_at(12, (7.0, 0.0), (7.0, 3.0), 1),
            track_at(13, (7.0, 3.0), (9.0, 3.0), 2),
            inner,
        ],
    );
    board.vias.push(Via {
        uuid: Uuid::from_u128(20),
        position: Point::new(7.0, 3.0),
        diameter: 0.6,
        drill: 0.3,
        layers: vec!["TopCopper".into(), "BottomCopper".into()],
        net: 1,
        via_type: ViaType::Through,
        locked: false,
        layer_sizes: None,
        removed_rings: Vec::new(),
        unknown_columns: Default::default(),
        attributes: Default::default(),
    });
    let graph = net_graph(&board, &nets(&[1, 2])).unwrap();
    let fills = crate::zone_fill::zone_fills(&board);
    let (items, mut islands) = crate::ratsnest::copper_islands(&board, &fills).unwrap();
    let slot = |item: ItemRef| items.iter().position(|c| c.item == item).unwrap();
    let mut edges = 0;
    for (i, near) in graph.neighbours.iter().enumerate() {
        for &j in near {
            let (a, b) = (slot(graph.nodes[i].item), slot(graph.nodes[j].item));
            assert_eq!(islands.find(a), islands.find(b), "{i} {j}");
            edges += 1;
        }
    }
    assert!(edges > 0);
}

/// Two tracks that meet at a pad's centre meet within it, whichever end
/// each starts from; a track that crosses another away from the pad does
/// not, though it touches the pad too.
#[test]
fn touch_within_reads_where_two_tracks_meet() {
    let board = board(
        vec![pad_at(1, 10.0, 0.0, 1.0, 1)],
        vec![
            track_at(10, (0.0, 0.0), (10.0, 0.0), 1),
            track_at(11, (10.0, 5.0), (10.0, 0.0), 1),
            track_at(12, (10.4, 0.0), (9.4, 6.0), 1),
        ],
    );
    let graph = net_graph(&board, &nets(&[1])).unwrap();
    let at = |n: u128| graph.index_of(ItemRef::Track(Uuid::from_u128(n))).unwrap();
    let pad = graph
        .index_of(ItemRef::Pad {
            footprint: Uuid::from_u128(4001),
            pad: Uuid::from_u128(5001),
        })
        .unwrap();
    assert!(graph.touch_within(at(10), at(11), pad));
    assert!(graph.touch_within(at(11), at(10), pad));
    assert!(graph.neighbours[at(12)].contains(&pad));
    assert!(!graph.touch_within(at(12), at(11), pad), "crosses at y 2.4");
}

/// #3498: `islands_match` compares two boards both ways: the same copper
/// matches; a track taken off (a split) or added (a merge) does not; a net
/// with copper the geometry cannot read does not.
#[test]
fn islands_match_finds_a_split_and_a_merge() {
    let pads = || vec![pad_at(1, 0.0, 0.0, 1.0, 1), pad_at(2, 10.0, 0.0, 1.0, 1)];
    let joined = board(pads(), vec![track_at(10, (0.0, 0.0), (10.0, 0.0), 1)]);
    let apart = board(pads(), Vec::new());
    let one = nets(&[1]);
    assert!(islands_match(&joined, &joined, &one));
    assert!(!islands_match(&joined, &apart, &one), "a split");
    assert!(!islands_match(&apart, &joined, &one), "a merge");
    let mut odd = joined.clone();
    odd.segments[0].layer = "NoSuchLayer".into();
    assert!(!islands_match(&joined, &odd, &one), "unreadable copper");
}

/// #3498 review: a pour piece that a moved track leaves touching nothing
/// fails the match, though no item changed island.
#[test]
fn islands_match_finds_a_pour_piece_left_alone() {
    let pour = crate::tool_fixture::zone(30, 1, "pour", (0.0, 0.0, 10.0, 10.0));
    let mut inside = board(Vec::new(), vec![track_at(10, (2.0, 2.0), (8.0, 8.0), 1)]);
    inside.zones.push(pour);
    let mut moved = inside.clone();
    moved.segments[0] = track_at(10, (12.0, 2.0), (18.0, 2.0), 1);
    let one = nets(&[1]);
    assert!(islands_match(&inside, &inside, &one));
    assert!(!islands_match(&inside, &moved, &one));
}

/// #3547 item 3: a net-2 wall splits a net-1 pour into a left and a right
/// piece. The track moving from the left piece into the right one leaves
/// the left one alone though the count of lone pieces stays 1: refused.
/// Each piece is compared, not the count.
#[test]
fn islands_match_compares_lone_pour_pieces_one_by_one() {
    let pour = crate::tool_fixture::zone(30, 1, "pour", (0.0, 0.0, 20.0, 10.0));
    let wall = track_at(20, (10.0, -1.0), (10.0, 11.0), 2);
    let run = track_at(10, (2.0, 2.0), (8.0, 8.0), 1);
    let mut left = board(Vec::new(), vec![run, wall]);
    left.zones.push(pour);
    let mut right = left.clone();
    right.segments[0] = track_at(10, (12.0, 2.0), (18.0, 8.0), 1);
    let one = nets(&[1]);
    assert!(islands_match(&left, &left, &one));
    assert!(islands_match(&right, &right, &one));
    assert!(
        !islands_match(&left, &right, &one),
        "the left piece is left alone"
    );
}

/// #3547 review: a net-1 pour no item holds, cut in two by a net-2 track
/// moved across it, is two lone pieces where one was. Each lies on copper
/// that was lone before, so no new floating copper area: it matches (the
/// old count of lone pieces, 1 to 2, refused it).
#[test]
fn islands_match_takes_a_lone_pour_piece_split_in_two() {
    let pour = crate::tool_fixture::zone(30, 1, "pour", (0.0, 0.0, 20.0, 10.0));
    let away = track_at(20, (25.0, -1.0), (25.0, 11.0), 2);
    let mut whole = board(Vec::new(), vec![away]);
    whole.zones.push(pour);
    let mut cut = whole.clone();
    cut.segments[0] = track_at(20, (10.0, -1.0), (10.0, 11.0), 2);
    let one = nets(&[1]);
    assert!(islands_match(&whole, &cut, &one), "a lone piece split");
    assert!(islands_match(&cut, &whole, &one), "two lone pieces joined");
}

#[test]
fn a_sub_nm_overlap_has_a_contact_point_even_if_the_marker_rounds_away() {
    // Squared distance 841/5 < 13², but the rounded foot (1, 0)
    // is 180 nm² from the centre of the disc.
    let a = Shape::Capsule {
        a: PointNm::new(-2, -1),
        b: PointNm::new(2, 1),
        radius: 7,
    };
    let b = Shape::Disc {
        center: PointNm::new(-5, 12),
        radius: 6,
    };
    assert!(a.overlaps(&b));
    assert!(!contact_points(&a, &b).unwrap().is_empty());
}

// ---- one reading of a zone's copper (#4266) --------------------------------

/// A pad of net 1 at the origin under a solid zone of net 1 drawn with
/// `outline` (mm).
fn pad_under(outline: Vec<Point>) -> (PcbBoard, BTreeSet<u32>) {
    let mut board = board(vec![pad_at(1, 0.0, 0.0, 1.0, 1)], Vec::new());
    let mut zone = crate::tool_fixture::zone(900, 1, "solid", (0.0, 0.0, 1.0, 1.0));
    zone.outline = outline;
    board.zones.push(zone);
    (board, nets(&[1]))
}

/// A star of radius 40 round the pad: the pad sits in its centre, enclosed
/// twice and clear of every edge. The copper the Gerbers write covers it,
/// so loop removal and ring removal see the pad on the zone.
#[test]
fn a_pad_in_a_self_crossing_zones_centre_is_on_the_zone() {
    let star = (0..5)
        .map(|k| {
            let angle = (90.0 + 144.0 * f64::from(k)).to_radians();
            Point::new(40.0 * angle.cos(), 40.0 * angle.sin())
        })
        .collect();
    let (board, nets) = pad_under(star);
    let graph = net_graph(&board, &nets).expect("a graph");
    assert_eq!(graph.nodes.len(), 1, "the pad");
    assert!(graph.on_zone[0]);
}

/// A zone whose corners all lie on one line holds no copper: the pad its
/// edges run through is not on a zone.
#[test]
fn a_zone_with_no_area_holds_no_pad() {
    let line = vec![
        Point::new(-5.0, 0.0),
        Point::new(0.0, 0.0),
        Point::new(5.0, 0.0),
    ];
    let (board, nets) = pad_under(line);
    let graph = net_graph(&board, &nets).expect("a graph");
    assert!(!graph.on_zone[0]);
}

/// #4382: two pads joined by a track and by a pour strip along the board
/// edge. Without the edge gap the strip keeps them joined when the track
/// goes; with a gap wider than the strip, the strip is not copper and the
/// track's removal cuts pad 2 off.
#[test]
fn the_island_check_reads_pours_with_their_edge_gap() {
    let mut board = board(
        vec![pad_at(1, 0.0, 0.0, 1.0, 1), pad_at(2, 10.0, 0.0, 1.0, 1)],
        vec![track_at(10, (0.0, 0.0), (10.0, 0.0), 1)],
    );
    board.outline = vec![
        Point::new(-1.0, -1.0),
        Point::new(11.0, -1.0),
        Point::new(11.0, 5.0),
        Point::new(-1.0, 5.0),
    ];
    // From the outline's edge up to y = -0.3, under both pads.
    board.zones = vec![crate::tool_fixture::zone(
        50,
        1,
        signex_types::zone_pour::POUR_FILL,
        (-1.0, -1.0, 11.0, -0.3),
    )];
    let graph = net_graph(&board, &nets(&[1])).unwrap();
    let track = graph.index_of(ItemRef::Track(Uuid::from_u128(10))).unwrap();
    let removed: BTreeSet<usize> = [track].into_iter().collect();
    assert!(
        graph.keeps_islands(&board, &removed).kept,
        "the strip joins them"
    );
    let gaps = EdgeGaps::of_pours(&board, |_, _| 800_000);
    let check = graph.keeps_islands_keeping_edges(&board, &removed, &gaps);
    assert!(!check.kept, "0.8 mm from the edge takes the 0.7 mm strip");
}

/// #4382 (gloss): the same two pads and strip, the track glossed away. With
/// no edge gap the strip still joins the pads, so the boards match; with
/// the 0.8 mm gap the strip is no copper and the gloss cuts pad 2 off.
#[test]
fn islands_match_reads_pours_with_their_edge_gap() {
    let mut before = board(
        vec![pad_at(1, 0.0, 0.0, 1.0, 1), pad_at(2, 10.0, 0.0, 1.0, 1)],
        vec![track_at(10, (0.0, 0.0), (10.0, 0.0), 1)],
    );
    before.outline = vec![
        Point::new(-1.0, -1.0),
        Point::new(11.0, -1.0),
        Point::new(11.0, 5.0),
        Point::new(-1.0, 5.0),
    ];
    before.zones = vec![crate::tool_fixture::zone(
        50,
        1,
        signex_types::zone_pour::POUR_FILL,
        (-1.0, -1.0, 11.0, -0.3),
    )];
    let mut after = before.clone();
    after.segments.clear();
    let one = nets(&[1]);
    assert!(islands_match(&before, &after, &one), "the strip joins them");
    let gaps = EdgeGaps::of_pours(&before, |_, _| 800_000);
    assert!(
        !islands_match_keeping_edges(&before, &after, &one, &gaps),
        "0.8 mm from the edge takes the 0.7 mm strip"
    );
}
