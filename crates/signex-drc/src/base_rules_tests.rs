//! #2435 and #2311: the limits beyond the fixture of `signex-drc-dsl`
//! (mask expansions, unplated holes, explanations) and the fab floor.

use signex_types::pcb::{DrillDef, PadType, PcbBoard};
use signex_types::pcb_pad_mask::MaskValue;
use signex_types::pcb_route_attrs::MaskExpansion;
use signex_types::violation::Severity;

use super::tests::{board, en_us, footprint, pad, via};
use super::*;

fn rule(name: &str, limits: Vec<Limit>) -> UserRule {
    UserRule {
        name: name.into(),
        severity: Severity::Error,
        message: None,
        nets: NetScope::Board,
        layers: None,
        pair: None,
        limits,
    }
}

fn report(b: &PcbBoard, user: Vec<UserRule>) -> DrcReport {
    let rules = DrcRules::new(200_000).with_user_rules(b, &[], user);
    run(b, &rules)
}

#[test]
fn a_manual_via_mask_expansion_outside_the_range_is_a_finding_once() {
    let mut v = via(1, (5.0, 5.0), 1);
    // Both sides marked open: a via is covered unless they are (#4469).
    v.attributes.top.tented = false;
    v.attributes.bottom.tented = false;
    v.attributes.top.expansion = MaskExpansion::Manual { mm: 0.2 };
    v.attributes.bottom.expansion = MaskExpansion::Manual { mm: 0.2 };
    let b = board(vec![], vec![], vec![v.clone()]);
    let limits = vec![Limit::MaxMaskExpansion(100_000)];
    let found = report(&b, vec![rule("mask", limits.clone())]);
    let kinds: Vec<_> = found.violations.iter().map(|v| v.kind).collect();
    assert_eq!(
        kinds,
        [ViolationKind::MaskExpansion],
        "both sides alike say it once"
    );
    assert_eq!(found.violations[0].measured_nm, 200_000);
    // A tented side has no opening to check; the rule's own expansion
    // (no manual value) is not checked either.
    v.attributes.top.tented = true;
    v.attributes.bottom.expansion = MaskExpansion::Rule;
    let b = board(vec![], vec![], vec![v]);
    assert!(report(&b, vec![rule("mask", limits)]).violations.is_empty());
}

/// #2581: a track tented on the side its copper faces has no mask
/// opening: no sliver against a neighbour and no expansion to check.
/// Tenting the other side changes nothing.
#[test]
fn a_track_tented_on_its_own_side_has_no_mask_opening() {
    use super::tests::track;
    let open = |n: u128, y: f64| {
        let mut t = track(n, (0.0, y), (5.0, y), 1, "TopCopper");
        t.attributes.solder_mask = MaskExpansion::Manual { mm: 0.05 };
        t
    };
    let limits = vec![
        Limit::MinMaskSliver(100_000),
        Limit::MaxMaskExpansion(10_000),
    ];
    let kinds = |a: signex_types::pcb::Segment| {
        let b = board(vec![], vec![a, open(2, 5.4)], vec![]);
        let mut kinds: Vec<_> = report(&b, vec![rule("mask", limits.clone())])
            .violations
            .iter()
            .map(|v| v.kind)
            .filter(|k| matches!(k, ViolationKind::MaskSliver | ViolationKind::MaskExpansion))
            .collect();
        kinds.sort_by_key(|k| format!("{k:?}"));
        kinds
    };
    let both_open = kinds(open(1, 5.0));
    assert!(
        both_open.contains(&ViolationKind::MaskSliver),
        "{both_open:?}"
    );
    let expansions = |k: &[ViolationKind]| {
        k.iter()
            .filter(|k| **k == ViolationKind::MaskExpansion)
            .count()
    };
    assert_eq!(expansions(&both_open), 2, "{both_open:?}");
    let mut far_side = open(1, 5.0);
    far_side.attributes.tented_bottom = true;
    assert_eq!(kinds(far_side), both_open, "the bottom is not its side");
    let mut tented = open(1, 5.0);
    tented.attributes.tented_top = true;
    assert_eq!(kinds(tented), [ViolationKind::MaskExpansion]);
}

#[test]
fn an_unplated_hole_has_no_annular_ring_but_has_a_size() {
    let mut p = pad(1, (0.0, 0.0), 1, PadType::NpThru, "TopCopper");
    p.drill = Some(DrillDef {
        diameter: 0.9,
        shape: String::new(),
        slot: None,
    });
    let b = board(vec![footprint(1, vec![p])], vec![], vec![]);
    let ring = rule("ring", vec![Limit::MinAnnularRing(500_000)]);
    assert!(report(&b, vec![ring]).violations.is_empty());
    let size = rule("size", vec![Limit::MinHoleSize(1_000_000)]);
    let found = report(&b, vec![size]);
    assert_eq!(found.count(ViolationKind::HoleSize), 1);
}

/// #4469: the mask sliver between two vias is measured between the
/// openings the mask image cuts: none while they are covered, and an open
/// side grown by the board's rule as well as by its own expansion.
#[test]
fn a_via_sliver_reads_the_opening_the_mask_image_cuts() {
    let sliver = || rule("sliver", vec![Limit::MinMaskSliver(300_000)]);
    let pair = |open: bool| {
        let mut vias = vec![via(1, (5.0, 5.0), 1), via(2, (6.0, 5.0), 2)];
        for v in &mut vias {
            v.attributes.top.tented = !open;
        }
        board(vec![], vec![], vias)
    };
    let slivers = |b: &PcbBoard| {
        let found = report(b, vec![sliver()]);
        let widths: Vec<i64> = (found.violations.iter())
            .filter(|v| v.kind == ViolationKind::MaskSliver)
            .map(|v| v.measured_nm)
            .collect();
        widths
    };
    assert!(
        slivers(&pair(false)).is_empty(),
        "covered vias open nothing"
    );
    // 0.6 mm vias 1 mm apart leave a 0.4 mm strip, over the minimum.
    assert!(slivers(&pair(true)).is_empty());
    let mut grown = pair(true);
    grown.options.mask_expansion.solder = MaskValue::Length { mm: 0.1 };
    assert_eq!(slivers(&grown), [200_000], "the rule grows each edge 0.1");
    grown.vias[0].attributes.top.expansion = MaskExpansion::Manual { mm: 0.05 };
    assert_eq!(slivers(&grown), [250_000], "its own 0.05 beats the rule");
}

/// #4469: a via's opening is its copper on that face: a per-layer size
/// there, or the bare barrel where the ring was removed.
#[test]
fn a_via_sliver_reads_the_vias_size_on_its_face() {
    let sliver = || rule("sliver", vec![Limit::MinMaskSliver(300_000)]);
    let mut a = via(1, (5.0, 5.0), 1);
    a.attributes.top.tented = false;
    let mut b = via(2, (6.0, 5.0), 2);
    b.attributes.top.tented = false;
    let widths = |vias: Vec<signex_types::pcb::Via>| {
        let found = report(&board(vec![], vec![], vias), vec![sliver()]);
        (found.violations.iter())
            .filter(|v| v.kind == ViolationKind::MaskSliver)
            .map(|v| v.measured_nm)
            .collect::<Vec<i64>>()
    };
    let mut sized = a.clone();
    sized.layer_sizes = Some(signex_types::pcb::LayerSizes::TopMiddleBottom {
        top: 1.0,
        middle: 0.6,
        bottom: 0.6,
    });
    // 0.5 + 0.3 of 1 mm between the centres leaves 0.2.
    assert_eq!(widths(vec![sized.clone(), b.clone()]), [200_000]);
    sized.removed_rings = vec!["TopCopper".into()];
    // The bare 0.3 mm barrel: 0.15 + 0.3 leaves 0.55, over the minimum.
    assert!(widths(vec![sized, b]).is_empty());
}

#[test]
fn a_via_drill_under_both_a_via_and_a_hole_minimum_is_one_finding() {
    let mut v = via(1, (5.0, 5.0), 1);
    v.drill = 0.2;
    let mut p = pad(1, (0.0, 0.0), 1, PadType::NpThru, "TopCopper");
    p.drill = Some(DrillDef {
        diameter: 0.2,
        shape: String::new(),
        slot: None,
    });
    let b = board(vec![footprint(1, vec![p])], vec![], vec![v]);
    let both = || {
        vec![
            rule("fab_via", vec![Limit::MinViaDrill(250_000)]),
            rule("fab_hole", vec![Limit::MinHoleSize(250_000)]),
        ]
    };
    let found = report(&b, both());
    assert_eq!(found.count(ViolationKind::ViaDrill), 1);
    assert_eq!(found.count(ViolationKind::HoleSize), 1, "the pad hole only");
    // With no via rule, the hole minimum still covers the via.
    let found = report(&b, both().split_off(1));
    assert_eq!(found.count(ViolationKind::HoleSize), 2);
}

#[test]
fn a_hole_to_hole_finding_explains_both_holes() {
    let b = board(
        vec![],
        vec![],
        vec![via(1, (5.0, 5.0), 1), via(2, (5.5, 5.0), 2)],
    );
    let spacing = rule("spacing", vec![Limit::MinHoleToHole(500_000)]);
    let found = report(&b, vec![spacing]);
    let v = found
        .violations
        .iter()
        .find(|v| v.kind == ViolationKind::HoleToHole)
        .expect("a hole-to-hole finding");
    assert_eq!(v.measured_nm, 200_000);
    let why = found.rules.explain(v).expect("explained");
    assert_eq!(why.kind, LimitKind::MinHoleToHole);
    assert_eq!(why.sides.len(), 2);
}

#[test]
fn a_rule_below_the_fab_floor_is_noted_and_flagged() {
    let b = board(vec![], vec![], vec![]);
    let floor = rule("fab_clearance", vec![Limit::MinClearance(150_000)]);
    let looser = rule("tight_pitch", vec![Limit::MinClearance(100_000)]);
    let stricter = rule("safe", vec![Limit::MinClearance(300_000)]);
    let rules = DrcRules::new(200_000).with_user_rules(&b, &[], vec![floor, looser, stricter]);
    let notes: Vec<String> = en_us(&rules.notes)
        .into_iter()
        .filter(|n| n.contains("fab floor"))
        .collect();
    assert_eq!(
        notes,
        [
            "DRC rule 'tight_pitch' asks min_clearance 0.1 mm, past the fab floor 'fab_clearance' of 0.15 mm"
        ]
    );
    let flags = rules.rule_flags(&b, &[]);
    let below: Vec<_> = flags
        .iter()
        .filter(|f| matches!(f.flag, RuleFlag::BelowFabFloor { .. }))
        .collect();
    assert_eq!(below.len(), 1, "{flags:?}");
    assert_eq!(below[0].rule, "tight_pitch");
    assert!(is_fab_rule("fab_clearance") && !is_fab_rule("safe"));
}

#[test]
fn a_fab_floor_holds_only_where_its_scope_reaches() {
    const OUTER: u32 = 1 | 1 << 31;
    const INNER: u32 = !OUTER;
    let b = board(vec![], vec![], vec![]);
    let on = |name: &str, layers: u32, nm: i64| UserRule {
        layers: Some(layers),
        ..rule(name, vec![Limit::MinClearance(nm)])
    };
    let rules = vec![
        rule("fab_clearance", vec![Limit::MinClearance(100_000)]),
        on("fab_inner", INNER, 200_000),
        on("outer", OUTER, 150_000),
        on("inner", INNER, 150_000),
    ];
    let rules = DrcRules::new(200_000).with_user_rules(&b, &[], rules);
    let notes: Vec<String> = en_us(&rules.notes)
        .into_iter()
        .filter(|n| n.contains("fab floor"))
        .collect();
    assert_eq!(
        notes,
        ["DRC rule 'inner' asks min_clearance 0.15 mm, past the fab floor 'fab_inner' of 0.2 mm"]
    );
}

#[test]
fn every_limit_names_the_kind_of_its_finding_and_back() {
    for &limit in LimitKind::ALL {
        let kind = limit.violation();
        assert!(kind.limits().contains(&limit), "{limit:?} -> {kind:?}");
    }
    // A short is a clearance broken to 0: its limit makes clearance findings.
    for kind in ViolationKind::ALL
        .into_iter()
        .filter(|k| *k != ViolationKind::Short)
    {
        for limit in kind.limits() {
            assert_eq!(limit.violation(), kind);
        }
    }
}

#[test]
fn a_broad_rule_is_not_below_a_more_specific_fab_floor() {
    const INNER: u32 = !(1 | 1 << 31);
    let b = board(vec![], vec![], vec![]);
    let floor = UserRule {
        layers: Some(INNER),
        ..rule("fab_inner", vec![Limit::MinClearance(200_000)])
    };
    // The board-wide rule loses to the inner-layer floor on inner layers
    // and meets no floor elsewhere: nothing to say.
    let broad = rule("broad", vec![Limit::MinClearance(100_000)]);
    let rules = DrcRules::new(200_000).with_user_rules(&b, &[], vec![floor, broad]);
    assert!(
        !en_us(&rules.notes).iter().any(|n| n.contains("fab floor")),
        "{:?}",
        rules.notes
    );
    let flags = rules.rule_flags(&b, &[]);
    assert!(
        !flags
            .iter()
            .any(|f| matches!(f.flag, RuleFlag::BelowFabFloor { .. })),
        "{flags:?}"
    );
}

#[test]
fn a_via_under_both_its_diameter_and_its_annular_ring_is_two_findings() {
    let mut v = via(1, (5.0, 5.0), 1);
    v.diameter = 0.4;
    v.drill = 0.3;
    let b = board(vec![], vec![], vec![v]);
    let limits = vec![
        Limit::MinViaDiameter(500_000),
        Limit::MinAnnularRing(100_000),
    ];
    let found = report(&b, vec![rule("fab_via", limits)]);
    let mut kinds: Vec<_> = found
        .violations
        .iter()
        .map(|v| v.kind)
        .filter(|k| matches!(k, ViolationKind::AnnularRing | ViolationKind::ViaDiameter))
        .collect();
    kinds.sort_by_key(|k| k.rule_id());
    assert_eq!(
        kinds,
        [ViolationKind::AnnularRing, ViolationKind::ViaDiameter],
        "two measurements, two findings"
    );
}

/// A via (0.6 mm at (5, 0)) is checked against the surface pads of its
/// net near it: one under it, one 0.1 mm off; a far pad and a pad of
/// another net are no finding.
#[test]
fn a_via_is_checked_against_the_near_pads_of_its_net() {
    let smd = |n: u128, x: f64, net: u32| pad(n, (x, 0.0), net, PadType::Smd, "TopCopper");
    let pads = vec![
        smd(1, 5.0, 1),
        smd(2, 5.9, 1),
        smd(3, 10.0, 1),
        smd(4, 4.2, 2),
    ];
    let b = board(
        vec![footprint(1, pads)],
        vec![],
        vec![via(1, (5.0, 0.0), 1)],
    );
    let found = report(&b, vec![rule("vip", vec![Limit::MinViaPadGap(200_000)])]);
    let mut gaps: Vec<(ItemRef, i64)> = found
        .violations
        .iter()
        .filter(|v| v.kind == ViolationKind::ViaInPad)
        .map(|v| (v.items[0].min(v.items[1]), v.measured_nm))
        .collect();
    gaps.sort_unstable();
    let pad_ref = |n: u128| ItemRef::Pad {
        footprint: super::tests::id(1001),
        pad: super::tests::id(n),
    };
    assert_eq!(gaps.len(), 2, "{gaps:?}");
    assert_eq!(gaps[0], (pad_ref(1), 0));
    assert_eq!(gaps[1].0, pad_ref(2));
    assert!((99_000..=101_000).contains(&gaps[1].1), "{gaps:?}");
}

/// The via-in-pad findings of a via (0.6 mm at (5, 0)) and one surface pad
/// of its net at (6, 0), 0.3 mm at its base: `faces` its copper layers and
/// its sizes on the top and the bottom.
fn via_pad_findings(faces: &[&str], top: f64, bottom: f64) -> Vec<Violation> {
    use signex_types::pcb::{LayerSizes, Point};
    let mut layered = pad(1, (6.0, 0.0), 1, PadType::Smd, "TopCopper");
    layered.layers = faces.iter().map(|face| face.to_string()).collect();
    layered.size = Point::new(0.3, 0.3);
    layered.layer_sizes = Some(LayerSizes::TopMiddleBottom {
        top: Point::new(top, top),
        middle: Point::new(0.3, 0.3),
        bottom: Point::new(bottom, bottom),
    });
    let b = board(
        vec![footprint(1, vec![layered])],
        vec![],
        vec![via(1, (5.0, 0.0), 1)],
    );
    let found = report(&b, vec![rule("vip", vec![Limit::MinViaPadGap(200_000)])]);
    (found.violations.into_iter())
        .filter(|v| v.kind == ViolationKind::ViaInPad)
        .collect()
}

/// #4309: a pad is measured on each layer at its size there. Its base
/// (0.3 mm) leaves 0.55 mm to the via, but its 1.5 mm top face covers the
/// via's edge.
#[test]
fn a_per_layer_pad_meets_a_via_at_its_size_on_that_layer() {
    let found = via_pad_findings(&["TopCopper"], 1.5, 0.3);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].measured_nm, 0);
    // Its base size alone keeps clear of the via.
    assert!(via_pad_findings(&["TopCopper"], 0.3, 0.3).is_empty());
    // A bottom-only pad is measured at its bottom (base) size, not its top.
    assert!(via_pad_findings(&["BottomCopper"], 1.5, 0.3).is_empty());
}

/// #4309: a pad whose two faces both reach the via, at two sizes, is one
/// finding on both layers, not one per face.
#[test]
fn a_pad_reaching_a_via_on_two_faces_is_one_finding() {
    use signex_types::pcb_layer::CopperLayer;
    let found = via_pad_findings(&["TopCopper", "BottomCopper"], 1.5, 1.2);
    assert_eq!(found.len(), 1, "{found:?}");
    let both = (1 << pcb_geom::layer_bit(CopperLayer::Top))
        | (1 << pcb_geom::layer_bit(CopperLayer::Bottom));
    assert_eq!(found[0].layers & both, both, "{:b}", found[0].layers);
    // The closest face decides the gap: the top covers the via's edge.
    assert_eq!(found[0].measured_nm, 0);
    // With the top at its base size only the 1.2 mm bottom face reaches
    // the via, 0.1 mm off its edge: measured at the bottom's own size.
    let found = via_pad_findings(&["TopCopper", "BottomCopper"], 0.3, 1.2);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        (99_000..=101_000).contains(&found[0].measured_nm),
        "{found:?}"
    );
}

#[test]
fn a_positive_sub_nm_mask_strip_is_a_sliver_but_contact_is_not() {
    use super::tests::track;
    for (y, expected) in [(2.15, false), (2.150001, true), (2.150002, true)] {
        let mut tracks = vec![
            track(1, (0.0, 0.0), (3.0, 4.0), 1, "TopCopper"),
            track(2, (1.3, y), (1.3, y + 1.0), 1, "TopCopper"),
        ];
        for t in &mut tracks {
            t.attributes.solder_mask = MaskExpansion::Manual { mm: 0.0 };
        }
        let b = board(vec![], tracks, vec![]);
        let result = report(&b, vec![rule("mask", vec![Limit::MinMaskSliver(100_000)])]);
        assert_eq!(
            result
                .violations
                .iter()
                .any(|v| v.kind == ViolationKind::MaskSliver),
            expected,
            "y = {y}"
        );
    }
}
