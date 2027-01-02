//! #4540: a pour that holds its source file's fill fills with that copper
//! as it is, the full fill and a refill alike, and clears the pours filled
//! after it; `source_fills_touched` names the marked pours an edit reaches.

use super::*;
use crate::tool_fixture::{empty_board, track, zone};
use crate::units::PointNm;
use crate::zone_fill::{ZoneFills, zone_fills, zone_fills_after};
use signex_types::pcb::Point;
use signex_types::zone_pour::POUR_FILL;

const MM: i64 = 1_000_000;

fn pour(n: u128, net: u32, priority: u32, rect: (f64, f64, f64, f64)) -> Zone {
    Zone {
        priority,
        clearance: 0.2,
        ..zone(n, net, POUR_FILL, rect)
    }
}

fn ring(points: &[(f64, f64)]) -> Vec<Point> {
    points.iter().map(|&(x, y)| Point::new(x, y)).collect()
}

/// A stored fill unlike anything the pour would compute: a clockwise
/// triangle with a clockwise square hole (the file's winding), and a piece
/// of two corners, which holds no copper.
fn stored() -> Vec<SourceFillPiece> {
    vec![
        SourceFillPiece {
            outline: ring(&[(1.0, 1.0), (1.0, 9.0), (9.0, 1.0)]),
            holes: vec![ring(&[(2.0, 2.0), (2.0, 3.0), (3.0, 3.0), (3.0, 2.0)])],
        },
        SourceFillPiece {
            outline: ring(&[(0.0, 0.0), (1.0, 1.0)]),
            holes: Vec::new(),
        },
    ]
}

fn nm(points: &[(i64, i64)]) -> Vec<PointNm> {
    points
        .iter()
        .map(|&(x, y)| PointNm::new(x * MM, y * MM))
        .collect()
}

/// A net-1 pour over (0,0)..(10,10) holding [`stored`], and a net-2 track
/// far off it.
fn marked_board() -> PcbBoard {
    let mut board = empty_board();
    let mut marked = pour(1, 1, 0, (0.0, 0.0, 10.0, 10.0));
    marked.source_fill = Some(stored());
    board.zones.push(marked);
    board
        .segments
        .push(track(20, (30.0, 30.0), (40.0, 30.0), 2));
    board
}

fn with_track_at(board: &PcbBoard, from: (f64, f64), to: (f64, f64)) -> PcbBoard {
    let mut after = board.clone();
    after.segments[0].start = Point::new(from.0, from.1);
    after.segments[0].end = Point::new(to.0, to.1);
    after
}

fn area_of(fills: &ZoneFills, index: usize) -> f64 {
    fills.of(index).map_or(0.0, |fill| fill.area_mm2())
}

#[test]
fn a_marked_pour_fills_with_its_stored_copper_as_it_is_wound_as_a_fill() {
    let board = marked_board();
    let fills = zone_fills(&board);
    let fill = fills.of(0).expect("the stored copper is the fill");
    let want = Polygon::new(
        nm(&[(1, 9), (1, 1), (9, 1)]),
        vec![nm(&[(2, 3), (3, 3), (3, 2), (2, 2)])],
    );
    assert_eq!(fill.pieces.len(), 1, "the two-corner piece holds nothing");
    let got = &fill.pieces[0];
    assert!(twice_signed_area(&got.outer) > 0, "outer ring reversed");
    assert!(twice_signed_area(&got.holes[0]) < 0, "hole reversed");
    assert_eq!(got.twice_area(), want.twice_area());
    assert!(fill.islands.is_empty());
    assert_eq!(fills.source_fills(), &[Uuid::from_u128(1)]);
    assert!(fills.failed_fills().is_empty());
}

/// Copper of another net in the pour does not cut the stored fill: it is
/// used as it is until the pour fills here.
#[test]
fn other_copper_in_a_marked_pour_leaves_the_stored_fill_as_it_is() {
    let board = marked_board();
    let crossed = with_track_at(&board, (0.0, 5.0), (10.0, 5.0));
    assert_eq!(zone_fills(&crossed).of(0), zone_fills(&board).of(0));
    let mut computed = crossed.clone();
    computed.zones[0].source_fill = None;
    assert!(zone_fills(&computed).source_fills().is_empty());
    assert!(area_of(&zone_fills(&computed), 0) > 0.0);
    assert_ne!(zone_fills(&computed).of(0), zone_fills(&crossed).of(0));
}

/// The stored copper clears a pour of another net filled after it, as a
/// computed fill would.
#[test]
fn a_later_pour_of_another_net_keeps_clear_of_the_stored_copper() {
    let mut board = marked_board();
    board.zones[0].priority = 2;
    board.zones.push(pour(2, 3, 1, (0.0, 0.0, 10.0, 10.0)));
    let beside = area_of(&zone_fills(&board), 1);
    let mut alone = board.clone();
    alone.zones[0].source_fill = Some(Vec::new());
    let whole = area_of(&zone_fills(&alone), 1);
    assert!(beside + 1.0 < whole, "{beside} of {whole} mm²");
}

#[test]
fn an_unfilled_or_shelved_marked_pour_holds_no_copper_and_is_not_listed() {
    let mut board = marked_board();
    board.zones[0].unfilled = true;
    let fills = zone_fills(&board);
    assert_eq!(fills.unfilled(0), Some(Unfilled::UntilRepour));
    assert!(fills.source_fills().is_empty());
    board.zones[0].unfilled = false;
    board.zones[0].shelved = true;
    let fills = zone_fills(&board);
    assert!(fills.of(0).is_none() && fills.source_fills().is_empty());
}

#[test]
fn a_stored_point_the_geometry_cannot_hold_fails_the_fill() {
    let mut board = marked_board();
    let mut pieces = stored();
    pieces[0].outline[1] = Point::new(f64::NAN, 1.0);
    board.zones[0].source_fill = Some(pieces);
    let fills = zone_fills(&board);
    assert_eq!(fills.unfilled(0), Some(Unfilled::Outline));
    assert_eq!(fills.failed_fills().len(), 1);
    assert!(fills.source_fills().is_empty());
}

/// A refill from an earlier version gives what a full fill gives, the
/// stored copper kept.
#[test]
fn a_refill_keeps_the_stored_copper_and_equals_the_full_fill() {
    let board = marked_board();
    let after = with_track_at(&board, (0.0, 5.0), (10.0, 5.0));
    let refilled = zone_fills_after(&board, &zone_fills(&board), &after);
    assert_eq!(refilled, zone_fills(&after));
    assert_eq!(refilled.source_fills(), &[Uuid::from_u128(1)]);
}

#[test]
fn laid_on_a_later_board_the_fills_keep_the_marked_pours() {
    let board = marked_board();
    let fills = zone_fills(&board);
    let mut later = board.clone();
    later
        .zones
        .insert(0, pour(9, 4, 0, (50.0, 50.0, 60.0, 60.0)));
    let laid = fills.laid_on(&later);
    assert_eq!(laid.source_fills(), &[Uuid::from_u128(1)]);
    assert_eq!(laid.of(1).map(|f| f.zone), Some(Uuid::from_u128(1)));
}

#[test]
fn copper_moved_far_from_a_marked_pour_touches_none() {
    let board = marked_board();
    let after = with_track_at(&board, (31.0, 30.0), (41.0, 30.0));
    assert!(source_fills_touched(&board, &after).is_empty());
    assert!(source_fills_touched(&board, &board).is_empty());
}

#[test]
fn copper_moved_through_a_marked_pour_touches_it() {
    let board = marked_board();
    let after = with_track_at(&board, (0.0, 5.0), (10.0, 5.0));
    assert_eq!(source_fills_touched(&board, &after), [Uuid::from_u128(1)]);
    // And back out: the old place is read too.
    assert_eq!(source_fills_touched(&after, &board), [Uuid::from_u128(1)]);
}

#[test]
fn a_lock_or_a_changed_stored_fill_touches_nothing() {
    let board = marked_board();
    let mut locked = board.clone();
    locked.zones[0].locked = true;
    assert!(source_fills_touched(&board, &locked).is_empty());
    let mut restored = board.clone();
    restored.zones[0].source_fill = Some(Vec::new());
    assert!(source_fills_touched(&board, &restored).is_empty());
}

#[test]
fn an_edit_of_the_marked_pour_or_of_a_zone_over_it_touches_it() {
    let board = marked_board();
    let mut reshaped = board.clone();
    reshaped.zones[0].outline[2] = Point::new(12.0, 10.0);
    assert_eq!(
        source_fills_touched(&board, &reshaped),
        [Uuid::from_u128(1)]
    );

    let mut beside = board.clone();
    beside.zones.push(pour(2, 3, 0, (50.0, 50.0, 60.0, 60.0)));
    let mut far = beside.clone();
    far.zones[1].clearance = 0.5;
    assert!(source_fills_touched(&beside, &far).is_empty(), "far away");
    let mut over = beside.clone();
    over.zones[1].outline = zone(2, 3, POUR_FILL, (5.0, 5.0, 60.0, 60.0)).outline;
    assert_eq!(source_fills_touched(&beside, &over), [Uuid::from_u128(1)]);
}

/// A named edit of a board.
type BoardEdit = (&'static str, fn(&mut PcbBoard));

/// #4575: what the fill does not read reaches no marked pour: a DRC
/// waiver, a room, a dimension, a guide, a grid and a layer colour.
#[test]
fn a_change_the_fill_does_not_read_touches_no_marked_pour() {
    use signex_types::pcb::{Room, RoomOutline};
    use signex_types::pcb_dimension::BoardDimension;
    use signex_types::pcb_layer::{CopperLayer, PcbLayer};
    use signex_types::pcb_options::{BoardGrid, BoardGuide, DrcWaiver, GuideKind, MARK_COLORS};
    let board = marked_board();
    let edits: [BoardEdit; 6] = [
        ("grid", |b| {
            b.options.grids.push(BoardGrid {
                uuid: Uuid::from_u128(93),
                name: "fine".into(),
                step_mm: 0.1,
                origin: Point::new(0.0, 0.0),
                color: MARK_COLORS[1],
                components: true,
                non_components: true,
            })
        }),
        ("waiver", |b| {
            b.options.drc_waivers.push(DrcWaiver {
                key: "k".into(),
                rule: "builtin::clearance".into(),
                note: String::new(),
                fingerprint: String::new(),
                author: String::new(),
            })
        }),
        ("room", |b| {
            let outline = RoomOutline::Rect {
                x_mm: 0.0,
                y_mm: 0.0,
                w_mm: 10.0,
                h_mm: 10.0,
            };
            let room = Room::drawn(Uuid::from_u128(90), "r".into(), "#A058C8", outline);
            b.rooms.push(room);
        }),
        ("dimension", |b| {
            let (start, end) = (Point::new(0.0, 5.0), Point::new(10.0, 5.0));
            let dimension = BoardDimension::new(Uuid::from_u128(91), start, end, 3.0);
            b.free.dimensions.push(dimension);
        }),
        ("guide", |b| {
            let at = Point::new(5.0, 0.0);
            let guide = BoardGuide::new(Uuid::from_u128(92), GuideKind::Vertical, at);
            b.options.guides.push(guide);
        }),
        ("layer colour", |b| {
            let top = PcbLayer::Copper(CopperLayer::Top);
            b.options.set_layer_color(top, Some(MARK_COLORS[0]));
        }),
    ];
    for (what, edit) in edits {
        let mut after = board.clone();
        edit(&mut after);
        assert_ne!(board, after, "{what}");
        assert!(source_fills_touched(&board, &after).is_empty(), "{what}");
    }
}

/// A change every pour reads reaches every marked pour, the others not
/// being marked.
#[test]
fn a_board_wide_change_touches_every_marked_pour_and_only_those() {
    let mut board = marked_board();
    board.zones.push(pour(2, 3, 0, (50.0, 50.0, 60.0, 60.0)));
    let mut after = board.clone();
    after.outline = ring(&[(-5.0, -5.0), (70.0, -5.0), (70.0, 70.0), (-5.0, 70.0)]);
    assert_eq!(source_fills_touched(&board, &after), [Uuid::from_u128(1)]);
    board.zones[0].source_fill = None;
    after.zones[0].source_fill = None;
    assert!(source_fills_touched(&board, &after).is_empty());
}
