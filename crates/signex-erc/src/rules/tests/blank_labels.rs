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
    assert!(out.is_empty(), "a blank label is not a second name: {out:?}");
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
