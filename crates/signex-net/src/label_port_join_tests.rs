//! #4046: a local net label joins a same-name power port on its own sheet,
//! and only there. The shared fixture (`join_cases::label_port_join`) is
//! read here by `build_netlist`, the incremental derive, the project stitcher
//! and `flood_net_elements`; `signex-erc` and `signex-engine` read it too.

use signex_types::net::{Net, Netlist};
use uuid::Uuid;

use crate::join_cases::label_port_join::{
    self as fixture, GND, PWR1, R1, R2, R3, R4, WIRE_PIN1_A, WIRE_PIN1_B, WIRE_R1_2, WIRE_R2_2,
    WIRE_R3_2,
};
use crate::{
    NetBase, StitchIssue, build_netlist, build_project_netlist, flood_net_elements, net_signatures,
};

/// The net holding pin `pin` of `symbol`.
fn net_of<'a>(netlist: &'a Netlist, symbol: Uuid, pin: &str) -> &'a Net {
    netlist
        .nets
        .iter()
        .find(|n| holds(n, symbol, pin))
        .unwrap_or_else(|| panic!("{symbol}.{pin} is on no net: {netlist:?}"))
}

fn holds(net: &Net, symbol: Uuid, pin: &str) -> bool {
    net.terminals
        .iter()
        .any(|t| t.symbol == symbol && t.pin == pin)
}

/// The issue's sheet: R1.2 on the port, R2.2 and R3.2 on local labels.
fn assert_one_gnd_net(netlist: &Netlist) {
    let gnd = net_of(netlist, R1, "2");
    assert_eq!(gnd.name, GND, "{netlist:?}");
    for symbol in [R2, R3] {
        assert!(holds(gnd, symbol, "2"), "{symbol}.2 left GND: {netlist:?}");
    }
    assert!(
        !netlist.nets.iter().any(|n| n.name.starts_with("GND_")),
        "no suffixed twin: {netlist:?}"
    );
}

#[test]
fn a_local_label_joins_the_same_name_port_on_its_sheet() {
    let netlist = build_netlist(&fixture::one_sheet());
    assert_one_gnd_net(&netlist);
    assert_eq!(netlist.nets.len(), 2, "GND and the pin-1 net: {netlist:?}");
}

#[test]
fn the_incremental_derive_joins_them_as_the_full_derive_does() {
    let sheet = fixture::one_sheet();
    let full = net_signatures(&sheet);
    let gnd = full
        .iter()
        .find(|n| n.terminals.contains(&(R1, "2".to_string())))
        .expect("R1.2 is on a net");
    assert_eq!(gnd.name, GND);
    for symbol in [R2, R3] {
        assert!(
            gnd.terminals.contains(&(symbol, "2".to_string())),
            "{full:?}"
        );
    }
    assert_eq!(NetBase::new(&sheet).derive(&sheet), full, "the base");

    // The labels added to a sheet that has the port: the clusters they land
    // on are rebuilt and joined by name over the base's port cluster.
    let mut bare = sheet.clone();
    bare.labels.clear();
    let base = NetBase::new(&bare);
    assert!(
        base.derives_incrementally(&sheet),
        "fell back to the full derive"
    );
    assert_eq!(base.derive(&sheet), full, "labels added");

    // The port added to a sheet that has the labels. The base is the sheet
    // without it, so the two share their library symbols as an edit's do.
    let mut portless = sheet.clone();
    portless.symbols.retain(|symbol| symbol.uuid != PWR1);
    let base = NetBase::new(&portless);
    assert!(
        base.derives_incrementally(&sheet),
        "fell back to the full derive"
    );
    assert_eq!(base.derive(&sheet), full, "port added");
}

#[test]
fn the_flood_paints_the_ports_wire_from_a_labelled_wire() {
    let sheet = fixture::one_sheet();
    let flood = flood_net_elements(&sheet, WIRE_R2_2).expect("a wire of the sheet");
    for wire in [WIRE_R1_2, WIRE_R2_2, WIRE_R3_2] {
        assert!(flood.wires.contains(&wire), "{wire} unpainted: {flood:?}");
    }
    for wire in [WIRE_PIN1_A, WIRE_PIN1_B] {
        assert!(!flood.wires.contains(&wire), "{wire} bled in: {flood:?}");
    }
}

#[test]
fn a_one_sheet_project_stitches_the_join_as_build_netlist_does() {
    let project = fixture::one_sheet_project();
    let stitched = build_project_netlist(&project.graph());
    assert!(stitched.issues.is_empty(), "{:?}", stitched.issues);
    assert_one_gnd_net(&stitched.netlist);
    assert_eq!(stitched.netlist, build_netlist(&fixture::one_sheet()));
}

#[test]
fn a_local_label_reaches_another_sheets_port_through_its_own_sheets_port() {
    let project = fixture::joined_project();
    let stitched = build_project_netlist(&project.graph());
    assert!(stitched.issues.is_empty(), "{:?}", stitched.issues);
    let gnd = net_of(&stitched.netlist, R4, "2");
    assert_eq!(gnd.name, GND);
    for symbol in [R1, R2, R3] {
        assert!(
            holds(gnd, symbol, "2"),
            "{symbol}.2: {:?}",
            stitched.netlist
        );
    }
}

#[test]
fn a_local_label_never_reaches_a_port_only_on_another_sheet() {
    let project = fixture::apart_project();
    let stitched = build_project_netlist(&project.graph());
    // Two separate nets both want GND: the stitcher suffixes one and says so.
    assert_eq!(
        stitched.issues,
        [StitchIssue::NameCollision { name: GND.into() }]
    );
    let labelled = net_of(&stitched.netlist, R2, "2");
    assert!(holds(labelled, R3, "2"), "{:?}", stitched.netlist);
    assert!(
        !holds(labelled, R4, "2"),
        "sheet A's local GND joined sheet B's port: {:?}",
        stitched.netlist
    );
}

#[test]
fn touching_ports_of_two_values_still_keep_their_labels_apart() {
    let sheet = fixture::touching_ports();
    let netlist = build_netlist(&sheet);
    let vcc = net_of(&netlist, R1, "1");
    assert!(
        !holds(vcc, R1, "2"),
        "the VCC and GND labels shorted through the touching ports: {netlist:?}"
    );
    assert_eq!(NetBase::new(&sheet).derive(&sheet), net_signatures(&sheet));
    let flood = flood_net_elements(&sheet, WIRE_R1_2).expect("a wire of the sheet");
    assert!(!flood.wires.contains(&WIRE_PIN1_A), "{flood:?}");
}
