//! #3676: across a project, a label whose text is empty or only whitespace,
//! or a power port whose value is, names no net and joins nothing.

use super::*;

/// A root and one child sheet, each a wire `(0,0)-(10,0)` with a one-pin
/// resistor at `(10,0)`; `mark` puts what should (not) join on `(0,0)`.
fn root_and_child(mark: impl Fn(&mut SchematicSheet)) -> ProjectNetlist {
    let mut root = empty_sheet();
    root.wires.push(wire(pt(0.0, 0.0), pt(10.0, 0.0)));
    add_lib(&mut root, "R");
    place(&mut root, "R1", "R", pt(10.0, 0.0));
    mark(&mut root);
    root.child_sheets
        .push(child_sheet("A", "a.sch", Vec::new()));

    let mut child = empty_sheet();
    child.wires.push(wire(pt(0.0, 0.0), pt(10.0, 0.0)));
    add_lib(&mut child, "R");
    place(&mut child, "R2", "R", pt(10.0, 0.0));
    mark(&mut child);

    let mut map = HashMap::new();
    map.insert("a.sch".to_string(), child);
    stitch(&root, "root", &map)
}

fn names(p: &ProjectNetlist) -> Vec<&str> {
    p.netlist.nets.iter().map(|n| n.name.as_str()).collect()
}

#[test]
fn blank_global_labels_on_two_sheets_do_not_join() {
    let p = root_and_child(|s| s.labels.push(label(" ", pt(0.0, 0.0), LabelType::Global)));
    assert_eq!(p.netlist.nets.len(), 2, "{:?}", names(&p));
}

#[test]
fn blank_power_labels_on_two_sheets_do_not_join() {
    let p = root_and_child(|s| s.labels.push(label("  ", pt(0.0, 0.0), LabelType::Power)));
    assert_eq!(p.netlist.nets.len(), 2, "{:?}", names(&p));
}

#[test]
fn blank_power_ports_on_two_sheets_do_not_join() {
    let p = root_and_child(|s| {
        add_lib(s, "P");
        place_power(s, "#PWR1", "P", "  ", pt(0.0, 0.0));
    });
    assert_eq!(p.netlist.nets.len(), 2, "{:?}", names(&p));
}

#[test]
fn a_blank_global_label_never_names_a_project_net() {
    let p = root_and_child(|s| s.labels.push(label(" ", pt(0.0, 0.0), LabelType::Global)));
    for net in &p.netlist.nets {
        assert_eq!(net.name, format!("N${}", net.id.0), "{:?}", names(&p));
    }
}

#[test]
fn a_blank_power_port_never_names_a_project_net() {
    let p = root_and_child(|s| {
        add_lib(s, "P");
        place_power(s, "#PWR1", "P", "\t", pt(0.0, 0.0));
    });
    for net in &p.netlist.nets {
        assert_eq!(net.name, format!("N${}", net.id.0), "{:?}", names(&p));
    }
}
