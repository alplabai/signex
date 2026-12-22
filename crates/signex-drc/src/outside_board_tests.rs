//! `builtin::part_outside_board`: one error per footprint whose courtyard
//! (or pads, without one) reaches outside the board outline, waivable, and
//! the parts `board_status` counts as `parts.off_board`.

use std::collections::BTreeMap;

use pcb_geom::ItemRef;
use serde_json::Map;
use signex_i18n::I18n;
use signex_types::pcb::{FpGraphic, PadType, PcbBoard, Point};
use signex_types::pcb_options::DrcWaiver;
use signex_types::violation::Severity;

use crate::findings::check_report;
use crate::tests::{board, footprint, id, pad};
use crate::{DrcRules, Violation, ViolationKind, fingerprint, run, waiver_key};

/// A 4 x 2 mm courtyard centred on the footprint origin.
fn courtyard() -> FpGraphic {
    FpGraphic {
        graphic_type: "poly".into(),
        layer: "TopCourtyard".into(),
        width: 0.05,
        start: None,
        end: None,
        center: None,
        mid: None,
        radius: 0.0,
        points: vec![
            Point::new(-2.0, -1.0),
            Point::new(2.0, -1.0),
            Point::new(2.0, 1.0),
            Point::new(-2.0, 1.0),
        ],
        text: String::new(),
        font_size: 0.0,
        position: None,
        rotation: 0.0,
        fill: String::new(),
    }
}

/// Footprint `n` at `at` with the courtyard and one 1 mm pad of no net
/// at its origin.
fn part(n: u128, at: (f64, f64)) -> signex_types::pcb::Footprint {
    let mut fp = footprint(
        n,
        vec![pad(100 + n, (0.0, 0.0), 0, PadType::Smd, "TopCopper")],
    );
    fp.position = Point::new(at.0, at.1);
    fp.graphics.push(courtyard());
    fp
}

/// The 20 x 20 mm square board (0, 0)-(20, 20) holding `parts`.
fn square(parts: Vec<signex_types::pcb::Footprint>) -> PcbBoard {
    let mut b = board(parts, Vec::new(), Vec::new());
    b.outline = [(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0)]
        .iter()
        .map(|&(x, y)| Point::new(x, y))
        .collect();
    b
}

fn outside(b: &PcbBoard) -> Vec<Violation> {
    (run(b, &DrcRules::new(200_000)).violations.into_iter())
        .filter(|v| v.kind == ViolationKind::PartOutsideBoard)
        .collect()
}

#[test]
fn a_part_fully_off_the_board_is_one_error() {
    let b = square(vec![part(1, (40.0, 10.0))]);
    let found = outside(&b);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].items, [ItemRef::Footprint(id(1001))]);
    // Its courtyard's far corner, (42, 11), is 22 mm past x = 20.
    assert!(found[0].measured_nm > 20_000_000, "{found:?}");
    assert_eq!(
        DrcRules::new(1)
            .severities
            .of(ViolationKind::PartOutsideBoard),
        Some(Severity::Error)
    );
}

/// The origin is on the board; the courtyard crosses the right edge.
#[test]
fn a_courtyard_across_the_edge_is_an_error_by_its_overhang() {
    let b = square(vec![part(1, (19.0, 10.0))]);
    let found = outside(&b);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        found[0].measured_nm, 1_000_000,
        "x = 21 is 1 mm past the edge"
    );
}

#[test]
fn a_part_inside_the_outline_gives_no_finding() {
    let b = square(vec![part(1, (10.0, 10.0)), part(2, (2.0, 1.0))]);
    assert!(outside(&b).is_empty(), "on the edge counts as inside");
}

/// Without a courtyard the box of the pads is the body: a pad over the
/// edge makes the finding, a part whose pads are inside makes none.
#[test]
fn without_a_courtyard_the_pads_are_the_body() {
    let mut over = footprint(1, vec![pad(11, (0.0, 0.0), 0, PadType::Smd, "TopCopper")]);
    over.position = Point::new(19.8, 10.0);
    let mut inside = footprint(2, vec![pad(12, (0.0, 0.0), 0, PadType::Smd, "TopCopper")]);
    inside.position = Point::new(10.0, 10.0);
    let b = square(vec![over, inside]);
    let found = outside(&b);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].items, [ItemRef::Footprint(id(1001))]);
    // The 1 mm pad reaches x = 20.3.
    assert_eq!(found[0].measured_nm, 300_000);
}

/// A part with several pads off the board is one finding, not one per pad.
#[test]
fn a_part_with_many_pads_off_the_board_is_one_finding() {
    let pads = (0..4)
        .map(|i| pad(20 + i, (i as f64 * 2.0, 0.0), 0, PadType::Smd, "TopCopper"))
        .collect();
    let mut row = footprint(1, pads);
    row.position = Point::new(30.0, 10.0);
    let b = square(vec![row]);
    assert_eq!(outside(&b).len(), 1);
}

/// The DRC rule and `board_status`'s `parts.off_board` name the same parts.
#[test]
fn the_rule_and_the_off_board_count_agree() {
    let b = square(vec![
        part(1, (10.0, 10.0)),
        part(2, (19.0, 10.0)),
        part(3, (40.0, 10.0)),
    ]);
    let ruled: Vec<ItemRef> = outside(&b).into_iter().flat_map(|v| v.items).collect();
    let counted: Vec<ItemRef> = (pcb_geom::off_board_footprints(&b).expect("an outline"))
        .into_iter()
        .map(ItemRef::Footprint)
        .collect();
    assert_eq!(ruled, counted);
    assert_eq!(counted.len(), 2);
}

#[test]
fn a_board_without_an_outline_is_not_checked() {
    let mut b = square(vec![part(1, (40.0, 10.0))]);
    b.outline.clear();
    assert!(outside(&b).is_empty());
}

/// A waiver moves the finding to `waived`, as for every other rule.
#[test]
fn a_waiver_suppresses_the_finding() {
    let mut b = square(vec![part(1, (40.0, 10.0))]);
    let v = outside(&b).remove(0);
    b.options.drc_waivers = vec![DrcWaiver {
        key: waiver_key(&v),
        rule: "builtin::part_outside_board".into(),
        note: "a test coupon beside the board".into(),
        fingerprint: fingerprint(&v, &b),
        author: String::new(),
    }];
    let report = run(&b, &DrcRules::new(200_000));
    let check = check_report(
        &report,
        &b,
        &BTreeMap::new(),
        "/p/board.snxpcb",
        Vec::new(),
        Map::new(),
        &*I18n::en_us(),
    );
    let open = |rule: &str| check.findings.iter().filter(|f| f.rule == rule).count();
    assert_eq!(open("builtin::part_outside_board"), 0, "{check:?}");
    assert_eq!(check.waived.len(), 1, "{check:?}");
    assert_eq!(check.waived[0].finding.rule, "builtin::part_outside_board");
    assert_eq!(
        check.waived[0].finding.message,
        "U1 is 22 mm outside the board outline"
    );
}

/// A part whose corners are all on a U-shaped board but whose edge crosses
/// the notch is outside at 0 mm, and every wording says it crosses.
#[test]
fn a_part_across_a_notch_crosses_the_outline_in_every_wording() {
    let mut wide = part(1, (15.0, 9.5));
    wide.graphics[0].points = vec![
        Point::new(-7.0, -1.0),
        Point::new(7.0, -1.0),
        Point::new(7.0, 1.0),
        Point::new(-7.0, 1.0),
    ];
    let mut b = board(vec![wide], Vec::new(), Vec::new());
    // A 10 mm wide notch from the top edge down to y = 10.
    b.outline = [
        (0.0, 0.0),
        (30.0, 0.0),
        (30.0, 20.0),
        (20.0, 20.0),
        (20.0, 10.0),
        (10.0, 10.0),
        (10.0, 20.0),
        (0.0, 20.0),
    ]
    .iter()
    .map(|&(x, y)| Point::new(x, y))
    .collect();
    let found = outside(&b);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].measured_nm, 0);
    assert_eq!(
        crate::findings::describe(&found[0]),
        "part crosses the board outline"
    );
    assert_eq!(
        crate::outside_board::describe_on(&b, &found[0]).as_deref(),
        Some("U1 crosses the board outline")
    );
}

/// An outline point that does not convert checks no part: each is listed
/// as not checked, never passed.
#[test]
fn an_outline_that_does_not_convert_lists_every_part_as_not_checked() {
    let mut b = square(vec![part(1, (40.0, 10.0)), part(2, (10.0, 10.0))]);
    b.outline[2] = Point::new(f64::NAN, f64::NAN);
    let report = run(&b, &DrcRules::new(200_000));
    assert_eq!(report.count(ViolationKind::PartOutsideBoard), 0);
    for n in [1, 2] {
        let item = ItemRef::Footprint(id(1000 + n));
        assert!(
            report.skipped.iter().any(|r| r.item == item),
            "{n}: {:?}",
            report.skipped
        );
    }
    assert!(!report.is_clean());
    assert_eq!(pcb_geom::off_board_footprints(&b), None);
}

/// #4095: the part whose courtyard crosses the edge is one finding, which
/// goes when the same part is moved inside.
#[test]
fn a_courtyard_across_the_edge_clears_when_the_part_moves_inside() {
    let mut b = square(vec![part(1, (19.0, 10.0))]);
    let found = outside(&b);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].items, [ItemRef::Footprint(id(1001))]);
    b.footprints[0].position = Point::new(10.0, 10.0);
    assert!(outside(&b).is_empty());
}
