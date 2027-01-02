//! #4139: the check of a board after an edit, started from the check of the
//! board before it, is the report a check in full gives.

use pcb_geom::ItemRef;
use serde_json::json;
use signex_types::pcb::{
    BoardText, ComponentType, LayerSizes, PadType, PcbBoard, Point, Segment, Via, Zone,
};

use super::tests::{board, footprint, id, pad, track, via};
use super::*;

const RULE: i64 = 200_000;
const TOP: &str = "TopCopper";
const INNER: &str = "Inner1Copper";

fn checked(earlier: Option<Earlier<'_>>, board: &PcbBoard, rules: &DrcRules) -> Checked {
    run_after(earlier, board, rules, &BodyModels::new(), &OneWorker).expect("every pour filled")
}

/// `after` checked from the check of `before`, which must be the report of a
/// check in full and must have run only where the edit reaches.
fn after_edit(before: &PcbBoard, after: &PcbBoard) -> DrcReport {
    after_edit_with(&DrcRules::new(RULE), before, after)
}

fn after_edit_with(rules: &DrcRules, before: &PcbBoard, after: &PcbBoard) -> DrcReport {
    let parts = checked(None, before, rules).parts;
    let local = checked(Some(earlier(before, rules, &parts)), after, rules);
    assert_eq!(local.scope, CheckScope::Local);
    assert_eq!(local.report, run(after, rules));
    local.report
}

fn earlier<'a>(board: &'a PcbBoard, rules: &'a DrcRules, parts: &'a CheckParts) -> Earlier<'a> {
    Earlier {
        board,
        rules,
        parts,
    }
}

fn pairs(report: &DrcReport) -> Vec<&Violation> {
    let of_copper = |v: &&Violation| {
        matches!(v.kind, ViolationKind::Short | ViolationKind::Clearance) && v.items.len() == 2
    };
    report.violations.iter().filter(of_copper).collect()
}

fn pour(n: u128, net: u32, priority: u32, rect: (f64, f64, f64, f64)) -> Zone {
    let (x0, y0, x1, y1) = rect;
    serde_json::from_value(json!({
        "uuid": id(4000 + n), "net": net, "layer": TOP, "fill_type": "pour",
        "clearance": 0.2, "priority": priority,
        "outline": [{"x": x0, "y": y0}, {"x": x1, "y": y0}, {"x": x1, "y": y1}, {"x": x0, "y": y1}],
    }))
    .expect("a pour")
}

/// A via of 0.6 mm whose inner rings are `inner` mm.
fn wide_inside(n: u128, at: (f64, f64), net: u32, inner: f64) -> Via {
    Via {
        layer_sizes: Some(LayerSizes::TopMiddleBottom {
            top: 0.6,
            middle: inner,
            bottom: 0.6,
        }),
        ..via(n, at, net)
    }
}

fn with_track(before: &PcbBoard, track: Segment) -> PcbBoard {
    let mut after = before.clone();
    after.segments.push(track);
    after
}

/// Tracks A, B and C with 0.08 mm between them and B 0.01 mm wide: moving A
/// away takes A-B and leaves B-C as it was.
#[test]
fn moving_a_track_off_keeps_the_finding_of_the_two_it_leaves() {
    let line = |n: u128, y: f64, net: u32, width: f64| Segment {
        width,
        ..track(n, (0.0, y), (10.0, y), net, TOP)
    };
    let tracks = vec![
        line(1, 0.0, 1, 0.1),
        line(2, 0.135, 2, 0.01),
        line(3, 0.27, 3, 0.1),
    ];
    let before = board(vec![], tracks, vec![]);
    let mut after = before.clone();
    after.segments[0] = line(1, -5.0, 1, 0.1);

    let report = after_edit(&before, &after);
    let b_c = [ItemRef::Track(id(2002)), ItemRef::Track(id(2003))];
    let found = pairs(&report);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].items, b_c);
}

#[test]
fn a_track_routed_over_a_string_on_copper_shorts_it() {
    let mut before = board(vec![], vec![], vec![]);
    before.texts.push(BoardText {
        uuid: id(50),
        text: "A1".into(),
        position: Point::new(5.0, 0.0),
        layer: TOP.into(),
        font_size: 1.0,
        rotation: 0.0,
        locked: false,
        face: Default::default(),
        mirrored: None,
        drawn_glyphs: None,
    });
    let after = with_track(&before, track(1, (0.0, 0.0), (10.0, 0.0), 1, TOP));
    let report = after_edit(&before, &after);
    assert_eq!(report.count(ViolationKind::Short), 1, "{report:?}");
}

/// The ring is 0.1 mm from the track, the via's own 0.6 mm is 0.3 mm off.
#[test]
fn a_track_routed_beside_a_wider_inner_ring_is_too_near() {
    let before = board(vec![], vec![], vec![wide_inside(1, (0.0, 0.0), 1, 1.0)]);
    let inner = track(1, (-5.0, 0.725), (5.0, 0.725), 2, INNER);
    let report = after_edit(&before, &with_track(&before, inner));
    assert_eq!(pairs(&report).len(), 1, "{report:?}");
}

/// Both vias are wider inside than their own size, so neither reaches the
/// other's: a check in full passed over them before #4139.
#[test]
fn two_vias_with_wider_inner_rings_too_near_are_found_in_full_and_after_a_move() {
    let at = |x: f64| {
        let vias = vec![
            wide_inside(1, (0.0, 0.0), 1, 1.0),
            wide_inside(2, (x, 0.0), 2, 1.0),
        ];
        board(vec![], vec![], vias)
    };
    let full = run(&at(1.1), &DrcRules::new(RULE));
    assert_eq!(full.count(ViolationKind::Clearance), 1, "{full:?}");
    after_edit(&at(5.0), &at(1.1));
}

/// Two parallel tracks that lie beside each other for part of their length
/// are equally near at both ends of it: the point named is the same whether
/// the older or the newer track is searched from.
#[test]
fn the_place_named_does_not_depend_on_which_track_is_new() {
    let first = track(1, (0.0, 0.0), (10.0, 0.0), 1, TOP);
    let before = board(vec![], vec![first], vec![]);
    let beside = track(2, (2.0, 0.3), (12.0, 0.3), 2, TOP);
    let report = after_edit(&before, &with_track(&before, beside));
    assert_eq!(pairs(&report).len(), 1, "{report:?}");
}

/// The new track's own net asks for 0.2 mm and is 0.3 mm off; the net class
/// of the track that was there asks for 0.5 mm.
#[test]
fn a_new_track_is_searched_as_far_as_its_neighbours_class_asks() {
    let mut rules = DrcRules::new(RULE);
    rules.net_clearance.insert(1, 500_000);
    let held = track(1, (0.0, 0.0), (10.0, 0.0), 1, TOP);
    let before = board(vec![], vec![held], vec![]);
    for net in [2, 0] {
        let new = track(2, (0.0, 0.55), (10.0, 0.55), net, TOP);
        let report = after_edit_with(&rules, &before, &with_track(&before, new));
        assert_eq!(pairs(&report).len(), 1, "net {net}: {report:?}");
    }
}

/// The pour that fills first is cut by a new track, so the pour around it,
/// which the track does not touch, fills again too.
#[test]
fn a_change_that_reaches_a_pour_through_another_is_checked() {
    let mut before = board(vec![], vec![], vec![]);
    before.zones = vec![
        pour(1, 1, 5, (0.0, 0.0, 4.0, 4.0)),
        pour(2, 2, 0, (0.0, 0.0, 20.0, 20.0)),
    ];
    let after = with_track(&before, track(1, (1.0, 2.0), (3.0, 2.0), 3, TOP));
    after_edit(&before, &after);
}

/// Solid zones (#4155) are checked in full after every edit.
#[test]
fn a_track_routed_over_a_fill_of_another_net_shorts_it() {
    let mut before = board(vec![], vec![], vec![]);
    let mut fill = pour(1, 1, 0, (0.0, 0.0, 4.0, 4.0));
    fill.fill_type = "solid".into();
    before.zones = vec![fill];
    let after = with_track(&before, track(1, (1.0, 2.0), (3.0, 2.0), 2, TOP));
    let report = after_edit(&before, &after);
    assert_eq!(report.count(ViolationKind::Short), 1, "{report:?}");
}

#[test]
fn a_board_whose_rules_or_net_ties_or_pours_changed_is_checked_in_full() {
    let pads = vec![
        pad(11, (0.0, 0.0), 1, PadType::Smd, TOP),
        pad(12, (0.8, 0.0), 2, PadType::Smd, TOP),
    ];
    let before = board(vec![footprint(1, pads)], vec![], vec![]);
    let rules = DrcRules::new(RULE);
    let parts = checked(None, &before, &rules).parts;
    let from = earlier(&before, &rules, &parts);

    let wider = DrcRules::new(2 * RULE);
    let checked_wider = checked(Some(from), &before, &wider);
    assert_eq!(checked_wider.scope, CheckScope::Full(FullCheck::Rules));

    let mut tie = before.clone();
    tie.footprints[0].component.component_type = ComponentType::NetTie;
    let checked_tie = checked(Some(from), &tie, &rules);
    assert_eq!(checked_tie.scope, CheckScope::Full(FullCheck::NetTies));
    assert_eq!(checked_tie.report, run(&tie, &rules));

    let mut poured = before.clone();
    poured.zones.push(pour(1, 1, 0, (-5.0, -5.0, 5.0, 5.0)));
    let checked_poured = checked(Some(from), &poured, &rules);
    assert_eq!(checked_poured.scope, CheckScope::Full(FullCheck::Board));
    assert_eq!(checked_poured.report, run(&poured, &rules));
}

/// A repeatable run of numbers (the constants of Knuth's MMIX generator).
pub(super) struct Numbers(pub(super) u64);

impl Numbers {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = (self.0.wrapping_mul(6_364_136_223_846_793_005))
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }

    /// A point on a 0.1 mm grid in a 6 mm square.
    fn point(&mut self) -> (f64, f64) {
        (self.below(60) as f64 / 10.0, self.below(60) as f64 / 10.0)
    }

    fn net(&mut self) -> u32 {
        self.below(4) as u32
    }
}

pub(super) fn crowded_board(numbers: &mut Numbers) -> PcbBoard {
    let parts = (1..=4).map(|n| {
        let (x, y) = numbers.point();
        let pads = vec![
            pad(10 * n + 1, (0.0, 0.0), 1, PadType::Smd, TOP),
            pad(10 * n + 2, (1.3, 0.0), 2, PadType::Smd, TOP),
        ];
        let mut part = footprint(n, pads);
        part.position = Point::new(x, y);
        part
    });
    let mut crowded = board(parts.collect(), vec![], vec![]);
    for n in 0..8 {
        edit_track(&mut crowded, numbers, n);
        let (at, net) = (numbers.point(), numbers.net());
        crowded.vias.push(wide_inside(n, at, net, 0.9));
    }
    crowded.zones = vec![
        pour(1, 1, 5, (0.0, 0.0, 3.0, 3.0)),
        pour(2, 2, 0, (0.0, 0.0, 6.0, 6.0)),
    ];
    crowded
}

fn edit_track(board: &mut PcbBoard, numbers: &mut Numbers, n: u128) {
    let layer = [TOP, INNER][numbers.below(2) as usize];
    let line = track(n, numbers.point(), numbers.point(), numbers.net(), layer);
    match board.segments.iter_mut().find(|s| s.uuid == line.uuid) {
        Some(held) => *held = line,
        None => board.segments.push(line),
    }
}

/// One edit: a track drawn or moved, a via or a part moved, or a track gone.
pub(super) fn edit(board: &PcbBoard, numbers: &mut Numbers, step: u128) -> PcbBoard {
    let mut after = board.clone();
    let pick = |numbers: &mut Numbers, len: usize| numbers.below(len as u64) as usize;
    match numbers.below(5) {
        0 => edit_track(&mut after, numbers, 100 + step),
        1 => {
            let n = u128::from(numbers.below(8));
            edit_track(&mut after, numbers, n);
        }
        2 => {
            let (at, (x, y)) = (pick(numbers, after.vias.len()), numbers.point());
            after.vias[at].position = Point::new(x, y);
        }
        3 => {
            let (at, (x, y)) = (pick(numbers, after.footprints.len()), numbers.point());
            after.footprints[at].position = Point::new(x, y);
        }
        _ if !after.segments.is_empty() => {
            let at = pick(numbers, after.segments.len());
            after.segments.remove(at);
        }
        _ => {}
    }
    after
}

/// Each check starts from the one before it, so a fault would be carried on.
#[test]
fn every_check_of_a_run_of_edits_is_the_check_in_full() {
    let mut rules = DrcRules::new(RULE);
    rules.net_clearance.insert(3, 500_000);
    for seed in 1..=4 {
        let mut numbers = Numbers(seed);
        let mut before = crowded_board(&mut numbers);
        let mut parts = checked(None, &before, &rules).parts;
        for step in 0..25 {
            let after = edit(&before, &mut numbers, step);
            let local = checked(Some(earlier(&before, &rules, &parts)), &after, &rules);
            assert_eq!(local.scope, CheckScope::Local, "seed {seed}, step {step}");
            let full = run(&after, &rules);
            assert!(local.report == full, "seed {seed}, step {step}");
            (before, parts) = (after, local.parts);
        }
    }
}
