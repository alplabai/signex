//! #3676: a label or power port whose text is empty or only whitespace names
//! no net, so the rules that compare net names leave it out.

use super::*;

#[test]
fn multiple_names_ignores_a_blank_label_beside_a_real_name() {
    let c = ctx(
        vec![wire(Point::new(0.0, 0.0), Point::new(10.0, 0.0))],
        vec![],
        vec![
            net_label("SDA", Point::new(0.0, 0.0)),
            hier_label("  ", Point::new(10.0, 0.0)),
        ],
        vec![],
    );
    let out = run_multiple_names(&c);
    assert!(
        out.is_empty(),
        "a blank label is not a second name: {out:?}"
    );
}

#[test]
fn multiple_names_ignores_a_blank_power_port_beside_a_real_one() {
    let c = ctx(
        vec![wire(Point::new(0.0, 0.0), Point::new(10.0, 0.0))],
        vec![],
        vec![],
        vec![
            power_port_with_tip("VDD", Point::new(0.0, 0.0), Point::new(0.0, 0.0)),
            power_port_with_tip(" ", Point::new(10.0, 0.0), Point::new(10.0, 0.0)),
        ],
    );
    let out = run_multiple_names(&c);
    assert!(out.is_empty(), "a blank port is not a second name: {out:?}");
}

#[test]
fn missing_power_flag_skips_a_blank_power_port() {
    let c = ctx(
        vec![wire(pt(0.0, 0.0), pt(10.0, 0.0))],
        Vec::new(),
        Vec::new(),
        vec![power_port("  ", pt(10.0, 0.0))],
    );
    let mut out = Vec::new();
    missing_power_flag(&c, &mut out);
    assert!(out.is_empty(), "a blank port names no net: {out:?}");
}

#[test]
fn power_port_short_skips_a_blank_port_on_a_vcc_wire() {
    let c = ctx(
        vec![wire(pt(0.0, 0.0), pt(10.0, 0.0))],
        Vec::new(),
        Vec::new(),
        vec![
            power_port_with_tip("VCC", pt(0.0, 0.0), pt(0.0, 0.0)),
            power_port_with_tip(" ", pt(10.0, 0.0), pt(10.0, 0.0)),
        ],
    );
    let mut out = Vec::new();
    power_port_short(&c, &mut out);
    assert!(out.is_empty(), "a blank port is no second rail: {out:?}");
}

#[test]
fn net_label_conflict_skips_a_blank_label_beside_a_real_one() {
    let c = ctx(
        vec![wire(pt(0.0, 0.0), pt(10.0, 0.0))],
        Vec::new(),
        vec![
            net_label("SDA", pt(0.0, 0.0)),
            net_label(" ", pt(10.0, 0.0)),
        ],
        Vec::new(),
    );
    let mut out = Vec::new();
    net_label_conflict(&c, &mut out);
    assert!(out.is_empty(), "a blank label is no second name: {out:?}");
}

#[test]
fn blank_power_ports_touching_pin_to_pin_are_not_connected() {
    // A blank port names no net, so two of them butted together are joined
    // by nothing, like any two pins touching.
    let tip = pt(10.0, 10.0);
    let c = ctx(
        Vec::new(),
        Vec::new(),
        Vec::new(),
        vec![
            power_port_with_tip("  ", tip, tip),
            power_port_with_tip("  ", tip, tip),
        ],
    );
    let mut out = Vec::new();
    pins_touch_not_connected(&c, &mut out);
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!(out[0].rule_kind, RuleKind::PinsTouchNotConnected);
}

// ---- #3692: the net completeness rules read names as the netlist does ------

/// Findings of `kind` from a full engine run over `c`.
fn found(c: &ErcContext, kind: RuleKind) -> Vec<Diagnostic> {
    crate::engine::run_all(c)
        .into_iter()
        .filter(|d| d.rule_kind == kind)
        .collect()
}

/// A one-pin part `reference` with its pin of `dir` on `(0, 0)`, at the left
/// end of a wire `(0,0)-(12.7,0)`, plus `labels` and `symbols`.
fn one_pin_on_a_wire(
    dir: PinDirection,
    labels: Vec<ErcLabel>,
    mut symbols: Vec<ErcSymbol>,
) -> ErcContext {
    let mut part = symbol_with_pin("U1", pt(0.0, 0.0), true);
    part.uuid = Uuid::now_v7();
    part.pins[0].electrical_type = dir;
    symbols.push(part);
    ctx(
        vec![wire(pt(0.0, 0.0), pt(12.7, 0.0))],
        Vec::new(),
        labels,
        symbols,
    )
}

#[test]
fn a_blank_label_does_not_carry_a_net_off_the_sheet() {
    for kind in [LabelType::Global, LabelType::Hierarchical, LabelType::Power] {
        let blank = ErcLabel {
            label_type: kind,
            ..net_label("  ", pt(12.7, 0.0))
        };
        let c = one_pin_on_a_wire(PinDirection::Input, vec![blank], Vec::new());
        let out = found(&c, RuleKind::NetWithNoDriver);
        assert_eq!(out.len(), 1, "{kind:?}: {out:?}");
    }
}

#[test]
fn a_blank_local_label_does_not_name_a_one_pin_net() {
    let c = one_pin_on_a_wire(
        PinDirection::Passive,
        vec![net_label(" ", pt(12.7, 0.0))],
        Vec::new(),
    );
    let out = found(&c, RuleKind::SinglePinNet);
    assert!(out.is_empty(), "a blank label names no net: {out:?}");
}

#[test]
fn a_blank_power_port_does_not_feed_a_power_input() {
    let port = power_port_with_tip("  ", pt(12.7, 5.0), pt(12.7, 0.0));
    let c = one_pin_on_a_wire(PinDirection::PowerInput, Vec::new(), vec![port]);
    let out = found(&c, RuleKind::PowerInputNotDriven);
    assert_eq!(out.len(), 1, "a blank port is no source: {out:?}");
}

// ---- #3692: a blank label still anchors its point to the wire --------------

#[test]
fn a_blank_label_at_a_mid_wire_port_tip_puts_the_port_on_the_wire() {
    // The netlist anchors the blank label to the wire interior, and the port
    // tip on it joins the wire that the VCC label names.
    let c = ctx(
        vec![wire(pt(0.0, 0.0), pt(20.0, 0.0))],
        Vec::new(),
        vec![
            net_label("VCC", pt(0.0, 0.0)),
            net_label(" ", pt(10.0, 0.0)),
        ],
        vec![power_port_with_tip("VCC", pt(10.0, 5.0), pt(10.0, 0.0))],
    );
    let mut out = Vec::new();
    missing_power_flag(&c, &mut out);
    assert!(out.is_empty(), "the port is on the VCC net: {out:?}");
}

#[test]
fn a_blank_label_at_a_mid_wire_port_tip_joins_two_output_sheet_pins() {
    // Wire A holds output pin P1 and, mid-wire, a VCC port tip anchored by a
    // blank label; wire B holds output pin P2 and a VCC port on its end. The
    // two VCC ports make one net, so the outputs conflict.
    let output = |name: &str, at: Point| crate::context::ErcChildSheet {
        uuid: Uuid::now_v7(),
        name: name.into(),
        filename: "child.snxsch".into(),
        position: at,
        pins: vec![crate::context::ErcSheetPin {
            uuid: Uuid::now_v7(),
            name: "OUT".into(),
            position: at,
            direction: "output".into(),
            connected: true,
        }],
    };
    let mut c = ctx(
        vec![
            wire(pt(0.0, 0.0), pt(20.0, 0.0)),
            wire(pt(50.0, 0.0), pt(60.0, 0.0)),
        ],
        Vec::new(),
        vec![net_label(" ", pt(10.0, 0.0))],
        vec![
            power_port_with_tip("VCC", pt(10.0, 5.0), pt(10.0, 0.0)),
            power_port_with_tip("VCC", pt(60.0, 5.0), pt(60.0, 0.0)),
        ],
    );
    c.child_sheets = vec![output("A", pt(0.0, 0.0)), output("B", pt(50.0, 0.0))];
    let mut out = Vec::new();
    sheet_pin_direction_conflict(&c, &mut out);
    assert_eq!(out.len(), 1, "{out:?}");
}
