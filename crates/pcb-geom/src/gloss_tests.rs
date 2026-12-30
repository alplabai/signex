use signex_types::corner::CornerMode;
use signex_types::pcb::{DrillDef, PadType, Point};

use super::*;
use crate::tool_fixture::{clearance, empty_board, pad_part, track, via};

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

/// A net-1 route bent at (5, 0): (0, 0) to (5, 0), then up to (5, 5).
fn board() -> PcbBoard {
    let mut board = empty_board();
    board.segments.push(track(1, (0.0, 0.0), (5.0, 0.0), 1));
    board.segments.push(track(2, (5.0, 0.0), (5.0, 5.0), 1));
    board
}

fn both() -> BTreeSet<Uuid> {
    [id(1), id(2)].into()
}

#[test]
fn a_free_corner_is_cut_into_one_straight_track() {
    let glossed = gloss(&board(), &both(), clearance);
    assert_eq!(glossed.removed, [id(2)]);
    assert_eq!(glossed.replaced.len(), 1);
    let kept = &glossed.replaced[0];
    assert_eq!(kept.uuid, id(1));
    assert_eq!(
        (kept.start, kept.end),
        (Point::new(0.0, 0.0), Point::new(5.0, 5.0))
    );
    assert_eq!((kept.net, kept.width), (1, 0.25));
}

#[test]
fn a_cut_that_would_crowd_another_net_is_not_made() {
    let mut board = board();
    board.vias.push(via(9, (2.5, 2.5), 0.6, 2));
    assert!(gloss(&board, &both(), clearance).is_empty());
}

#[test]
fn a_corner_on_a_via_or_where_a_third_track_meets_stays() {
    let mut on_via = board();
    on_via.vias.push(via(9, (5.0, 0.0), 0.6, 1));
    assert!(gloss(&on_via, &both(), clearance).is_empty());

    let mut tee = board();
    tee.segments.push(track(3, (5.0, 0.0), (9.0, 0.0), 1));
    assert!(gloss(&tee, &both(), clearance).is_empty());
}

#[test]
fn only_selected_tracks_are_glossed() {
    let one: BTreeSet<Uuid> = [id(1)].into();
    assert!(gloss(&board(), &one, clearance).is_empty());
}

#[test]
fn a_three_leg_run_glosses_down_to_one_track() {
    let mut board = board();
    board.segments.push(track(3, (5.0, 5.0), (10.0, 5.0), 1));
    let all: BTreeSet<Uuid> = [id(1), id(2), id(3)].into();
    let glossed = gloss(&board, &all, clearance);
    assert_eq!(glossed.removed.len(), 2);
    assert_eq!(glossed.replaced.len(), 1);
    let kept = &glossed.replaced[0];
    let ends = [kept.start, kept.end];
    assert!(ends.contains(&Point::new(0.0, 0.0)) && ends.contains(&Point::new(10.0, 5.0)));
}

#[test]
fn a_cut_that_would_strand_a_branch_or_via_on_the_route_is_not_made() {
    // A net-1 branch ending in the middle of the first leg.
    let mut branch = board();
    branch.segments.push(track(3, (2.0, 0.0), (2.0, -4.0), 1));
    assert!(gloss(&branch, &both(), clearance).is_empty());

    // A net-1 via sitting on the second leg.
    let mut on_leg = board();
    on_leg.vias.push(via(9, (5.0, 3.0), 0.6, 1));
    assert!(gloss(&on_leg, &both(), clearance).is_empty());

    // A branch at the far end stays joined: the cut is made.
    let mut far = board();
    far.segments.push(track(3, (5.0, 5.0), (9.0, 5.0), 1));
    assert_eq!(gloss(&far, &both(), clearance).removed, [id(2)]);
}

/// Weak gloss (#3498) under the corner rule `frozen`, the tracks laid with
/// `laid`.
fn weak(frozen: CornerMode, laid: &[(u128, CornerMode)]) -> GlossRules {
    GlossRules {
        directions: Some(GlossDirections {
            frozen,
            per_track: laid.iter().map(|&(n, mode)| (id(n), mode)).collect(),
        }),
        ..GlossRules::default()
    }
}

/// Strict routing gloss with edge clearance `edge` nm for every net.
fn strict(edge: i64) -> GlossRules {
    GlossRules {
        strict: Some(StrictGloss {
            edge: Default::default(),
            widest_edge: edge,
        }),
        ..GlossRules::default()
    }
}

/// #3498: Weak keeps the corner rule exactly in nm. The diagonal of the bend
/// is 45°: refused under 90°, cut under 45°; a corner a micron off the
/// diagonal is refused under 45°.
#[test]
fn weak_keeps_the_frozen_corner_rule_exactly_in_nm() {
    let ortho = weak(CornerMode::Ortho90, &[]);
    assert!(gloss_with(&board(), &both(), clearance, &ortho).is_empty());
    let diagonal = weak(CornerMode::Angle45End, &[]);
    assert_eq!(
        gloss_with(&board(), &both(), clearance, &diagonal).removed,
        [id(2)]
    );
    let mut off = board();
    off.segments[1].end = Point::new(5.0, 4.999);
    assert!(gloss_with(&off, &both(), clearance, &diagonal).is_empty());
    assert_eq!(
        gloss_with(&board(), &both(), clearance, &GlossRules::default()),
        gloss(&board(), &both(), clearance),
        "the board tool's rules are today's gloss"
    );
}

/// #3498: Weak refuses a cut whose joined track turns back sharper than 90°
/// on the track ending where it ends (a U shape).
#[test]
fn weak_refuses_a_turn_sharper_than_90_at_either_end() {
    let mut u = board();
    u.segments.push(track(3, (5.0, 5.0), (0.0, 5.0), 1));
    let upper: BTreeSet<Uuid> = [id(2), id(3)].into();
    let rules = weak(CornerMode::Angle45End, &[]);
    assert!(gloss_with(&u, &upper, clearance, &rules).is_empty());
    assert!(
        !gloss(&u, &upper, clearance).is_empty(),
        "the board tool still cuts it"
    );
}

/// #3498: a joined track keeps the strictest rule of every track merged into
/// it. Tracks 1 (any angle) and 2 (90°) join straight; the kept track then
/// carries 90°, so the bend to track 3 (any angle) is not cut.
#[test]
fn weak_kept_track_carries_the_strictest_rule() {
    let mut run = empty_board();
    run.segments.push(track(1, (0.0, 0.0), (5.0, 0.0), 1));
    run.segments.push(track(2, (5.0, 0.0), (10.0, 0.0), 1));
    run.segments.push(track(3, (10.0, 0.0), (10.0, 5.0), 1));
    let all: BTreeSet<Uuid> = [id(1), id(2), id(3)].into();
    let laid = [
        (1, CornerMode::FreeAngle),
        (2, CornerMode::Ortho90),
        (3, CornerMode::FreeAngle),
    ];
    let rules = weak(CornerMode::FreeAngle, &laid);
    let glossed = gloss_with(&run, &all, clearance, &rules);
    assert_eq!(glossed.removed, [id(2)]);
    assert_eq!(glossed.replaced.len(), 1);
    let kept = &glossed.replaced[0];
    assert_eq!(
        (kept.start, kept.end),
        (Point::new(0.0, 0.0), Point::new(10.0, 0.0))
    );
}

/// #3498 m1: a free pad or the end of a copper arc at the corner pins it.
#[test]
fn a_free_pad_and_an_arc_end_pin_a_corner() {
    let mut on_pad = board();
    let mut pad = pad_part(40, (0.0, 0.0), 0.6, 1).pads[0].clone();
    pad.position = Point::new(5.0, 0.0);
    on_pad.free.pads.push(pad);
    assert!(gloss(&on_pad, &both(), clearance).is_empty());

    let mut on_arc = board();
    on_arc.free.arcs.push(signex_types::pcb_arc::TrackArc {
        uuid: id(50),
        start: Point::new(5.0, 0.0),
        mid: Point::new(6.0, -1.0),
        end: Point::new(7.0, 0.0),
        width: 0.25,
        layer: "TopCopper".into(),
        net: 1,
        locked: false,
        end_cap: Default::default(),
    });
    assert!(gloss(&on_arc, &both(), clearance).is_empty());
}

/// #3498 m3: tracks of unlike attributes do not merge.
#[test]
fn unlike_attributes_or_unknown_columns_do_not_merge() {
    let mut unlike = board();
    unlike.segments[1].attributes.tented_top = true;
    assert!(gloss(&unlike, &both(), clearance).is_empty());
}

/// #3498 M3: strict gloss refuses a cut whose joined track would touch
/// copper of its net that neither track touched (a track across the
/// diagonal); the board tool still cuts it.
#[test]
fn a_cut_that_adds_a_same_net_contact_is_refused() {
    let mut across = board();
    across.segments.push(track(3, (2.5, 2.5), (1.0, 4.0), 1));
    assert!(gloss_with(&across, &both(), clearance, &strict(0)).is_empty());
    assert_eq!(gloss(&across, &both(), clearance).removed, [id(2)]);
}

/// #3498 M2 and minor 2: on an L-shaped board the diagonal crosses the
/// outline at the inner corner: strict gloss refuses it even with no edge
/// clearance written (0); the board tool still cuts.
#[test]
fn a_chord_touching_the_outline_with_no_edge_rule_is_refused() {
    let mut l_board = board();
    let corners = [
        (-1.0, -1.0),
        (6.0, -1.0),
        (6.0, 6.0),
        (4.0, 6.0),
        (4.0, 1.0),
        (-1.0, 1.0),
    ];
    l_board.outline = corners.map(|(x, y)| Point::new(x, y)).to_vec();
    assert!(gloss_with(&l_board, &both(), clearance, &strict(0)).is_empty());
    assert!(!gloss(&l_board, &both(), clearance).is_empty());
}

/// #3498 M2: an unplated hole listing no copper layer blocks a chord on the
/// other side too.
#[test]
fn an_npth_hole_blocks_a_chord_on_both_sides() {
    let mut below = board();
    for track in &mut below.segments {
        track.layer = "BottomCopper".into();
    }
    let mut hole = pad_part(60, (2.5, 2.5), 0.8, 0);
    hole.pads[0].pad_type = PadType::NpThru;
    hole.pads[0].layers.clear();
    below.footprints.push(hole);
    assert!(gloss_with(&below, &both(), clearance, &strict(0)).is_empty());
    assert!(!gloss(&below, &both(), clearance).is_empty());
}

/// #3547 item 1: a mounting hole placed as a free pad (unplated, no copper
/// layer) under the chord blocks it in strict gloss, on either side, as a
/// footprint's hole does; the board tool still cuts.
#[test]
fn a_free_pad_npth_hole_blocks_a_chord_on_both_sides() {
    for layer in ["TopCopper", "BottomCopper"] {
        let mut holed = board();
        for track in &mut holed.segments {
            track.layer = layer.into();
        }
        let mut hole = pad_part(90, (0.0, 0.0), 0.8, 0).pads[0].clone();
        hole.position = Point::new(2.5, 2.5);
        hole.pad_type = PadType::NpThru;
        hole.layers.clear();
        holed.free.pads.push(hole);
        assert!(
            gloss_with(&holed, &both(), clearance, &strict(0)).is_empty(),
            "{layer}"
        );
        // The board tool's own mode pins on the frame's side because
        // pad_layers gives a copper-less pad its frame side (copper.rs:304);
        // far side only, as the footprint-hole test.
        if layer == "BottomCopper" {
            assert!(!gloss(&holed, &both(), clearance).is_empty(), "{layer}");
        }
    }
}

/// #3573 (#3547 nit 9): a bare unplated pad smaller than its drill blocks
/// as wide as its drill, as the DRC measures the hole. The 0.2 mm pad sits
/// 0.71 mm off the chord: clear by its size and by a 0.2 mm drill, blocked
/// by a 2 mm drill.
#[test]
fn an_npth_pad_smaller_than_its_drill_blocks_as_its_drill() {
    for (drill, blocked) in [(0.2, false), (2.0, true)] {
        let mut holed = board();
        let mut hole = pad_part(60, (3.0, 2.0), 0.2, 0);
        hole.pads[0].pad_type = PadType::NpThru;
        hole.pads[0].layers.clear();
        hole.pads[0].drill = Some(DrillDef {
            diameter: drill,
            shape: String::new(),
            slot: None,
        });
        holed.footprints.push(hole);
        let glossed = gloss_with(&holed, &both(), clearance, &strict(0));
        assert_eq!(glossed.is_empty(), blocked, "drill {drill}");
    }
}

/// #3580 item 14: a drill slot that is faulty (shorter than its drill) or
/// not a number still blocks, as the disc of its drill.
#[test]
fn an_npth_pad_with_a_faulty_slot_blocks_as_its_drill_disc() {
    use signex_types::pcb_drill_slot::DrillSlot;
    for slot in [
        DrillSlot {
            length: 1.0,
            rotation: 0.0,
        },
        DrillSlot {
            length: f64::NAN,
            rotation: 0.0,
        },
    ] {
        let mut holed = board();
        let mut hole = pad_part(60, (3.0, 2.0), 0.2, 0);
        hole.pads[0].pad_type = PadType::NpThru;
        hole.pads[0].layers.clear();
        hole.pads[0].drill = Some(DrillDef {
            diameter: 2.0,
            shape: String::new(),
            slot: Some(slot),
        });
        holed.footprints.push(hole);
        assert!(
            gloss_with(&holed, &both(), clearance, &strict(0)).is_empty(),
            "slot {slot:?}"
        );
    }
}

/// #3547 item 6: a free pad of no net at the corner pins it by itself. The
/// pad is no copper of the route's net, so nothing else refuses the cut:
/// with no free pad the corner is cut.
#[test]
fn a_free_pad_of_no_net_at_the_corner_pins_it() {
    let mut on_pad = board();
    let mut pad = pad_part(40, (0.0, 0.0), 0.6, 0).pads[0].clone();
    pad.position = Point::new(5.0, 0.0);
    on_pad.free.pads.push(pad);
    assert!(gloss(&on_pad, &both(), clearance).is_empty());
    assert_eq!(gloss(&board(), &both(), clearance).removed, [id(2)]);
}

/// #3547 item 6: the end of a copper arc of no net at the corner makes it a
/// three-way meeting: no cut. The arc is no copper of the route's net and
/// lies clear of the chord, so only the end count refuses it.
#[test]
fn an_arc_end_of_no_net_at_the_corner_pins_it() {
    let mut on_arc = board();
    on_arc.free.arcs.push(signex_types::pcb_arc::TrackArc {
        uuid: id(50),
        start: Point::new(5.0, 0.0),
        mid: Point::new(6.0, -1.0),
        end: Point::new(7.0, 0.0),
        width: 0.25,
        layer: "TopCopper".into(),
        net: 0,
        locked: false,
        end_cap: Default::default(),
    });
    assert!(gloss(&on_arc, &both(), clearance).is_empty());
}

/// #3498 review: a route's start in free space is a bend like any other:
/// the joined track may not turn back sharply on a track ending there, even
/// though the point is pinned. On a pad the tracks meet on copper: no turn.
#[test]
fn a_free_space_route_end_still_refuses_a_sharp_turn() {
    let mut start = board();
    start.segments.push(track(3, (0.0, 0.0), (5.0, 1.0), 1));
    let mut rules = weak(CornerMode::Angle45End, &[]);
    rules.pinned = vec![PointNm::new(0, 0)];
    assert!(gloss_with(&start, &both(), clearance, &rules).is_empty());
    let mut on_pad = start.clone();
    on_pad.footprints.push(pad_part(70, (0.0, 0.0), 1.0, 1));
    assert_eq!(
        gloss_with(&on_pad, &both(), clearance, &rules).removed,
        [id(2)]
    );
}

/// #3498 review: a copper arc ending at a joined track's end counts for the
/// sharp-turn rule, by the way it leaves (towards its middle).
#[test]
fn an_arc_ending_at_the_joined_end_counts_for_the_turn() {
    let mut with_arc = board();
    with_arc.free.arcs.push(signex_types::pcb_arc::TrackArc {
        uuid: id(80),
        start: Point::new(0.0, 0.0),
        mid: Point::new(3.0, 1.5),
        end: Point::new(4.0, 4.0),
        width: 0.25,
        layer: "TopCopper".into(),
        net: 1,
        locked: false,
        end_cap: Default::default(),
    });
    let rules = weak(CornerMode::Angle45End, &[]);
    assert!(gloss_with(&with_arc, &both(), clearance, &rules).is_empty());
}

/// #3498 MJ1: each joined track keeps its own net's and layer's edge
/// clearance: a rule for net 1 on the bottom layer only does not hold a
/// top track; one for net 1 on the top layer does.
#[test]
fn a_joined_track_keeps_its_own_nets_and_layers_edge_clearance() {
    let mut boxed = board();
    let corners = [(-1.0, -1.0), (6.0, -1.0), (6.0, 6.0), (-1.0, 6.0)];
    boxed.outline = corners.map(|(x, y)| Point::new(x, y)).to_vec();
    let top = 1 << crate::layer_bit(signex_types::pcb_layer::CopperLayer::Top);
    let bottom = 1 << crate::layer_bit(signex_types::pcb_layer::CopperLayer::Bottom);
    let edge = |net: u32, layers: u32| GlossRules {
        strict: Some(StrictGloss {
            edge: [((net, layers), 2_000_000)].into_iter().collect(),
            widest_edge: 0,
        }),
        ..GlossRules::default()
    };
    assert!(gloss_with(&boxed, &both(), clearance, &edge(1, top)).is_empty());
    assert!(!gloss_with(&boxed, &both(), clearance, &edge(1, bottom)).is_empty());
    assert!(!gloss_with(&boxed, &both(), clearance, &edge(2, top)).is_empty());
}

/// #4416 review: an older oval drill with no exact slot runs along its
/// 3 x 1 mm pad, as the drill file, the fill and the DRC cut it, not a
/// disc of its 1 mm width.
#[test]
fn a_bare_oval_drill_with_no_slot_cuts_along_its_pad() {
    let mut part = pad_part(60, (2.5, 2.5), 1.0, 0);
    let hole = &mut part.pads[0];
    hole.pad_type = PadType::NpThru;
    hole.layers.clear();
    hole.size = Point::new(3.0, 1.0);
    hole.drill = Some(DrillDef {
        diameter: 1.0,
        shape: "oval".into(),
        slot: None,
    });
    let cut = drill_cut(&part, &part.pads[0]).expect("a drill");
    assert!(matches!(cut, Shape::Capsule { .. }), "{cut:?}");
    let drawn = crate::drill_slot::pad_hole_shape(&part, &part.pads[0]);
    assert_eq!(Some(cut), drawn.expect("a hole"));
}
