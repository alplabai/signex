//! #3676: a label whose text is empty or only whitespace, or a power port
//! whose value is, names no net and joins nothing.

use super::*;
use crate::{NetBase, net_signatures};

/// Two separate wires `(0,0)-(10,0)` and `(50,0)-(60,0)`, each with a one-pin
/// resistor on its left end. Every wire has its own id, as the incremental
/// derive needs.
pub(super) fn two_groups() -> SchematicSheet {
    let mut sheet = empty_sheet();
    for (a, b) in [(0.0, 10.0), (50.0, 60.0)] {
        sheet.wires.push(Wire {
            uuid: Uuid::now_v7(),
            ..wire(pt(a, 0.0), pt(b, 0.0))
        });
    }
    add_lib(
        &mut sheet,
        "R",
        vec![lib_pin("1", pt(0.0, 0.0), PinDirection::Passive)],
    );
    add_lib(
        &mut sheet,
        "P",
        vec![lib_pin("1", pt(0.0, 0.0), PinDirection::PowerInput)],
    );
    place(&mut sheet, "R1", "R", pt(0.0, 0.0));
    place(&mut sheet, "R2", "R", pt(50.0, 0.0));
    sheet
}

#[test]
fn blank_local_labels_of_the_same_text_do_not_join() {
    let netlist = two_labelled_groups("  ", LabelType::Net);
    assert_eq!(netlist.nets.len(), 2, "blank Net labels join nothing");
}

#[test]
fn blank_local_labels_of_different_blank_text_do_not_join() {
    let mut sheet = two_groups();
    sheet.labels.push(label(" ", pt(0.0, 0.0), LabelType::Net));
    sheet
        .labels
        .push(label("  ", pt(50.0, 0.0), LabelType::Net));
    let netlist = build_netlist(&sheet);
    assert_eq!(netlist.nets.len(), 2, "blank Net labels join nothing");
    assert!(
        netlist.nets.iter().all(|n| n.name.starts_with("N$")),
        "{:?}",
        netlist.nets.iter().map(|n| &n.name).collect::<Vec<_>>()
    );
}

#[test]
fn blank_global_labels_on_one_sheet_do_not_join() {
    let netlist = two_labelled_groups("\t", LabelType::Global);
    assert_eq!(netlist.nets.len(), 2, "blank Global labels join nothing");
}

#[test]
fn power_ports_of_blank_value_do_not_join() {
    let mut sheet = two_groups();
    place_power(&mut sheet, "#PWR1", "P", "  ", pt(10.0, 0.0));
    place_power(&mut sheet, "#PWR2", "P", "  ", pt(60.0, 0.0));
    let netlist = build_netlist(&sheet);
    assert_eq!(netlist.nets.len(), 2, "blank power ports join nothing");
    assert!(
        netlist.nets.iter().all(|n| n.name.starts_with("N$")),
        "{:?}",
        netlist.nets.iter().map(|n| &n.name).collect::<Vec<_>>()
    );
}

#[test]
fn a_blank_label_never_names_a_net() {
    let mut sheet = two_groups();
    sheet
        .labels
        .push(label(" ", pt(0.0, 0.0), LabelType::Power));
    let netlist = build_netlist(&sheet);
    let net = netlist
        .nets
        .iter()
        .find(|n| n.terminals.iter().any(|t| t.reference == "R1"))
        .expect("R1's net");
    assert_eq!(net.name, format!("N${}", net.id.0), "falls back to N$");
}

#[test]
fn a_blank_label_loses_the_name_to_a_real_one() {
    let mut sheet = two_groups();
    sheet
        .labels
        .push(label(" ", pt(0.0, 0.0), LabelType::Power));
    sheet
        .labels
        .push(label("SDA", pt(10.0, 0.0), LabelType::Net));
    let netlist = build_netlist(&sheet);
    let net = netlist
        .nets
        .iter()
        .find(|n| n.terminals.iter().any(|t| t.reference == "R1"))
        .expect("R1's net");
    assert_eq!(net.name, "SDA");
}

#[test]
fn the_incremental_derive_matches_the_full_derive_on_blank_labels() {
    let before = two_groups();
    let mut cand = before.clone();
    for (text, x, kind) in [
        ("  ", 0.0, LabelType::Net),
        ("  ", 50.0, LabelType::Net),
        (" ", 10.0, LabelType::Global),
        (" ", 60.0, LabelType::Global),
    ] {
        cand.labels.push(Label::new(text, pt(x, 0.0), kind));
    }
    let base = NetBase::new(&before);
    assert!(
        base.derives_incrementally(&cand),
        "fell back to the full derive"
    );
    let full = net_signatures(&cand);
    assert_eq!(base.derive(&cand), full, "incremental vs full");
    assert_eq!(full.len(), 2, "blank labels join nothing");
    assert!(full.iter().all(|n| n.name.is_empty()), "{full:?}");
}

#[test]
fn the_incremental_derive_matches_the_full_derive_on_blank_power_names() {
    // Blank Power labels and a blank port name nothing; beside a real VCC
    // port the net is VCC. Names go through the incremental `signatures()`.
    let mut before = two_groups();
    place_power(&mut before, "#PWR1", "P", "  ", pt(10.0, 0.0));
    place_power(&mut before, "#PWR2", "P", "VCC", pt(60.0, 0.0));
    let mut cand = before.clone();
    for x in [0.0, 50.0] {
        cand.labels
            .push(Label::new(" ", pt(x, 0.0), LabelType::Power));
    }
    let base = NetBase::new(&before);
    assert_eq!(base.derive(&before), net_signatures(&before), "the base");
    assert!(
        base.derives_incrementally(&cand),
        "fell back to the full derive"
    );
    let full = net_signatures(&cand);
    assert_eq!(base.derive(&cand), full, "incremental vs full");
    let mut names: Vec<&str> = full.iter().map(|n| n.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["", "VCC"], "{full:?}");
}

#[test]
fn a_wire_from_a_blank_labelled_net_into_vcc_needs_no_allow_merge() {
    let mut before = two_groups();
    before
        .labels
        .push(label(" ", pt(10.0, 0.0), LabelType::Net));
    before
        .labels
        .push(label("VCC", pt(60.0, 0.0), LabelType::Net));
    let mut after = before.clone();
    after.wires.push(Wire {
        uuid: Uuid::now_v7(),
        ..wire(pt(10.0, 0.0), pt(50.0, 0.0))
    });
    let got = crate::build::wire_intent(
        &before,
        &after,
        crate::build::EndSpec::at(pt(10.0, 0.0)),
        crate::build::EndSpec::at(pt(50.0, 0.0)),
    );
    assert!(!got.short(), "a blank label is no own name: {got:?}");
    assert_eq!(got.merged_names(), ["VCC"], "{got:?}");
}
