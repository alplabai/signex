//! #3682: names join by their text without surrounding whitespace. A net
//! shows the unpadded spelling when it has one, else a name as written.
//! Inner spaces stay significant.

use super::blank_labels::two_groups;
use super::*;
use crate::{NetBase, net_signatures};

/// [`two_groups`] with label `a` on the left group and `b` on the right.
fn labelled(a: &str, b: &str, kind: LabelType) -> SchematicSheet {
    let mut sheet = two_groups();
    sheet.labels.push(label(a, pt(0.0, 0.0), kind));
    sheet.labels.push(label(b, pt(50.0, 0.0), kind));
    sheet
}

fn names(netlist: &Netlist) -> Vec<&str> {
    netlist.nets.iter().map(|n| n.name.as_str()).collect()
}

#[test]
fn padded_and_plain_labels_of_every_joining_kind_are_one_net() {
    for kind in [LabelType::Global, LabelType::Net, LabelType::Power] {
        let netlist = build_netlist(&labelled(" VCC ", "VCC", kind));
        // The unpadded spelling of the one key shows (Caner 2026-12-17).
        assert_eq!(names(&netlist), ["VCC"], "{kind:?}");
    }
}

#[test]
fn padded_and_plain_power_ports_are_one_net() {
    let mut sheet = two_groups();
    place_power(&mut sheet, "#PWR1", "P", " VCC ", pt(10.0, 0.0));
    place_power(&mut sheet, "#PWR2", "P", "VCC", pt(60.0, 0.0));
    assert_eq!(names(&build_netlist(&sheet)), ["VCC"]);
}

#[test]
fn an_all_padded_net_keeps_its_padding() {
    for kind in [LabelType::Global, LabelType::Net] {
        let netlist = build_netlist(&labelled(" VCC ", " VCC ", kind));
        assert_eq!(names(&netlist), [" VCC "], "{kind:?}");
        // Two padded spellings, no unpadded one: byte order, as before.
        let netlist = build_netlist(&labelled("VCC ", " VCC", kind));
        assert_eq!(names(&netlist), [" VCC"], "{kind:?}");
    }
}

#[test]
fn a_padded_global_label_joins_a_plain_power_port() {
    let mut sheet = two_groups();
    sheet
        .labels
        .push(label("\tGND", pt(0.0, 0.0), LabelType::Global));
    place_power(&mut sheet, "#PWR1", "P", "GND", pt(60.0, 0.0));
    // The power port outranks the label, so the net shows the port's GND.
    assert_eq!(names(&build_netlist(&sheet)), ["GND"]);
}

#[test]
fn inner_spaces_still_tell_names_apart() {
    for kind in [LabelType::Global, LabelType::Net, LabelType::Power] {
        let netlist = build_netlist(&labelled("TX _CH1", "TX_CH1", kind));
        assert_eq!(netlist.nets.len(), 2, "{kind:?}: {:?}", names(&netlist));
    }
}

#[test]
fn the_incremental_derive_joins_padded_names_as_the_full_derive_does() {
    let before = two_groups();
    let mut cand = before.clone();
    for (text, x, kind) in [
        (" SDA", 0.0, LabelType::Net),
        ("SDA ", 50.0, LabelType::Net),
        (" VCC ", 10.0, LabelType::Global),
        ("VCC", 60.0, LabelType::Power),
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
    assert_eq!(full.len(), 1, "padded names join: {full:?}");
}

#[test]
fn the_incremental_derive_joins_padded_power_ports_as_the_full_derive_does() {
    let mut before = two_groups();
    place_power(&mut before, "#PWR1", "P", " VCC ", pt(10.0, 0.0));
    let mut cand = before.clone();
    place_power(&mut cand, "#PWR2", "P", "VCC", pt(60.0, 0.0));
    let base = NetBase::new(&before);
    let full = net_signatures(&cand);
    assert_eq!(base.derive(&cand), full, "incremental vs full");
    assert_eq!(full.len(), 1, "padded ports join: {full:?}");
    assert_eq!(full[0].name, "VCC", "the unpadded value shows");
}

#[test]
fn the_incremental_derive_keeps_inner_spaces_apart() {
    let before = two_groups();
    let mut cand = before.clone();
    cand.labels
        .push(Label::new("TX _CH1", pt(0.0, 0.0), LabelType::Global));
    cand.labels
        .push(Label::new("TX_CH1", pt(50.0, 0.0), LabelType::Global));
    let base = NetBase::new(&before);
    let full = net_signatures(&cand);
    assert_eq!(base.derive(&cand), full, "incremental vs full");
    assert_eq!(full.len(), 2, "{full:?}");
}
