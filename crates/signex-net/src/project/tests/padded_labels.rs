//! #3682: across a project, Global and Power names and power-port values
//! join by their text without surrounding whitespace; inner spaces count.

use super::*;

/// A root and one child sheet, each a wire `(0,0)-(10,0)` with a one-pin
/// resistor at `(10,0)`; `on_root` and `on_child` put a name on `(0,0)`.
fn root_and_child(
    on_root: impl Fn(&mut SchematicSheet),
    on_child: impl Fn(&mut SchematicSheet),
) -> ProjectNetlist {
    let mut root = empty_sheet();
    root.wires.push(wire(pt(0.0, 0.0), pt(10.0, 0.0)));
    add_lib(&mut root, "R");
    place(&mut root, "R1", "R", pt(10.0, 0.0));
    on_root(&mut root);
    root.child_sheets
        .push(child_sheet("A", "a.sch", Vec::new()));

    let mut child = empty_sheet();
    child.wires.push(wire(pt(0.0, 0.0), pt(10.0, 0.0)));
    add_lib(&mut child, "R");
    place(&mut child, "R2", "R", pt(10.0, 0.0));
    on_child(&mut child);

    let mut map = HashMap::new();
    map.insert("a.sch".to_string(), child);
    stitch(&root, "root", &map)
}

fn named(text: &'static str, kind: LabelType) -> impl Fn(&mut SchematicSheet) {
    move |s: &mut SchematicSheet| s.labels.push(label(text, pt(0.0, 0.0), kind))
}

fn port(value: &'static str) -> impl Fn(&mut SchematicSheet) {
    move |s: &mut SchematicSheet| {
        add_lib(s, "P");
        place_power(s, "#PWR1", "P", value, pt(0.0, 0.0));
    }
}

fn names(p: &ProjectNetlist) -> Vec<&str> {
    p.netlist.nets.iter().map(|n| n.name.as_str()).collect()
}

#[test]
fn padded_and_plain_global_labels_on_two_sheets_join() {
    let p = root_and_child(
        named(" VCC ", LabelType::Global),
        named("VCC", LabelType::Global),
    );
    // One net, shown by its unpadded spelling (Caner 2026-12-17).
    assert_eq!(names(&p), ["VCC"]);
}

#[test]
fn an_all_padded_net_across_sheets_keeps_its_padding() {
    let p = root_and_child(
        named(" VCC ", LabelType::Global),
        named("VCC ", LabelType::Global),
    );
    // No unpadded spelling: byte order, as before.
    assert_eq!(names(&p), [" VCC "]);
}

#[test]
fn padded_and_plain_power_names_on_two_sheets_join() {
    let p = root_and_child(port("VCC"), named("VCC\t", LabelType::Power));
    assert_eq!(p.netlist.nets.len(), 1, "{:?}", names(&p));
    let p = root_and_child(port(" GND"), port("GND"));
    assert_eq!(names(&p), ["GND"]);
}

#[test]
fn a_padded_global_label_joins_a_plain_port_on_another_sheet() {
    let p = root_and_child(named(" 3V3 ", LabelType::Global), port("3V3"));
    // The power port outranks the label and names the net.
    assert_eq!(names(&p), ["3V3"]);
}

#[test]
fn inner_spaces_still_tell_names_apart_across_sheets() {
    let p = root_and_child(
        named("TX _CH1", LabelType::Global),
        named("TX_CH1", LabelType::Global),
    );
    assert_eq!(p.netlist.nets.len(), 2, "{:?}", names(&p));
}

#[test]
fn padded_local_labels_on_two_sheets_stay_apart() {
    // A local name never crosses a sheet, padded or not.
    let p = root_and_child(named(" EN", LabelType::Net), named("EN", LabelType::Net));
    assert_eq!(p.netlist.nets.len(), 2, "{:?}", names(&p));
}
