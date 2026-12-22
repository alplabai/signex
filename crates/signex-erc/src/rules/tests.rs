use super::*;
use crate::context::{
    ErcChildSheet, ErcJunction, ErcLabel, ErcPin, ErcSheetPin, ErcSymbol, ErcWire, PaperSize,
};
use signex_types::schematic::{LabelType, PinDirection, Point};
use std::collections::HashMap;
use uuid::Uuid;

fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}

/// Every rule must emit exactly `RuleKind::default_severity()` (#346). If a
/// rule hard-codes a different level, the ERC dialog's highlighted chip
/// disagrees with the Messages panel for that rule. The sole exception is
/// `BadHierSheetPin`, which deliberately grades its findings: structural
/// breakage (duplicate pins) is an Error, advisory findings (no pins, an
/// unexposed hierarchical label) are Warnings.
#[test]
fn every_rule_emits_its_default_severity() {
    use crate::fixtures::violations_for;
    use crate::{RuleKind, Severity};
    for kind in RuleKind::ALL {
        let found = violations_for(kind);
        assert!(!found.is_empty(), "fixture for {kind:?} produced nothing");
        if kind == RuleKind::BadHierSheetPin {
            assert!(found.iter().any(|v| v.severity == Severity::Error));
            assert!(found.iter().any(|v| v.severity == Severity::Warning));
            continue;
        }
        for v in found {
            assert_eq!(
                v.severity,
                kind.default_severity(),
                "{kind:?} emits {:?} but default_severity() says {:?}",
                v.severity,
                kind.default_severity(),
            );
        }
    }
}

fn wire(a: Point, b: Point) -> ErcWire {
    ErcWire {
        uuid: Uuid::nil(),
        start: a,
        end: b,
    }
}

fn power_label(text: &str, pos: Point) -> ErcLabel {
    ErcLabel {
        uuid: Uuid::nil(),
        text: text.into(),
        position: pos,
        label_type: LabelType::Power,
    }
}

fn power_port(value: &str, pos: Point) -> ErcSymbol {
    ErcSymbol {
        uuid: Uuid::nil(),
        reference: "#PWR01".into(),
        instance_designators: Vec::new(),
        lib_id: String::new(),
        unit: 1,
        value: value.into(),
        footprint: String::new(),
        on_board: true,
        unit_count: 1,
        position: pos,
        is_power: true,
        pins: Vec::new(),
        attrs: HashMap::new(),
    }
}

fn net_label(text: &str, pos: Point) -> ErcLabel {
    ErcLabel {
        uuid: Uuid::nil(),
        text: text.into(),
        position: pos,
        label_type: LabelType::Net,
    }
}

fn global_label(text: &str, pos: Point) -> ErcLabel {
    ErcLabel {
        uuid: Uuid::nil(),
        text: text.into(),
        position: pos,
        label_type: LabelType::Global,
    }
}

/// A non-power symbol with a single pin, its `connected` flag set
/// exactly as `signex_net::ConnectedPoints` would compute it — these
/// tests build `ErcContext` by hand (below the projection step), so the
/// flag is the fixture's job here.
fn symbol_with_pin(reference: &str, world_pos: Point, connected: bool) -> ErcSymbol {
    ErcSymbol {
        uuid: Uuid::nil(),
        reference: reference.into(),
        instance_designators: Vec::new(),
        lib_id: String::new(),
        unit: 1,
        value: String::new(),
        footprint: String::new(),
        on_board: true,
        unit_count: 1,
        position: world_pos,
        is_power: false,
        pins: vec![ErcPin {
            world_pos,
            local_pos: world_pos,
            number: "1".into(),
            electrical_type: PinDirection::Passive,
            required: true,
            connected,
        }],
        attrs: HashMap::new(),
    }
}

fn ctx(
    wires: Vec<ErcWire>,
    junctions: Vec<ErcJunction>,
    labels: Vec<ErcLabel>,
    symbols: Vec<ErcSymbol>,
) -> ErcContext {
    ErcContext {
        paper_size: PaperSize::A4,
        symbols,
        wires,
        buses: Vec::new(),
        labels,
        junctions,
        no_connects: Vec::new(),
        no_erc_directives: Vec::new(),
        directives: Vec::new(),
        bus_entries: Vec::new(),
        child_sheets: Vec::new(),
        nets: Vec::new(),
        children: HashMap::new(),
        key: None,
        harness: Default::default(),
        images: Vec::new(),
        timing: Default::default(),
        class_conflicts: Vec::new(),
        lone_pairs: Vec::new(),
        layout: Default::default(),
    }
}

#[test]
fn missing_power_flag_honors_a_t_junction() {
    // A +3V3 port at (10,0) on the horizontal wire; a matching +3V3 label at
    // (5,5) on a vertical wire that ends on the horizontal's interior, joined
    // by a junction at (5,0). Port and label share a net only *through* the
    // T-junction — which the shared connectivity merges, so the port is
    // cross-referenced and NOT flagged. (The old inline pass only `find`-ed
    // junctions, split the net, and false-flagged this.)
    let c = ctx(
        vec![
            wire(pt(0.0, 0.0), pt(10.0, 0.0)),
            wire(pt(5.0, 0.0), pt(5.0, 5.0)),
        ],
        vec![ErcJunction {
            position: pt(5.0, 0.0),
        }],
        vec![power_label("+3V3", pt(5.0, 5.0))],
        vec![power_port("+3V3", pt(10.0, 0.0))],
    );
    let mut out = Vec::new();
    missing_power_flag(&c, &mut out);
    assert!(
        out.is_empty(),
        "port cross-referenced through the T-junction: {out:?}"
    );
}

#[test]
fn missing_power_flag_reads_the_port_net_at_its_pin_tip() {
    // Issue #675: the port's origin is NOT its connection point. Here the
    // symbol origin sits off every wire while its pin tip lands on the wire
    // that carries the same-name label — the net `build_netlist` assigns the
    // port. Looking up the origin hands the port a singleton root and
    // false-flags it.
    let mut port = power_port("+3V3", pt(100.0, 100.0));
    port.pins.push(ErcPin {
        world_pos: pt(10.0, 0.0),
        local_pos: pt(10.0, 0.0),
        number: "1".into(),
        electrical_type: PinDirection::PowerInput,
        required: true,
        connected: true,
    });
    let c = ctx(
        vec![wire(pt(0.0, 0.0), pt(10.0, 0.0))],
        Vec::new(),
        vec![power_label("+3V3", pt(0.0, 0.0))],
        vec![port],
    );
    let mut out = Vec::new();
    missing_power_flag(&c, &mut out);
    assert!(
        out.is_empty(),
        "port pin tip is on the labelled net: {out:?}"
    );
}

#[test]
fn missing_power_flag_fires_when_no_same_net_label() {
    // Same port, but the +3V3 label sits on a disjoint wire with nothing
    // tying it to the port's net → not cross-referenced → flagged.
    let c = ctx(
        vec![
            wire(pt(0.0, 0.0), pt(10.0, 0.0)),
            wire(pt(50.0, 0.0), pt(60.0, 0.0)),
        ],
        Vec::new(),
        vec![power_label("+3V3", pt(50.0, 0.0))],
        vec![power_port("+3V3", pt(10.0, 0.0))],
    );
    let mut out = Vec::new();
    missing_power_flag(&c, &mut out);
    assert_eq!(
        out.len(),
        1,
        "port on a net with no same-name label is flagged"
    );
}

// -----------------------------------------------------------------------
// Issue #388 regressions — rules must agree with `build_netlist` on
// mid-wire (interior) label/pin placements and through-junction taps.
// -----------------------------------------------------------------------

#[test]
fn unused_pin_trusts_a_through_junction_tap() {
    // A single wire (0,0)-(10,0) with a junction dot mid-span at (5,0) — a
    // pin tapping exactly there is connected (D5.3), the same as
    // `signex_net::ConnectedPoints` computes. The old `unused_pin` never
    // consulted junctions at all when re-deriving connectivity, so it
    // would have false-flagged this pin.
    let c = ctx(
        vec![wire(pt(0.0, 0.0), pt(10.0, 0.0))],
        vec![ErcJunction {
            position: pt(5.0, 0.0),
        }],
        Vec::new(),
        vec![symbol_with_pin("R1", pt(5.0, 0.0), true)],
    );
    let mut out = Vec::new();
    unused_pin(&c, &mut out);
    assert!(
        out.is_empty(),
        "a pin tapping a wire interior through a junction is not unused: {out:?}"
    );
}

#[test]
fn unused_pin_still_fires_when_not_connected() {
    // Sanity check: `unused_pin` still reads `connected == false`.
    let c = ctx(
        Vec::new(),
        Vec::new(),
        Vec::new(),
        vec![symbol_with_pin("R1", pt(5.0, 0.0), false)],
    );
    let mut out = Vec::new();
    unused_pin(&c, &mut out);
    assert_eq!(out.len(), 1, "a genuinely unconnected pin is still flagged");
}

#[test]
fn net_label_conflict_catches_wire_interior_labels() {
    // Two conflicting Net labels both sit on the *interior* of the same
    // wire — no endpoints involved. Without anchoring each label to the
    // wire, each lands on its own singleton root and the conflict is
    // missed entirely.
    let c = ctx(
        vec![wire(pt(0.0, 0.0), pt(10.0, 0.0))],
        Vec::new(),
        vec![net_label("A", pt(3.0, 0.0)), net_label("B", pt(7.0, 0.0))],
        Vec::new(),
    );
    let mut out = Vec::new();
    net_label_conflict(&c, &mut out);
    assert_eq!(
        out.len(),
        1,
        "conflicting Net labels on one wire's interior are flagged: {out:?}"
    );
}

#[test]
fn orphan_label_accepts_a_power_label_on_a_wire_interior() {
    // A Power label sits mid-span, not at either endpoint.
    let c = ctx(
        vec![wire(pt(0.0, 0.0), pt(10.0, 0.0))],
        Vec::new(),
        vec![power_label("+3V3", pt(5.0, 0.0))],
        Vec::new(),
    );
    let mut out = Vec::new();
    orphan_label(&c, &mut out);
    assert!(
        out.is_empty(),
        "a Power label on a wire interior is not orphaned: {out:?}"
    );
}

#[test]
fn hier_port_disconnected_accepts_a_global_label_on_a_wire_interior() {
    // A Global label sits mid-span, not at either endpoint.
    let c = ctx(
        vec![wire(pt(0.0, 0.0), pt(10.0, 0.0))],
        Vec::new(),
        vec![global_label("VBUS", pt(5.0, 0.0))],
        Vec::new(),
    );
    let mut out = Vec::new();
    hier_port_disconnected(&c, &mut out);
    assert!(
        out.is_empty(),
        "a Global label on a wire interior is on-wire: {out:?}"
    );
}

#[test]
fn missing_power_flag_accepts_a_mid_wire_cross_ref_label() {
    // The +3V3 label sits mid-span on the same wire the +3V3 port's pin
    // terminates on — connected only via interior anchoring, not a
    // shared endpoint or junction.
    let c = ctx(
        vec![wire(pt(0.0, 0.0), pt(10.0, 0.0))],
        Vec::new(),
        vec![power_label("+3V3", pt(5.0, 0.0))],
        vec![power_port("+3V3", pt(10.0, 0.0))],
    );
    let mut out = Vec::new();
    missing_power_flag(&c, &mut out);
    assert!(
        out.is_empty(),
        "port cross-referenced by a mid-wire label is not flagged: {out:?}"
    );
}

// -----------------------------------------------------------------------
// Anchor-then-sample must not be order-dependent on label document order
// (follow-up to #388): a wire T where wB ends on wA's interior with NO
// junction. wA = (0,0)-(10,0), wB = (5,0)-(5,10). The T point (5,0) is
// simultaneously wA's interior and wB's own endpoint, so anchoring one
// label there re-roots the whole class — sampling that root before a
// later label's anchoring union used to cache a stale root.
// -----------------------------------------------------------------------

#[test]
fn net_label_conflict_is_independent_of_label_order() {
    let wires = vec![
        wire(pt(0.0, 0.0), pt(10.0, 0.0)),
        wire(pt(5.0, 0.0), pt(5.0, 10.0)),
    ];
    let n1 = net_label("N1", pt(5.0, 5.0)); // wB interior
    let n2 = net_label("N2", pt(5.0, 0.0)); // the T point

    let forward = ctx(
        wires.clone(),
        Vec::new(),
        vec![n1.clone(), n2.clone()],
        Vec::new(),
    );
    let mut out_fwd = Vec::new();
    net_label_conflict(&forward, &mut out_fwd);

    let reverse = ctx(wires, Vec::new(), vec![n2, n1], Vec::new());
    let mut out_rev = Vec::new();
    net_label_conflict(&reverse, &mut out_rev);

    assert_eq!(
        out_fwd.len(),
        1,
        "N1/N2 share a net through the T and conflict: {out_fwd:?}"
    );
    assert_eq!(
        out_fwd.len(),
        out_rev.len(),
        "verdict must not depend on label document order (fwd={out_fwd:?}, rev={out_rev:?})"
    );
}

#[test]
fn missing_power_flag_is_independent_of_label_order() {
    let wires = vec![
        wire(pt(0.0, 0.0), pt(10.0, 0.0)),
        wire(pt(5.0, 0.0), pt(5.0, 10.0)),
    ];
    let power = power_label("+3V3", pt(5.0, 5.0)); // wB interior
    let other = net_label("X", pt(5.0, 0.0)); // the T point
    let port = power_port("+3V3", pt(5.0, 10.0)); // wB's far endpoint

    let forward = ctx(
        wires.clone(),
        Vec::new(),
        vec![power.clone(), other.clone()],
        vec![port.clone()],
    );
    let mut out_fwd = Vec::new();
    missing_power_flag(&forward, &mut out_fwd);

    let reverse = ctx(wires, Vec::new(), vec![other, power], vec![port]);
    let mut out_rev = Vec::new();
    missing_power_flag(&reverse, &mut out_rev);

    assert!(
        out_fwd.is_empty(),
        "port cross-referenced through the T is not flagged: {out_fwd:?}"
    );
    assert_eq!(
        out_fwd.len(),
        out_rev.len(),
        "verdict must not depend on label document order (fwd={out_fwd:?}, rev={out_rev:?})"
    );
}

fn bus_ctx(buses: Vec<crate::context::ErcBus>, labels: Vec<ErcLabel>) -> ErcContext {
    ErcContext {
        buses,
        labels,
        ..ctx(Vec::new(), Vec::new(), Vec::new(), Vec::new())
    }
}

fn bus(a: Point, b: Point) -> crate::context::ErcBus {
    crate::context::ErcBus {
        uuid: Uuid::nil(),
        start: a,
        end: b,
    }
}

#[test]
fn bus_bit_width_mismatch_catches_mid_bus_range_labels() {
    // Regression for issue #395: both range labels sit on the bus INTERIOR
    // — where users actually place them — not on an endpoint. Unanchored,
    // each landed on its own singleton root, no group ever reached the
    // `len() >= 2` needed to compare widths, and the mismatch went unsaid.
    let buses = vec![bus(pt(0.0, 0.0), pt(10.0, 0.0))];
    let labels = vec![
        net_label("D[0..7]", pt(3.0, 0.0)),
        net_label("D[0..3]", pt(7.0, 0.0)),
    ];
    let mut out = Vec::new();
    width_rule(&bus_ctx(buses, labels), &mut out);
    assert_eq!(
        out.len(),
        1,
        "a mid-bus width mismatch must be reported: {out:?}"
    );
}

#[test]
fn bus_bit_width_mismatch_still_catches_endpoint_range_labels() {
    // Guard: the case that already worked before #395 must keep working —
    // anchoring an endpoint label is a no-op union.
    let buses = vec![bus(pt(0.0, 0.0), pt(10.0, 0.0))];
    let labels = vec![
        net_label("D[0..7]", pt(0.0, 0.0)),
        net_label("D[0..3]", pt(10.0, 0.0)),
    ];
    let mut out = Vec::new();
    width_rule(&bus_ctx(buses, labels), &mut out);
    assert_eq!(out.len(), 1, "endpoint mismatch still fires: {out:?}");
}

#[test]
fn bus_bit_width_mismatch_accepts_matching_mid_bus_widths() {
    // Anchoring must not turn into a false-positive engine: two mid-span
    // labels that agree on the width are grouped together now (they were
    // two singletons before) and must still report nothing.
    let buses = vec![bus(pt(0.0, 0.0), pt(10.0, 0.0))];
    let labels = vec![
        net_label("D[0..7]", pt(3.0, 0.0)),
        net_label("D[0..7]", pt(7.0, 0.0)),
    ];
    let mut out = Vec::new();
    width_rule(&bus_ctx(buses, labels), &mut out);
    assert!(
        out.is_empty(),
        "matching widths are not a mismatch: {out:?}"
    );
}

#[test]
fn bus_bit_width_mismatch_keeps_separate_buses_apart() {
    // Anchoring is per-segment, not global: two disjoint buses each with
    // their own range label are two groups of one, so differing widths
    // across unrelated buses are not a mismatch.
    let buses = vec![
        bus(pt(0.0, 0.0), pt(10.0, 0.0)),
        bus(pt(0.0, 50.0), pt(10.0, 50.0)),
    ];
    let labels = vec![
        net_label("D[0..7]", pt(5.0, 0.0)),
        net_label("A[0..3]", pt(5.0, 50.0)),
    ];
    let mut out = Vec::new();
    width_rule(&bus_ctx(buses, labels), &mut out);
    assert!(
        out.is_empty(),
        "unrelated buses must not be compared: {out:?}"
    );
}

#[test]
fn bus_bit_width_mismatch_ignores_a_label_off_every_bus() {
    // A range label floating off the bus stays its own root and never
    // joins the bundle — anchoring must not attract anything nearby.
    let buses = vec![bus(pt(0.0, 0.0), pt(10.0, 0.0))];
    let labels = vec![
        net_label("D[0..7]", pt(5.0, 0.0)),
        net_label("D[0..3]", pt(5.0, 25.0)),
    ];
    let mut out = Vec::new();
    width_rule(&bus_ctx(buses, labels), &mut out);
    assert!(
        out.is_empty(),
        "an off-bus label must not join the bundle: {out:?}"
    );
}

// ---------------------------------------------------------------------------
// Issue #404 regressions — every rule that groups by net must read the SAME
// topology `build_netlist` derives: physical connectivity *plus* the
// same-name label merge. A rule that merges nothing reports more nets than
// exist; a rule that merges only its own filtered label subset misses joins
// made by the label kinds it filtered out.
// ---------------------------------------------------------------------------

#[test]
fn net_label_conflict_sees_a_join_made_by_a_global_label() {
    // Two disjoint wires. Each carries one Net label and the SAME Global
    // label `VCC`. The Global merge makes them one net, so `build_netlist`
    // returns a single net named `VCC` and BOTH signal names silently vanish
    // — a real conflict the user must be told about. Merging only the
    // Net-filtered subset never sees the join (SIG1 and SIG2 share no text)
    // and reported nothing.
    let c = ctx(
        vec![
            wire(pt(0.0, 0.0), pt(10.0, 0.0)),
            wire(pt(50.0, 0.0), pt(60.0, 0.0)),
        ],
        Vec::new(),
        vec![
            net_label("SIG1", pt(0.0, 0.0)),
            global_label("VCC", pt(10.0, 0.0)),
            net_label("SIG2", pt(50.0, 0.0)),
            global_label("VCC", pt(60.0, 0.0)),
        ],
        Vec::new(),
    );
    let mut out = Vec::new();
    net_label_conflict(&c, &mut out);
    assert_eq!(
        out.len(),
        1,
        "a Global label joining two differently-named Net labels is a conflict: {out:?}"
    );
    assert!(
        out[0].message.contains("SIG1") && out[0].message.contains("SIG2"),
        "conflict must name both dropped signals: {}",
        out[0].message
    );
}

#[test]
fn missing_power_flag_honors_a_third_label_name_merge() {
    // Port `+3V3` sits on wire A, which carries no `+3V3` label of its own.
    // A Net label `VDD` on wire A and another on wire B merge the two into
    // one net, and wire B carries the `+3V3` label. The port IS therefore
    // cross-referenced on its real net → no diagnostic. Without the
    // same-name merge the two wires stay separate and this false-positived.
    let c = ctx(
        vec![
            wire(pt(0.0, 0.0), pt(10.0, 0.0)),
            wire(pt(50.0, 0.0), pt(60.0, 0.0)),
        ],
        Vec::new(),
        vec![
            net_label("VDD", pt(0.0, 0.0)),
            net_label("VDD", pt(50.0, 0.0)),
            power_label("+3V3", pt(60.0, 0.0)),
        ],
        vec![power_port("+3V3", pt(10.0, 0.0))],
    );
    let mut out = Vec::new();
    missing_power_flag(&c, &mut out);
    assert!(
        out.is_empty(),
        "port cross-referenced through a third label's name merge: {out:?}"
    );
}

#[test]
fn missing_power_flag_still_fires_on_a_bare_net_beside_a_merged_pair() {
    // MD-12 guard against over-merging: the port's own wire is bare. Two OTHER
    // wires each carry `+3V3` and merge with each other by name — that merge
    // must not drag the port's unrelated net in. The port is still uncrossed
    // and must be flagged exactly once.
    let c = ctx(
        vec![
            wire(pt(0.0, 0.0), pt(10.0, 0.0)),
            wire(pt(50.0, 0.0), pt(60.0, 0.0)),
            wire(pt(100.0, 0.0), pt(110.0, 0.0)),
        ],
        Vec::new(),
        vec![
            power_label("+3V3", pt(50.0, 0.0)),
            power_label("+3V3", pt(100.0, 0.0)),
        ],
        vec![power_port("+3V3", pt(10.0, 0.0))],
    );
    let mut out = Vec::new();
    missing_power_flag(&c, &mut out);
    assert_eq!(
        out.len(),
        1,
        "a name merge elsewhere must not suppress a bare port's net: {out:?}"
    );
}

/// A power port whose origin is `origin` and whose single pin tip is `tip`.
fn power_port_with_tip(value: &str, origin: Point, tip: Point) -> ErcSymbol {
    let mut port = power_port(value, origin);
    port.uuid = Uuid::now_v7();
    port.pins = vec![ErcPin {
        world_pos: tip,
        local_pos: tip,
        number: "1".into(),
        electrical_type: PinDirection::PowerInput,
        required: true,
        connected: false,
    }];
    port
}

#[test]
fn power_port_short_fires_when_tips_meet_though_origins_differ() {
    let tip = Point::new(10.0, 10.0);
    let c = ctx(
        vec![],
        vec![],
        vec![],
        vec![
            power_port_with_tip("GND", Point::new(0.0, 0.0), tip),
            power_port_with_tip("VCC", Point::new(20.0, 20.0), tip),
        ],
    );
    let mut out = Vec::new();
    power_port_short(&c, &mut out);
    assert_eq!(out.len(), 1, "{out:?}");
}

#[test]
fn power_port_short_ignores_same_origin_when_tips_differ() {
    let origin = Point::new(5.0, 5.0);
    let c = ctx(
        vec![],
        vec![],
        vec![],
        vec![
            power_port_with_tip("GND", origin, Point::new(5.0, 6.0)),
            power_port_with_tip("VCC", origin, Point::new(5.0, 9.0)),
        ],
    );
    let mut out = Vec::new();
    power_port_short(&c, &mut out);
    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn power_port_short_fires_when_a_wire_joins_two_rails() {
    let c = ctx(
        vec![wire(pt(0.0, 0.0), pt(30.0, 0.0))],
        vec![],
        vec![],
        vec![
            power_port_with_tip("+5V", pt(0.0, -2.0), pt(0.0, 0.0)),
            power_port_with_tip("GND", pt(30.0, -2.0), pt(30.0, 0.0)),
        ],
    );
    let mut out = Vec::new();
    power_port_short(&c, &mut out);
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!(out[0].rule_kind, RuleKind::PowerPortShort);
    assert!(out[0].message.contains("+5V") && out[0].message.contains("GND"));
}

#[test]
fn power_port_short_ignores_rails_on_separate_nets() {
    let c = ctx(
        vec![
            wire(pt(0.0, 0.0), pt(10.0, 0.0)),
            wire(pt(0.0, 20.0), pt(10.0, 20.0)),
        ],
        vec![],
        vec![],
        vec![
            power_port_with_tip("+5V", pt(0.0, -2.0), pt(0.0, 0.0)),
            power_port_with_tip("GND", pt(0.0, 22.0), pt(0.0, 20.0)),
            power_port_with_tip("+5V", pt(10.0, -2.0), pt(10.0, 0.0)),
        ],
    );
    let mut out = Vec::new();
    power_port_short(&c, &mut out);
    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn power_port_short_ignores_a_pwr_flag_on_a_rail() {
    let mut flag = power_port_with_tip("PWR", pt(0.0, -2.0), pt(0.0, 0.0));
    flag.lib_id = "power:PWR_FLAG".into();
    let c = ctx(
        vec![wire(pt(0.0, 0.0), pt(30.0, 0.0))],
        vec![],
        vec![],
        vec![
            flag,
            power_port_with_tip("+5V", pt(30.0, -2.0), pt(30.0, 0.0)),
        ],
    );
    let mut out = Vec::new();
    power_port_short(&c, &mut out);
    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn power_port_short_names_every_rail_on_a_three_way_short() {
    let c = ctx(
        vec![
            wire(pt(0.0, 0.0), pt(30.0, 0.0)),
            wire(pt(30.0, 0.0), pt(60.0, 0.0)),
        ],
        vec![],
        vec![],
        vec![
            power_port_with_tip("+5V", pt(0.0, -2.0), pt(0.0, 0.0)),
            power_port_with_tip("GND", pt(30.0, -2.0), pt(30.0, 0.0)),
            power_port_with_tip("+3V3", pt(60.0, -2.0), pt(60.0, 0.0)),
        ],
    );
    let mut out = Vec::new();
    power_port_short(&c, &mut out);
    assert_eq!(out.len(), 1, "{out:?}");
    let m = &out[0].message;
    assert!(
        m.contains("+5V") && m.contains("GND") && m.contains("+3V3"),
        "{m}"
    );
}

fn child_sheet(filename: &str) -> ErcChildSheet {
    ErcChildSheet {
        uuid: Uuid::now_v7(),
        name: "Sub".into(),
        filename: filename.into(),
        position: pt(0.0, 0.0),
        pins: vec![ErcSheetPin {
            uuid: Uuid::now_v7(),
            name: "IN".into(),
            position: pt(1.0, 1.0),
            direction: String::new(),
            connected: false,
        }],
    }
}

#[test]
fn bad_hier_sheet_pin_reports_a_child_file_that_did_not_load() {
    let mut c = ctx(vec![], vec![], vec![], vec![]);
    c.child_sheets.push(child_sheet("missing.snxsch"));
    let mut out = Vec::new();
    bad_hier_sheet_pin(&c, &mut out);
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!(out[0].rule_kind, RuleKind::BadHierSheetPin);
    assert!(
        out[0].message.contains("missing.snxsch"),
        "{}",
        out[0].message
    );
}

#[test]
fn bad_hier_sheet_pin_does_not_report_a_missing_child_when_it_loaded() {
    let mut c = with_child(vec![], vec![]);
    c.child_sheets.push(child_sheet("child.snxsch"));
    let mut out = Vec::new();
    bad_hier_sheet_pin(&c, &mut out);
    assert!(
        out.iter()
            .all(|d| !d.message.contains("could not be loaded")),
        "{out:?}"
    );
}

#[test]
fn stacked_same_value_power_ports_are_not_reported_as_touching() {
    let tip = Point::new(10.0, 10.0);
    let c = ctx(
        vec![],
        vec![],
        vec![],
        vec![
            power_port_with_tip("GND", tip, tip),
            power_port_with_tip("GND", tip, tip),
        ],
    );
    let mut out = Vec::new();
    pins_touch_not_connected::pins_touch_not_connected(&c, &mut out);
    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn touching_power_port_is_named_by_value_with_port_advice() {
    let tip = Point::new(10.0, 10.0);
    let mut part = symbol_with_pin("R1", tip, false);
    part.uuid = Uuid::now_v7();
    let c = ctx(
        vec![],
        vec![],
        vec![],
        vec![part, power_port_with_tip("GND", tip, tip)],
    );
    let mut out = Vec::new();
    pins_touch_not_connected::pins_touch_not_connected(&c, &mut out);
    assert_eq!(out.len(), 1, "{out:?}");
    assert!(
        out[0].message.contains("GND power port"),
        "{}",
        out[0].message
    );
    assert!(
        out[0].message.contains("move the port"),
        "{}",
        out[0].message
    );
}

#[test]
fn a_gnd_vcc_touch_is_one_diagnostic_across_both_port_rules() {
    let tip = Point::new(10.0, 10.0);
    let c = ctx(
        vec![],
        vec![],
        vec![],
        vec![
            power_port_with_tip("GND", tip, tip),
            power_port_with_tip("VCC", tip, tip),
        ],
    );
    let mut out = Vec::new();
    power_port_short(&c, &mut out);
    pins_touch_not_connected::pins_touch_not_connected(&c, &mut out);
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!(out[0].rule_kind, RuleKind::PowerPortShort);
}

#[test]
fn net_label_conflict_checks_global_and_power_labels() {
    let on_wire = |a: ErcLabel, b: ErcLabel| {
        let c = ctx(
            vec![wire(pt(0.0, 0.0), pt(10.0, 0.0))],
            Vec::new(),
            vec![a, b],
            Vec::new(),
        );
        let mut out = Vec::new();
        net_label_conflict(&c, &mut out);
        out.len()
    };
    assert_eq!(
        on_wire(
            global_label("A", pt(2.0, 0.0)),
            global_label("B", pt(8.0, 0.0))
        ),
        1,
        "two differently named Global labels on one net conflict"
    );
    assert_eq!(
        on_wire(
            power_label("VCC", pt(2.0, 0.0)),
            net_label("SIG", pt(8.0, 0.0))
        ),
        1,
        "a Net label on a Power-named net conflicts"
    );
    assert_eq!(
        on_wire(
            power_label("VCC", pt(2.0, 0.0)),
            global_label("VCC", pt(8.0, 0.0))
        ),
        0,
        "the same name through different label types is not a conflict"
    );
}

#[test]
fn unused_pin_skips_do_not_connect_but_flags_unclassified() {
    for (dir, flagged) in [
        (PinDirection::DoNotConnect, false),
        (PinDirection::Unclassified, true),
    ] {
        let mut sym = symbol_with_pin("U1", pt(5.0, 0.0), false);
        sym.pins[0].electrical_type = dir;
        // Mirrors projection: neither type is `required`.
        sym.pins[0].required = false;
        let c = ctx(Vec::new(), Vec::new(), Vec::new(), vec![sym]);
        let mut out = Vec::new();
        unused_pin(&c, &mut out);
        assert_eq!(out.len(), usize::from(flagged), "{dir:?}: {out:?}");
    }
}

fn lib_symbol_ref(reference: &str, lib_id: &str, unit: u32) -> ErcSymbol {
    let mut s = symbol_with_pin(reference, pt(0.0, 0.0), true);
    s.lib_id = lib_id.into();
    s.unit = unit;
    s
}

fn with_child(top: Vec<ErcSymbol>, child: Vec<ErcSymbol>) -> ErcContext {
    let mut c = ctx(Vec::new(), Vec::new(), Vec::new(), top);
    let child = ctx(Vec::new(), Vec::new(), Vec::new(), child);
    c.children
        .insert("child.snxsch".into(), std::sync::Arc::new(child));
    c
}

#[test]
fn duplicate_ref_designator_flags_cross_sheet_duplicates() {
    let c = with_child(
        vec![lib_symbol_ref("R1", "Device:R", 1)],
        vec![lib_symbol_ref("R1", "Device:R", 1)],
    );
    let mut out = Vec::new();
    duplicate_ref_designator(&c, &mut out);
    assert_eq!(out.len(), 2, "{out:?}");
    assert!(out.iter().any(|d| d.message.contains("child.snxsch")));
}

#[test]
fn duplicate_ref_designator_allows_units_of_one_part_across_sheets() {
    let c = with_child(
        vec![lib_symbol_ref("U1", "Amp:LM358", 1)],
        vec![lib_symbol_ref("U1", "Amp:LM358", 2)],
    );
    let mut out = Vec::new();
    duplicate_ref_designator(&c, &mut out);
    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn duplicate_ref_designator_leaves_a_clash_inside_one_child_to_that_child() {
    let c = with_child(
        Vec::new(),
        vec![
            lib_symbol_ref("R1", "Device:R", 1),
            lib_symbol_ref("R1", "Device:R", 1),
        ],
    );
    let mut out = Vec::new();
    duplicate_ref_designator(&c, &mut out);
    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn duplicate_ref_designator_ignores_power_and_flag_symbols_across_sheets() {
    let mut top_flag = lib_symbol_ref("#FLG01", "power:PWR_FLAG", 1);
    top_flag.is_power = false; // `#` prefix alone must exclude it
    let mut top_pwr = lib_symbol_ref("#PWR01", "power:GND", 1);
    top_pwr.is_power = true;
    let c = with_child(
        vec![top_pwr, top_flag],
        vec![
            lib_symbol_ref("#PWR01", "power:GND", 1),
            lib_symbol_ref("#FLG01", "power:PWR_FLAG", 1),
        ],
    );
    let mut out = Vec::new();
    duplicate_ref_designator(&c, &mut out);
    assert!(out.is_empty(), "{out:?}");
}

/// The width rule alone, fed its own bus analysis.
fn width_rule(ctx: &ErcContext, out: &mut Vec<crate::diagnostic::Diagnostic>) {
    bus_bit_width_mismatch(ctx, &bus_analysis(ctx), out);
}

mod blank_labels;
mod bus_hier_tests;
mod bus_runs_tests;
mod bus_tests;
mod completeness_tests;
mod index_equivalence;
mod layout_parameter_tests;
mod layout_tests;
mod padded_names;
mod sheet_nets_tests;
mod sheet_pin_tests;
mod sheet_pin_tests_repeat;
mod sheet_rule_tests;

fn hier_label(text: &str, pos: Point) -> ErcLabel {
    ErcLabel {
        label_type: LabelType::Hierarchical,
        ..net_label(text, pos)
    }
}

fn run_multiple_names(c: &ErcContext) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    net_multiple_names(c, &mut out);
    out
}

#[test]
fn multiple_names_reports_a_hierarchical_and_a_local_name_with_both_locations() {
    let c = ctx(
        vec![wire(Point::new(0.0, 0.0), Point::new(10.0, 0.0))],
        vec![],
        vec![
            net_label("SDA", Point::new(0.0, 0.0)),
            hier_label("I2C_SDA", Point::new(10.0, 0.0)),
        ],
        vec![],
    );
    let out = run_multiple_names(&c);
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!(out[0].rule_kind, RuleKind::NetMultipleNames);
    let m = &out[0].message;
    assert!(m.contains("on this sheet, 'I2C_SDA' wins"), "{m}");
    assert!(m.contains("'SDA' at (0.00, 0.00)"), "{m}");
    assert!(m.contains("'I2C_SDA' at (10.00, 0.00)"), "{m}");
}

#[test]
fn multiple_names_reports_two_power_ports_joined_by_a_wire() {
    let c = ctx(
        vec![wire(Point::new(0.0, 0.0), Point::new(10.0, 0.0))],
        vec![],
        vec![],
        vec![
            power_port_with_tip("VDD", Point::new(0.0, 0.0), Point::new(0.0, 0.0)),
            power_port_with_tip("+3V3", Point::new(10.0, 0.0), Point::new(10.0, 0.0)),
        ],
    );
    let out = run_multiple_names(&c);
    assert_eq!(out.len(), 1, "{out:?}");
    assert!(
        out[0].message.contains("on this sheet, '+3V3' wins"),
        "{}",
        out[0].message
    );
    assert!(out[0].message.contains("'VDD'"), "{}", out[0].message);
}

#[test]
fn multiple_names_leaves_label_conflicts_to_net_label_conflict() {
    // Local `SDA` + global `I2C_SDA`: `NetLabelConflict` reports it, this rule
    // stays silent, so the user sees one finding, not two.
    // On the 1.27 mm grid so `OffGrid` stays quiet too.
    let c = ctx(
        vec![wire(Point::new(0.0, 0.0), Point::new(12.7, 0.0))],
        vec![],
        vec![
            net_label("SDA", Point::new(0.0, 0.0)),
            global_label("I2C_SDA", Point::new(12.7, 0.0)),
        ],
        vec![],
    );
    assert!(run_multiple_names(&c).is_empty());
    let all = crate::engine::run_all(&c);
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].rule_kind, RuleKind::NetLabelConflict);
}

#[test]
fn multiple_names_ignores_one_name_repeated() {
    let c = ctx(
        vec![wire(Point::new(0.0, 0.0), Point::new(10.0, 0.0))],
        vec![],
        vec![
            net_label("SDA", Point::new(0.0, 0.0)),
            hier_label("SDA", Point::new(10.0, 0.0)),
        ],
        vec![],
    );
    assert!(run_multiple_names(&c).is_empty());
}

#[test]
fn multiple_names_is_suppressed_by_a_no_erc_on_any_of_the_names() {
    // `I2C_SDA` wins and carries the marker; the No-ERC sits on the loser.
    let mut c = ctx(
        vec![wire(Point::new(0.0, 0.0), Point::new(10.0, 0.0))],
        vec![],
        vec![
            net_label("SDA", Point::new(0.0, 0.0)),
            hier_label("I2C_SDA", Point::new(10.0, 0.0)),
        ],
        vec![],
    );
    assert_eq!(run_multiple_names(&c).len(), 1);
    c.no_erc_directives.push(crate::context::ErcNoErcDirective {
        position: Point::new(0.0, 0.0),
        rules: Vec::new(),
    });
    assert!(run_multiple_names(&c).is_empty());
}

#[test]
fn a_wire_on_a_bus_entrys_far_end_is_not_dangling() {
    // The entry's bus end is (25.4, 12.7); its far end (27.94, 15.24) is where
    // the wire attaches. The wire's other end carries a net label.
    let mut c = ctx(
        vec![wire(pt(27.94, 15.24), pt(40.64, 15.24))],
        Vec::new(),
        vec![ErcLabel {
            uuid: Uuid::nil(),
            text: "D0".into(),
            position: pt(40.64, 15.24),
            label_type: LabelType::Net,
        }],
        Vec::new(),
    );
    c.bus_entries.push(crate::context::ErcBusEntry {
        uuid: Uuid::nil(),
        position: pt(25.4, 12.7),
        size: (2.54, 2.54),
    });
    let mut out = Vec::new();
    dangling_wire(&c, &mut out);
    assert!(out.is_empty(), "wire meets the entry's far end: {out:?}");
}

#[test]
fn a_wire_ending_on_a_sheet_pin_is_not_dangling() {
    // Issue #1834: `child_sheet` puts its IN pin at (1, 1); the wire's other
    // end carries a net label, so neither end may be reported.
    let mut c = ctx(
        vec![wire(pt(1.0, 1.0), pt(10.0, 1.0))],
        Vec::new(),
        vec![ErcLabel {
            uuid: Uuid::nil(),
            text: "IN".into(),
            position: pt(10.0, 1.0),
            label_type: LabelType::Net,
        }],
        Vec::new(),
    );
    c.child_sheets.push(child_sheet("child.snxsch"));
    let mut out = Vec::new();
    dangling_wire(&c, &mut out);
    assert!(out.is_empty(), "wire ends on a sheet pin: {out:?}");
}

#[test]
fn a_wire_end_beside_a_sheet_pin_still_dangles() {
    let mut c = ctx(
        vec![wire(pt(3.54, 1.0), pt(10.0, 1.0))],
        Vec::new(),
        vec![ErcLabel {
            uuid: Uuid::nil(),
            text: "IN".into(),
            position: pt(10.0, 1.0),
            label_type: LabelType::Net,
        }],
        Vec::new(),
    );
    c.child_sheets.push(child_sheet("child.snxsch"));
    let mut out = Vec::new();
    dangling_wire(&c, &mut out);
    assert_eq!(out.len(), 1, "the free end is still dangling: {out:?}");
}

#[test]
fn orphan_label_accepts_a_label_on_a_sheet_pin() {
    // Issue #1876: `child_sheet` puts its IN pin at (1, 1). `build_netlist`
    // anchors a sheet pin and a label at the same point into one net, so a
    // Net or Power label sitting on the pin with no wire is not orphaned.
    let mut c = ctx(
        Vec::new(),
        Vec::new(),
        vec![
            net_label("IN", pt(1.0, 1.0)),
            power_label("+3V3", pt(1.0, 1.0)),
        ],
        Vec::new(),
    );
    c.child_sheets.push(child_sheet("child.snxsch"));
    let mut out = Vec::new();
    orphan_label(&c, &mut out);
    assert!(out.is_empty(), "labels sit on a sheet pin: {out:?}");
}

#[test]
fn orphan_label_still_flags_a_label_beside_a_sheet_pin() {
    let mut c = ctx(
        Vec::new(),
        Vec::new(),
        vec![net_label("IN", pt(3.54, 1.0))],
        Vec::new(),
    );
    c.child_sheets.push(child_sheet("child.snxsch"));
    let mut out = Vec::new();
    orphan_label(&c, &mut out);
    assert_eq!(out.len(), 1, "a label off the pin is orphaned: {out:?}");
}
