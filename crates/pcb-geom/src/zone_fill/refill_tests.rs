//! #3957: a refill gives the same fills as filling the whole board, and the
//! set of pours it fills again holds each rule's pours. Real boards are in
//! `signex-engine`'s `tests/routing/zone_refill_corpus.rs`: per PR the fixed
//! routing boards and three parts of one corpus board, and an `#[ignore]`d
//! release test sampling eight parts of every routing corpus board.

use super::*;
use crate::tool_fixture::{empty_board, pad_part, track, zone};
use crate::zone_fill::affected::{by_net, by_overlap, close_over_fill_order};
use crate::zone_fill::changes::changes;
use crate::zone_fill::zone_fills;
use signex_types::pcb::{Point, Zone};
use signex_types::zone_pour::POUR_FILL;

fn pour(n: u128, net: u32, priority: u32, rect: (f64, f64, f64, f64)) -> Zone {
    Zone {
        priority,
        clearance: 0.2,
        ..zone(n, net, POUR_FILL, rect)
    }
}

/// `board` with the footprint `n` at `at`.
fn moved(board: &PcbBoard, n: u128, at: (f64, f64)) -> PcbBoard {
    let mut after = board.clone();
    for fp in &mut after.footprints {
        if fp.uuid == uuid::Uuid::from_u128(n) {
            fp.position = Point::new(at.0, at.1);
        }
    }
    after
}

/// The refill of `after` from `before` equals its full fill; the pours it
/// fills again.
fn refilled(before: &PcbBoard, after: &PcbBoard) -> BTreeSet<usize> {
    let full = zone_fills(after);
    assert_eq!(zone_fills_after(before, &zone_fills(before), after), full);
    zones_affected_by(before, after).expect("only copper moved")
}

/// The fills of `after` refilled from `before` with only the pours `set`.
fn refilled_with(before: &PcbBoard, after: &PcbBoard, set: &BTreeSet<usize>) -> ZoneFills {
    refill(before, &zone_fills(before), after, set).expect("the fills of every kept pour")
}

/// [`refill_on`] with one worker.
fn refill(
    before: &PcbBoard,
    before_fills: &ZoneFills,
    after: &PcbBoard,
    set: &BTreeSet<usize>,
) -> Option<ZoneFills> {
    refill_on(
        before,
        before_fills,
        after,
        set,
        &EdgeGaps::none(),
        &OneWorker,
    )?
    .ok()
}

/// A net-1 pour over (0,0)..(10,10) and a net-3 part far off it.
fn one_pour() -> PcbBoard {
    let mut board = empty_board();
    board.zones.push(pour(1, 1, 0, (0.0, 0.0, 10.0, 10.0)));
    board.footprints.push(pad_part(10, (30.0, 30.0), 1.0, 3));
    board
}

#[test]
fn a_move_far_from_every_pour_fills_none_again() {
    let board = one_pour();
    assert!(refilled(&board, &moved(&board, 10, (31.0, 30.0))).is_empty());
}

#[test]
fn rule_a_a_part_moved_onto_and_off_a_pour_of_another_net_fills_it_again() {
    let board = one_pour();
    let on = moved(&board, 10, (5.0, 5.0));
    assert_ne!(zone_fills(&on), zone_fills(&board), "the pad cuts the fill");
    assert_eq!(refilled(&board, &on), BTreeSet::from([0]), "onto");
    assert_eq!(refilled(&on, &board), BTreeSet::from([0]), "off");
    let changes = changes(&board, &on).expect("only copper moved");
    assert_eq!(by_overlap(&on, &changes), BTreeSet::from([0]));
    assert!(by_net(&on, &changes).is_empty(), "net 3 has no pour");
}

#[test]
fn rule_a_a_moved_track_fills_the_pour_it_crosses_again() {
    let mut board = one_pour();
    board.segments.push(track(20, (20.0, 5.0), (25.0, 5.0), 3));
    let mut after = board.clone();
    after.segments[0] = track(20, (2.0, 5.0), (8.0, 5.0), 3);
    assert_eq!(refilled(&board, &after), BTreeSet::from([0]));
}

/// A pad of the pour's net 0.6 mm off its edge: outside the reach the
/// clearance gives, inside the 1 mm air gap of its thermal relief.
#[test]
fn rule_b_a_pad_of_the_pours_net_just_off_it_fills_it_again() {
    let mut board = empty_board();
    board.zones.push(Zone {
        thermal_relief: true,
        thermal_gap: 1.0,
        thermal_width: 0.3,
        ..pour(1, 1, 0, (0.0, 0.0, 10.0, 10.0))
    });
    board.footprints.push(pad_part(10, (30.0, 5.0), 1.0, 1));
    let after = moved(&board, 10, (11.1, 5.0));
    assert_ne!(
        zone_fills(&after),
        zone_fills(&board),
        "the relief ring cuts the fill"
    );
    let changes = changes(&board, &after).expect("only copper moved");
    assert!(
        by_overlap(&after, &changes).is_empty(),
        "beyond the clearance"
    );
    assert_eq!(by_net(&after, &changes), BTreeSet::from([0]));
    assert_eq!(refilled(&board, &after), BTreeSet::from([0]));
    // Red check: without rule (b) the kept fill is wrong.
    let mut without_b = by_overlap(&after, &changes);
    close_over_fill_order(&after, &mut without_b);
    assert_ne!(
        refilled_with(&board, &after, &without_b),
        zone_fills(&after)
    );
}

/// Pour A (net 1, first in the fill order) is a strip; a net-3 pad cuts it
/// near its left end, and the piece left of the pad is below A's minimum
/// island area, so it goes. Pour B (net 2, after A) overlaps that end and
/// cleared A's fill there: it fills the freed copper, though the pad is
/// beyond B's reach.
fn island_case() -> (PcbBoard, PcbBoard) {
    let mut board = empty_board();
    board.zones.push(Zone {
        min_island_area: 3.0,
        neck_width: 0.0,
        ..pour(1, 1, 1, (0.0, 0.0, 20.0, 1.0))
    });
    board.zones.push(pour(2, 2, 0, (-5.0, 0.0, 0.5, 1.0)));
    board.footprints.push(pad_part(10, (30.0, 0.5), 2.0, 3));
    let after = moved(&board, 10, (2.0, 0.5));
    (board, after)
}

#[test]
fn rule_c_a_pour_cut_by_a_refilled_earlier_pour_fills_again() {
    let (board, after) = island_case();
    let (b_before, b_after) = (zone_fills(&board), zone_fills(&after));
    assert_ne!(b_before.of(1), b_after.of(1), "B takes the freed copper");
    let changes = changes(&board, &after).expect("only copper moved");
    let direct: BTreeSet<usize> = &by_overlap(&after, &changes) | &by_net(&after, &changes);
    assert_eq!(direct, BTreeSet::from([0]), "the pad reaches A alone");
    assert_eq!(refilled(&board, &after), BTreeSet::from([0, 1]));
    // Red check: without rule (c) B keeps its old fill.
    assert_ne!(refilled_with(&board, &after, &direct), b_after);
}

#[test]
fn rule_c_skips_a_later_pour_of_the_same_net() {
    let mut board = empty_board();
    board.zones.push(pour(1, 1, 1, (0.0, 0.0, 10.0, 10.0)));
    board.zones.push(pour(2, 1, 0, (5.0, 0.0, 20.0, 10.0)));
    let mut set = BTreeSet::from([0]);
    close_over_fill_order(&board, &mut set);
    assert_eq!(set, BTreeSet::from([0]));
    board.zones[1].net = 2;
    close_over_fill_order(&board, &mut set);
    assert_eq!(set, BTreeSet::from([0, 1]));
}

#[test]
fn a_change_every_pour_reads_fills_them_all() {
    let board = one_pour();
    let mut zone_moved = board.clone();
    zone_moved.zones[0].outline[2].x = 12.0;
    assert!(zones_affected_by(&board, &zone_moved).is_none(), "a zone");
    let mut edge = board.clone();
    edge.outline = vec![
        Point::new(-1.0, -1.0),
        Point::new(50.0, -1.0),
        Point::new(50.0, 50.0),
    ];
    assert!(zones_affected_by(&board, &edge).is_none(), "the outline");
    let mut reordered = board.clone();
    reordered
        .footprints
        .push(pad_part(40, (40.0, 40.0), 1.0, 3));
    let mut swapped = reordered.clone();
    swapped.footprints.swap(0, 1);
    assert!(
        zones_affected_by(&reordered, &swapped).is_none(),
        "another order"
    );
    assert_eq!(
        zone_fills_after(&board, &zone_fills(&board), &edge),
        zone_fills(&edge)
    );
}

/// Pour B clears pour A, which holds two parts of another net. A part moved
/// in A leaves the hole round the other as it was: B's refill takes that
/// hole as grown for the fill before, and keeps nothing of a ring that went.
#[test]
fn a_refill_grows_only_the_rings_the_edit_changed() {
    let mut board = empty_board();
    board.zones.push(pour(1, 1, 1, (0.0, 0.0, 20.0, 10.0)));
    board.zones.push(pour(2, 2, 0, (-5.0, -5.0, 25.0, 15.0)));
    board.footprints.push(pad_part(10, (5.0, 5.0), 1.0, 3));
    board.footprints.push(pad_part(11, (15.0, 5.0), 1.0, 3));
    let after = moved(&board, 10, (6.0, 5.0));
    let before_fills = zone_fills(&board);
    let after_fills = zone_fills_after(&board, &before_fills, &after);
    assert_eq!(after_fills, zone_fills(&after));

    let grown = |fills: &ZoneFills| -> Vec<_> {
        let layer = fills.grown.of(0);
        layer.into_values().flatten().collect()
    };
    let (was, is) = (grown(&before_fills), grown(&after_fills));
    assert_eq!((was.len(), is.len()), (3, 3), "A's border and two holes");
    let shared = (is.iter())
        .filter(|(_, area)| was.iter().any(|(_, old)| std::sync::Arc::ptr_eq(old, area)))
        .count();
    assert_eq!(shared, 2, "all but the hole round the moved part");
}

/// #4416: a bare unplated hole is no copper on the far side, but the pour
/// there clears its drill, so moving it onto the pour fills it again.
#[test]
fn rule_a_a_bare_hole_moved_onto_a_far_side_pour_fills_it_again() {
    let mut board = empty_board();
    board.zones.push(Zone {
        layer: "BottomCopper".into(),
        ..pour(1, 1, 0, (0.0, 0.0, 10.0, 10.0))
    });
    let mut part = pad_part(10, (30.0, 30.0), 1.0, 0);
    let hole = &mut part.pads[0];
    hole.pad_type = signex_types::pcb::PadType::NpThru;
    hole.layers.clear();
    hole.drill = Some(signex_types::pcb::DrillDef {
        diameter: 1.0,
        shape: String::new(),
        slot: None,
    });
    board.footprints.push(part);
    let on = moved(&board, 10, (5.0, 5.0));
    assert_ne!(
        zone_fills(&on),
        zone_fills(&board),
        "the drill cuts the fill"
    );
    assert_eq!(refilled(&board, &on), BTreeSet::from([0]), "onto");
    assert_eq!(refilled(&on, &board), BTreeSet::from([0]), "off");
}

/// A net-1 pour over (0,0)..(10,10) on `layer`, and at (30,30) an unplated
/// pad of no net listing both outer layers: a 1 mm pad, a `drill` mm drill.
fn unplated_outer(layer: &str, drill: f64) -> PcbBoard {
    let mut board = empty_board();
    board.zones.push(Zone {
        layer: layer.into(),
        ..pour(1, 1, 0, (0.0, 0.0, 10.0, 10.0))
    });
    let mut part = pad_part(10, (30.0, 30.0), 1.0, 0);
    let hole = &mut part.pads[0];
    hole.pad_type = signex_types::pcb::PadType::NpThru;
    hole.layers = vec!["TopCopper".into(), "BottomCopper".into()];
    hole.drill = Some(signex_types::pcb::DrillDef {
        diameter: drill,
        shape: String::new(),
        slot: None,
    });
    board.footprints.push(part);
    board
}

/// #4416: an unplated pad listing the outer layers has no copper on an
/// inner layer, but the inner pour clears its drill, so moving it onto the
/// pour fills it again.
#[test]
fn rule_a_an_unplated_pad_moved_onto_an_inner_pour_fills_it_again() {
    let board = unplated_outer("Inner1Copper", 1.0);
    let on = moved(&board, 10, (5.0, 5.0));
    assert_ne!(
        zone_fills(&on),
        zone_fills(&board),
        "the drill cuts the fill"
    );
    assert_eq!(refilled(&board, &on), BTreeSet::from([0]), "onto");
    assert_eq!(refilled(&on, &board), BTreeSet::from([0]), "off");
}

/// #4416: a 2.2 mm drill in a 1 mm pad 1.2 mm right of the pour: the pad's
/// box (0.7 mm off) is beyond the pour's reach, the drill's (0.1 mm off)
/// within it, and the drill and its clearance cut the fill.
#[test]
fn rule_a_a_drill_wider_than_its_pad_moved_next_to_a_pour_fills_it_again() {
    let board = unplated_outer("TopCopper", 2.2);
    let next = moved(&board, 10, (11.2, 5.0));
    assert_ne!(
        zone_fills(&next),
        zone_fills(&board),
        "the drill cuts the fill"
    );
    assert_eq!(refilled(&board, &next), BTreeSet::from([0]), "onto");
    assert_eq!(refilled(&next, &board), BTreeSet::from([0]), "off");
}

/// [`one_pour`] with the part's designator on top copper, set 25 mm off the
/// part so it sits on the pour while the pad stays far off it (#4383).
fn copper_designator(face: signex_types::pcb_text_face::BoardTextFace) -> PcbBoard {
    let mut board = one_pour();
    board.footprints[0]
        .properties
        .push(signex_types::property::PcbProperty {
            key: "Reference".into(),
            value: "U10".into(),
            position: Some(Point::new(-25.0, -25.0)),
            layer: Some("TopCopper".into()),
            font_size: Some(1.0),
            face,
            ..Default::default()
        });
    board
}

/// A designator on copper is copper the fill keeps clear of: moving it
/// fills the pour it sits on again (#4383).
#[test]
fn a_moved_copper_designator_fills_its_pour_again() {
    let board = copper_designator(Default::default());
    let after = moved(&board, 10, (31.0, 30.0));
    assert_ne!(
        zone_fills(&after),
        zone_fills(&board),
        "the text cuts the fill"
    );
    assert_eq!(refilled(&board, &after), BTreeSet::from([0]));
}

/// Glyphs landing on a designator after the board opened change its copper
/// though the part compares equal: the pour fills again (#4383).
#[test]
fn glyphs_landing_on_a_copper_designator_fill_its_pour_again() {
    const ROBOTO: &[u8] = include_bytes!("../../../signex-app/assets/fonts/Roboto-Regular.ttf");
    let face = crate::FaceBytes::checked(
        "assets/fonts/a.ttf",
        std::sync::Arc::new(ROBOTO.to_vec()),
        0,
    )
    .expect("a font");
    let before = copper_designator(signex_types::pcb_text_face::BoardTextFace {
        font: Some("Roboto".into()),
        ..Default::default()
    });
    let mut after = before.clone();
    let work = crate::glyph_work(&after, |_| crate::FaceLookup::Ready(&face));
    assert_eq!(work.updates.len(), 1, "the designator owes glyphs");
    crate::put_glyphs(&mut after, work.updates);
    assert_eq!(
        after.footprints, before.footprints,
        "the part compares equal"
    );
    assert_ne!(
        zone_fills(&after),
        zone_fills(&before),
        "the glyphs cut otherwise"
    );
    assert_eq!(
        zone_fills_after(&before, &zone_fills(&before), &after),
        zone_fills(&after)
    );
}

/// Glyphs landing on a silkscreen designator change no copper: the part
/// counts as kept and no pour fills again (#4383).
#[test]
fn glyphs_landing_on_a_silkscreen_designator_refill_nothing() {
    const ROBOTO: &[u8] = include_bytes!("../../../signex-app/assets/fonts/Roboto-Regular.ttf");
    let face = crate::FaceBytes::checked(
        "assets/fonts/a.ttf",
        std::sync::Arc::new(ROBOTO.to_vec()),
        0,
    )
    .expect("a font");
    let mut before = copper_designator(signex_types::pcb_text_face::BoardTextFace {
        font: Some("Roboto".into()),
        ..Default::default()
    });
    before.footprints[0].properties[0].layer = Some("TopSilkscreen".into());
    let mut after = before.clone();
    let work = crate::glyph_work(&after, |_| crate::FaceLookup::Ready(&face));
    assert_eq!(work.updates.len(), 1, "the designator owes glyphs");
    crate::put_glyphs(&mut after, work.updates);
    assert!(
        after.footprints[0].properties[0].glyphs().is_some(),
        "the glyphs landed"
    );
    assert!(refilled(&before, &after).is_empty(), "no pour fills again");
}

#[test]
fn fills_of_another_board_are_not_kept() {
    let board = one_pour();
    let after = moved(&board, 10, (31.0, 30.0));
    assert!(refill(&board, &ZoneFills::default(), &after, &BTreeSet::new()).is_none());
    assert_eq!(
        zone_fills_after(&board, &ZoneFills::default(), &after),
        zone_fills(&after)
    );
}
