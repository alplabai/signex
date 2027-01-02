//! #2912 (Caner, 2026-11-25): a footprint's own drawings on copper are
//! copper. One that touches an own pad takes that pad's net, so the contact
//! is no short; on a net tie it is the bridge. Any other copper is checked
//! against it as usual.

use pcb_geom::ItemRef;
use signex_i18n::RenderTranslatable;
use signex_types::pcb::{ComponentType, Footprint, FpGraphic, PadType, Point};
use uuid::Uuid;

use super::tests::{board, footprint, id, pad, track};
use super::*;

const RULE: i64 = 200_000;

pub(super) fn copper(kind: &str, a: (f64, f64), b: (f64, f64)) -> FpGraphic {
    FpGraphic {
        graphic_type: kind.into(),
        layer: "TopCopper".into(),
        width: 0.2,
        start: Some(Point::new(a.0, a.1)),
        end: Some(Point::new(b.0, b.1)),
        center: None,
        mid: None,
        radius: 0.0,
        points: Vec::new(),
        text: String::new(),
        font_size: 0.0,
        position: None,
        rotation: 0.0,
        fill: String::new(),
        text_style: Default::default(),
    }
}

/// Footprint `n` with its pads and copper drawings.
pub(super) fn part(
    n: u128,
    pads: Vec<signex_types::pcb::Pad>,
    graphics: Vec<FpGraphic>,
) -> Footprint {
    let mut fp = footprint(n, pads);
    fp.graphics = graphics;
    fp
}

fn drawing_of(n: u128, index: u32) -> ItemRef {
    ItemRef::FootprintGraphic {
        footprint: id(1000 + n),
        index,
    }
}

fn kinds(report: &DrcReport) -> Vec<ViolationKind> {
    report.violations.iter().map(|v| v.kind).collect()
}

/// Two 1 mm pads of nets 1 and 2, 2 mm apart, joined by a copper line.
fn bridged(kind: ComponentType) -> Footprint {
    let mut fp = part(
        1,
        vec![
            pad(11, (0.0, 0.0), 1, PadType::Smd, "TopCopper"),
            pad(12, (2.0, 0.0), 2, PadType::Smd, "TopCopper"),
        ],
        vec![copper("line", (0.0, 0.0), (2.0, 0.0))],
    );
    fp.component.component_type = kind;
    fp
}

#[test]
fn a_net_tie_bridge_drawn_in_copper_is_no_finding() {
    for kind in [ComponentType::NetTie, ComponentType::NetTieInBom] {
        let b = board(vec![bridged(kind)], vec![], vec![]);
        let report = run(&b, &DrcRules::new(RULE));
        assert!(report.is_clean(), "{kind:?}: {:?}", report.violations);
    }
}

/// On a part that is no net tie the same copper shorts its two nets: it
/// takes the first pad's net and meets the second pad.
#[test]
fn a_drawing_across_two_nets_of_an_ordinary_part_is_a_short() {
    let b = board(vec![bridged(ComponentType::Standard)], vec![], vec![]);
    let report = run(&b, &DrcRules::new(RULE));
    assert_eq!(kinds(&report), [ViolationKind::Short]);
    let short = &report.violations[0];
    let pad_two = ItemRef::Pad {
        footprint: id(1001),
        pad: id(12),
    };
    assert_eq!(short.items, [pad_two, drawing_of(1, 0)]);
    assert_eq!(short.nets, (2, 1));
}

/// An antenna feed drawn from its pad is no short with the pad; a track of
/// another net across it is.
#[test]
fn an_antenna_feed_on_its_pad_is_checked_against_other_nets() {
    let antenna = || {
        part(
            1,
            vec![pad(11, (0.0, 0.0), 1, PadType::Smd, "TopCopper")],
            vec![copper("line", (0.0, 0.0), (8.0, 0.0))],
        )
    };
    let alone = board(vec![antenna()], vec![], vec![]);
    let report = run(&alone, &DrcRules::new(RULE));
    assert!(report.is_clean(), "{:?}", report.violations);

    let crossing = track(1, (5.0, -2.0), (5.0, 2.0), 2, "TopCopper");
    let b = board(vec![antenna()], vec![crossing], vec![]);
    let report = run(&b, &DrcRules::new(RULE));
    assert_eq!(kinds(&report), [ViolationKind::Short]);
    let short = &report.violations[0];
    assert_eq!(short.items, [ItemRef::Track(id(2001)), drawing_of(1, 0)]);
    assert_eq!(short.nets, (2, 1), "the feed is on its pad's net");
}

/// A copper logo that touches no pad is copper of no net: a track of a net
/// closer than the clearance is a finding naming the drawing.
#[test]
fn a_logo_near_another_net_is_a_clearance_finding() {
    let logo = copper("rect", (3.0, 3.0), (5.0, 5.0));
    let fp = part(
        1,
        vec![pad(11, (0.0, 0.0), 1, PadType::Smd, "TopCopper")],
        vec![logo],
    );
    // The logo's stroke reaches y = 5.1, the track's edge y = 5.15.
    let near = track(1, (2.0, 5.275), (6.0, 5.275), 2, "TopCopper");
    let b = board(vec![fp.clone()], vec![near], vec![]);
    let report = run(&b, &DrcRules::new(RULE));
    assert_eq!(kinds(&report), [ViolationKind::Clearance]);
    let v = &report.violations[0];
    assert_eq!(v.items, [ItemRef::Track(id(2001)), drawing_of(1, 0)]);
    assert_eq!(v.nets, (2, 0), "the logo has no net");

    let far = track(1, (2.0, 7.0), (6.0, 7.0), 2, "TopCopper");
    let b = board(vec![fp], vec![far], vec![]);
    assert!(run(&b, &DrcRules::new(RULE)).is_clean());
}

/// The copper drawings of two parts are checked against each other, and a
/// net tie's bridge against another part's copper.
#[test]
fn drawings_of_two_parts_and_a_tie_against_others_are_checked() {
    let feed = |n: u128, net: u32, y: f64| {
        part(
            n,
            vec![pad(10 * n + 1, (0.0, y), net, PadType::Smd, "TopCopper")],
            vec![copper("line", (0.0, y), (6.0, 0.0))],
        )
    };
    let b = board(vec![feed(2, 1, -3.0), feed(3, 2, 3.0)], vec![], vec![]);
    let report = run(&b, &DrcRules::new(RULE));
    assert_eq!(kinds(&report), [ViolationKind::Short]);
    assert_eq!(
        report.violations[0].items,
        [drawing_of(2, 0), drawing_of(3, 0)]
    );

    let other = track(1, (1.0, -2.0), (1.0, 2.0), 3, "TopCopper");
    let b = board(vec![bridged(ComponentType::NetTie)], vec![other], vec![]);
    let report = run(&b, &DrcRules::new(RULE));
    let shorts: Vec<&Violation> = report
        .violations
        .iter()
        .filter(|v| v.items.contains(&drawing_of(1, 0)))
        .collect();
    assert_eq!(shorts.len(), 1, "{:?}", report.violations);
    assert_eq!(shorts[0].kind, ViolationKind::Short);
}

#[test]
fn a_finding_names_the_drawing_by_its_footprint_and_place() {
    let item = ItemRef::FootprintGraphic {
        footprint: Uuid::from_u128(7),
        index: 2,
    };
    assert_eq!(
        findings::item_id(&item),
        format!("{}/graphic/2", Uuid::from_u128(7))
    );
}

/// A copper drawing that gives no copper is not checked, so the report
/// names it by its footprint's designator and its place among the drawings
/// and is not clean; the drawing that converts is checked as usual.
#[test]
fn a_drawing_that_gives_no_copper_is_named_and_the_run_is_not_clean() {
    let unknown = FpGraphic {
        graphic_type: "bezier".into(),
        ..copper("line", (3.0, 3.0), (4.0, 3.0))
    };
    let fp = part(
        1,
        vec![pad(11, (0.0, 0.0), 1, PadType::Smd, "TopCopper")],
        vec![copper("line", (0.0, 0.0), (2.0, 0.0)), unknown],
    );
    let b = board(vec![fp], vec![], vec![]);
    let report = run(&b, &DrcRules::new(RULE));
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    assert!(!report.is_clean());
    assert_eq!(
        report.skipped_drawings,
        [SkippedDrawing {
            footprint: id(1001),
            designator: "U1".into(),
            index: 1,
            fault: pcb_geom::DrawnCopperFault::UnknownKind,
        }]
    );
    assert_eq!(
        skipped_drawing_warning(&report.skipped_drawings[0]).render_en_us(),
        format!(
            "DRC: copper drawing 1 of footprint U1 ({}/graphic/1) was left out of the check: \
             its kind is not one this build draws",
            id(1001)
        )
    );
}
