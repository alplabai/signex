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
