//! `build_netlist_at`: the net a point sits on, by the netlist's own roots.

use super::*;

#[test]
fn a_label_and_a_port_tip_find_the_net_the_netlist_reports() {
    let mut sheet = empty_sheet();
    sheet.wires.push(wire(pt(0.0, 0.0), pt(10.0, 0.0)));
    sheet
        .labels
        .push(label("SIG", pt(10.0, 0.0), LabelType::Net));
    add_lib(
        &mut sheet,
        "R",
        vec![lib_pin("1", pt(0.0, 0.0), PinDirection::Passive)],
    );
    place(&mut sheet, "R1", "R", pt(0.0, 0.0));
    // A dangling label far away is on no net: no pin lands on it.
    sheet
        .labels
        .push(label("LOOSE", pt(50.0, 50.0), LabelType::Net));

    let at = [pt(10.0, 0.0), pt(0.0, 0.0), pt(50.0, 50.0), pt(90.0, 90.0)];
    let (netlist, found) = build_netlist_at(&sheet, &at);
    assert_eq!(netlist, build_netlist(&sheet), "the same netlist");
    let index = found[0].expect("the label is on the net");
    assert_eq!(netlist.nets[index].name, "SIG");
    assert_eq!(found[1], Some(index), "the pin's tip is on it too");
    assert_eq!(found[2], None, "a dangling label forms no net");
    assert_eq!(found[3], None, "nothing is there");
}
