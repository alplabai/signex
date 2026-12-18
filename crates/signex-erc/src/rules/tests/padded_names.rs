//! #3682: a name joins by its text without surrounding whitespace, so the
//! rules that compare names read `" VCC "` and `VCC` as one name.

use super::*;

#[test]
fn power_port_short_skips_a_padded_spelling_of_the_same_rail() {
    let c = ctx(
        vec![wire(pt(0.0, 0.0), pt(10.0, 0.0))],
        Vec::new(),
        Vec::new(),
        vec![
            power_port_with_tip("VCC", pt(0.0, 0.0), pt(0.0, 0.0)),
            power_port_with_tip(" VCC ", pt(10.0, 0.0), pt(10.0, 0.0)),
        ],
    );
    let mut out = Vec::new();
    power_port_short(&c, &mut out);
    assert!(out.is_empty(), "one rail, two spellings: {out:?}");
}

#[test]
fn power_port_short_still_reports_names_apart_by_an_inner_space() {
    let c = ctx(
        vec![wire(pt(0.0, 0.0), pt(10.0, 0.0))],
        Vec::new(),
        Vec::new(),
        vec![
            power_port_with_tip("V_CC", pt(0.0, 0.0), pt(0.0, 0.0)),
            power_port_with_tip("V _CC", pt(10.0, 0.0), pt(10.0, 0.0)),
        ],
    );
    let mut out = Vec::new();
    power_port_short(&c, &mut out);
    assert_eq!(out.len(), 1, "{out:?}");
}

#[test]
fn missing_power_flag_reads_a_padded_label_as_the_ports_name() {
    let c = ctx(
        vec![wire(pt(0.0, 0.0), pt(10.0, 0.0))],
        Vec::new(),
        vec![net_label("VCC", pt(0.0, 0.0))],
        vec![power_port_with_tip(" VCC ", pt(10.0, 0.0), pt(10.0, 0.0))],
    );
    let mut out = Vec::new();
    missing_power_flag(&c, &mut out);
    assert!(
        out.is_empty(),
        "the label cross-references the port: {out:?}"
    );
}
