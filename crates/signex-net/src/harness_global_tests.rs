//! Global harness ports join by name (#4374): two flat sheets, entry sets
//! that differ, two types under one name, one child placed twice, a port
//! that joins nothing, and the Hierarchical ports that stay as they were.

use std::collections::HashMap;

use signex_types::net::Netlist;
use signex_types::schematic::{Label, LabelType, Point, SchematicSheet};

use crate::harness_fixture::{
    bridge, connector, connectors, golden_text, harness_wire, id, mcu_through_bridge, place_part,
    sensor, stitch, typed_sheet_symbol, wire_entries,
};
use crate::{
    ProjectGraph, ProjectNetlist, ProjectRoot, SheetKey, build_netlist, build_project_netlist,
};

fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn port_label(name: &str, at: Point, kind: LabelType) -> Label {
    Label {
        uuid: id(),
        ..Label::new(name, at, kind)
    }
}

/// A flat sheet: the part `reference`, its pins wired to the entries of a
/// connector of type `ty`, and a label `kind` named `name` at the far end of
/// the connector's harness wire (a harness port).
fn flat(
    reference: &str,
    ty: &str,
    entries: &[&str],
    name: &str,
    kind: LabelType,
) -> SchematicSheet {
    let mut s = SchematicSheet::default();
    add_bundle(&mut s, (reference, 0.0), ty, entries, name, kind);
    s
}

/// [`flat`]'s part, connector, harness wire and port on `s`, `dy` mm lower:
/// `at` is `(part reference, dy)`.
fn add_bundle(
    s: &mut SchematicSheet,
    at: (&str, f64),
    ty: &str,
    entries: &[&str],
    name: &str,
    kind: LabelType,
) {
    let (reference, dy) = at;
    let pins = place_part(s, reference, entries.len(), pt(10.0, 10.0 + dy));
    let c = connector(ty, pt(30.0, 10.0 + dy), entries);
    wire_entries(s, &c, &pins);
    let end = pt(70.0, 20.0 + dy);
    s.harness.wires.push(harness_wire(c.tip_point(), end));
    s.labels.push(port_label(name, end, kind));
    s.harness.connectors.push(c);
}

/// One sheet holding two bundles, parts `U1` and `U2`, each with a port
/// `UART` of `kind`.
fn one_sheet(kind: LabelType) -> SchematicSheet {
    let mut s = SchematicSheet::default();
    add_bundle(&mut s, ("U1", 0.0), "UART", &["TX", "RX"], "UART", kind);
    add_bundle(&mut s, ("U2", 60.0), "UART", &["TX", "RX"], "UART", kind);
    s
}

/// A sheet whose harness port has no connector and no typed sheet entry.
fn bare_port(reference: &str, name: &str, kind: LabelType) -> SchematicSheet {
    let mut s = SchematicSheet::default();
    place_part(&mut s, reference, 1, pt(10.0, 10.0));
    let at = pt(70.0, 20.0);
    s.harness.wires.push(harness_wire(pt(30.0, 10.0), at));
    s.labels.push(port_label(name, at, kind));
    s
}

/// Stitch `sheets` (keyed by file name) with each of `roots` a root sheet and
/// no sheet symbols: a flat design.
fn project(roots: &[&str], sheets: Vec<(&str, SchematicSheet)>) -> ProjectNetlist {
    let sheets: HashMap<SheetKey, SchematicSheet> = sheets
        .into_iter()
        .map(|(key, sheet)| (SheetKey::new(key), sheet))
        .collect();
    let resolved: HashMap<SheetKey, HashMap<String, SheetKey>> = sheets
        .iter()
        .map(|(key, sheet)| {
            let children = sheet
                .child_sheets
                .iter()
                .map(|cs| (cs.filename.clone(), SheetKey::new(cs.filename.clone())))
                .collect();
            (key.clone(), children)
        })
        .collect();
    let roots: Vec<ProjectRoot> = roots
        .iter()
        .map(|key| ProjectRoot {
            key: SheetKey::new(*key),
        })
        .collect();
    build_project_netlist(&ProjectGraph {
        sheets: &sheets,
        resolved: &resolved,
        roots: &roots,
    })
}

/// One side of [`two_flat`]: a connector of type `ty` with `entries`, and a
/// port `name` of `kind` on its harness.
#[derive(Clone, Copy)]
struct Side<'a> {
    entries: &'a [&'a str],
    ty: &'a str,
    name: &'a str,
    kind: LabelType,
}

/// `UART` with `TX` and `RX`, and a port `name` of `kind`.
fn uart(name: &str, kind: LabelType) -> Side<'_> {
    Side {
        entries: &["TX", "RX"],
        ty: "UART",
        name,
        kind,
    }
}

/// Two flat sheets, `a.snxsch` (part U1) and `b.snxsch` (part U2).
fn two_flat(a: Side<'_>, b: Side<'_>) -> ProjectNetlist {
    project(
        &["a.snxsch", "b.snxsch"],
        vec![
            ("a.snxsch", flat("U1", a.ty, a.entries, a.name, a.kind)),
            ("b.snxsch", flat("U2", b.ty, b.entries, b.name, b.kind)),
        ],
    )
}

/// Whether pin `a` and pin `b` (`(reference, pin)`) are on one net.
fn on_one_net(p: &ProjectNetlist, a: (&str, &str), b: (&str, &str)) -> bool {
    nets_on_one(&p.netlist, a, b)
}

/// [`on_one_net`] over a sheet's own netlist.
fn nets_on_one(netlist: &Netlist, a: (&str, &str), b: (&str, &str)) -> bool {
    netlist.nets.iter().any(|net| {
        let has = |(reference, pin): (&str, &str)| {
            net.terminals
                .iter()
                .any(|t| t.reference == reference && t.pin == pin)
        };
        has(a) && has(b)
    })
}

/// The name of the net holding `reference.pin`.
fn name_of(p: &ProjectNetlist, reference: &str, pin: &str) -> String {
    p.netlist
        .nets
        .iter()
        .find(|net| {
            net.terminals
                .iter()
                .any(|t| t.reference == reference && t.pin == pin)
        })
        .map(|net| net.name.clone())
        .unwrap_or_else(|| panic!("{reference}.{pin} is on a net"))
}

#[test]
fn global_harness_ports_on_two_flat_sheets_join_per_leaf() {
    let p = two_flat(
        uart("UART", LabelType::Global),
        uart("UART", LabelType::Global),
    );
    assert!(on_one_net(&p, ("U1", "1"), ("U2", "1")), "TX joins TX");
    assert!(on_one_net(&p, ("U1", "2"), ("U2", "2")), "RX joins RX");
    assert!(!on_one_net(&p, ("U1", "1"), ("U1", "2")), "TX is not RX");
    assert!(!on_one_net(&p, ("U1", "1"), ("U2", "2")), "TX is not RX");
    assert_eq!(name_of(&p, "U1", "1"), "UART.TX");
    assert_eq!(name_of(&p, "U2", "2"), "UART.RX");
}

#[test]
fn global_harness_ports_of_other_names_do_not_join() {
    let p = two_flat(
        uart("UART", LabelType::Global),
        uart("UART2", LabelType::Global),
    );
    assert!(!on_one_net(&p, ("U1", "1"), ("U2", "1")));
    assert!(!on_one_net(&p, ("U1", "2"), ("U2", "2")));
}

#[test]
fn hierarchical_harness_ports_on_flat_sheets_join_nothing() {
    let p = two_flat(
        uart("UART", LabelType::Hierarchical),
        uart("UART", LabelType::Hierarchical),
    );
    assert!(!on_one_net(&p, ("U1", "1"), ("U2", "1")));
    assert!(!on_one_net(&p, ("U1", "2"), ("U2", "2")));
}

#[test]
fn a_global_and_a_hierarchical_harness_port_do_not_join() {
    let p = two_flat(
        uart("UART", LabelType::Global),
        uart("UART", LabelType::Hierarchical),
    );
    assert!(!on_one_net(&p, ("U1", "1"), ("U2", "1")));
}

#[test]
fn only_the_entries_both_global_ports_have_join() {
    let p = two_flat(
        uart("UART", LabelType::Global),
        Side {
            entries: &["TX", "CTS"],
            ..uart("UART", LabelType::Global)
        },
    );
    assert!(on_one_net(&p, ("U1", "1"), ("U2", "1")), "TX is shared");
    assert!(!on_one_net(&p, ("U1", "2"), ("U2", "2")), "RX is not CTS");
}

#[test]
fn two_types_under_one_name_join_on_the_entries_they_share() {
    let p = two_flat(
        uart("UART", LabelType::Global),
        Side {
            entries: &["TX", "RX", "CTS"],
            ty: "SERIAL",
            ..uart("UART", LabelType::Global)
        },
    );
    assert!(on_one_net(&p, ("U1", "1"), ("U2", "1")));
    assert!(on_one_net(&p, ("U1", "2"), ("U2", "2")));
    assert!(!on_one_net(&p, ("U1", "1"), ("U2", "3")));
}

/// A top sheet placing `child.snxsch` twice, the child a flat sheet with a
/// Global or Hierarchical harness port; how many nets hold its pin 1.
fn nets_of_the_childs_first_pin(kind: LabelType) -> usize {
    let mut top = SchematicSheet::default();
    typed_sheet_symbol(&mut top, "a", "child.snxsch", "X", "T", pt(40.0, 20.0));
    typed_sheet_symbol(&mut top, "b", "child.snxsch", "X", "T", pt(100.0, 20.0));
    let child = flat("U1", "UART", &["TX", "RX"], "UART", kind);
    let p = stitch(top, vec![("child.snxsch", child)]);
    p.netlist
        .nets
        .iter()
        .filter(|net| {
            net.terminals
                .iter()
                .any(|t| t.reference == "U1" && t.pin == "1")
        })
        .count()
}

#[test]
fn two_placements_of_one_child_with_a_global_port_are_joined() {
    assert_eq!(nets_of_the_childs_first_pin(LabelType::Global), 1);
}

#[test]
fn two_placements_of_one_child_with_a_hierarchical_port_stay_apart() {
    assert_eq!(nets_of_the_childs_first_pin(LabelType::Hierarchical), 2);
}

#[test]
fn a_global_port_with_no_connector_and_no_typed_entry_joins_nothing() {
    let p = project(
        &["a.snxsch", "b.snxsch"],
        vec![
            (
                "a.snxsch",
                flat("U1", "UART", &["TX", "RX"], "UART", LabelType::Global),
            ),
            ("b.snxsch", bare_port("U2", "UART", LabelType::Global)),
        ],
    );
    assert!(!on_one_net(&p, ("U1", "1"), ("U2", "1")));
    assert!(!on_one_net(&p, ("U1", "2"), ("U2", "1")));
}

/// `mcu` passing `DEBUG` through `bridge` to `connectors`, beside a flat
/// sheet `other` with a Global `DEBUG` port; the bridge's port of kind
/// `bridge_kind`.
fn debug_through_a_bridge(bridge_kind: LabelType) -> ProjectNetlist {
    let mut through = bridge("connectors", "connectors.snxsch");
    through.labels[0].label_type = bridge_kind;
    let other = flat(
        "U9",
        "DEBUG",
        &["SWDIO", "SWCLK"],
        "DEBUG",
        LabelType::Global,
    );
    project(
        &["mcu.snxsch", "other.snxsch"],
        vec![
            ("mcu.snxsch", mcu_through_bridge()),
            ("sensor.snxsch", sensor()),
            ("bridge.snxsch", through),
            ("connectors.snxsch", connectors()),
            ("other.snxsch", other),
        ],
    )
}

#[test]
fn a_global_port_that_passes_a_harness_on_joins_the_same_named_global_port() {
    let p = debug_through_a_bridge(LabelType::Global);
    // SWDIO: U3.5 (mcu) and J2.1 (connectors) are one net through the bridge.
    assert!(on_one_net(&p, ("U3", "5"), ("J2", "1")));
    assert!(on_one_net(&p, ("U9", "1"), ("U3", "5")));
    assert!(on_one_net(&p, ("U9", "1"), ("J2", "1")));
    // SWCLK: U3.6, J2.2.
    assert!(on_one_net(&p, ("U9", "2"), ("U3", "6")));
    assert!(on_one_net(&p, ("U9", "2"), ("J2", "2")));
    assert!(!on_one_net(&p, ("U9", "1"), ("U3", "6")));
}

#[test]
fn a_hierarchical_port_that_passes_a_harness_on_joins_no_global_port() {
    let p = debug_through_a_bridge(LabelType::Hierarchical);
    assert!(on_one_net(&p, ("U3", "5"), ("J2", "1")));
    assert!(!on_one_net(&p, ("U9", "1"), ("U3", "5")));
    assert!(!on_one_net(&p, ("U9", "1"), ("J2", "1")));
}

#[test]
fn two_global_ports_on_one_sheet_join_per_leaf_in_the_sheets_own_netlist() {
    let netlist = build_netlist(&one_sheet(LabelType::Global));
    assert!(
        nets_on_one(&netlist, ("U1", "1"), ("U2", "1")),
        "TX joins TX"
    );
    assert!(
        nets_on_one(&netlist, ("U1", "2"), ("U2", "2")),
        "RX joins RX"
    );
    assert!(!nets_on_one(&netlist, ("U1", "1"), ("U2", "2")));
    assert!(!nets_on_one(&netlist, ("U1", "1"), ("U1", "2")));
}

#[test]
fn two_hierarchical_ports_on_one_sheet_join_nothing() {
    let netlist = build_netlist(&one_sheet(LabelType::Hierarchical));
    assert!(!nets_on_one(&netlist, ("U1", "1"), ("U2", "1")));
    assert!(!nets_on_one(&netlist, ("U1", "2"), ("U2", "2")));
}

#[test]
fn only_the_entries_both_global_ports_of_one_sheet_have_join() {
    let mut s = SchematicSheet::default();
    let uart = LabelType::Global;
    add_bundle(&mut s, ("U1", 0.0), "UART", &["TX", "RX"], "UART", uart);
    add_bundle(&mut s, ("U2", 60.0), "UART", &["TX", "CTS"], "UART", uart);
    let netlist = build_netlist(&s);
    assert!(nets_on_one(&netlist, ("U1", "1"), ("U2", "1")));
    assert!(!nets_on_one(&netlist, ("U1", "2"), ("U2", "2")));
}

/// Review of #4381: the peers' leaf paths come as entry names, so a plain
/// entry named `A.B` stays one entry, not `A` with `B` nested in it.
#[test]
fn a_global_ports_peer_paths_keep_a_dotted_entry_name_whole() {
    let global = LabelType::Global;
    let a = flat("U1", "UART", &["A.B", "TX"], "UART", global);
    let b = flat("U2", "UART", &["TX"], "UART", global);
    let (a_port, b_port) = (a.labels[0].uuid, b.labels[0].uuid);
    let sheets: HashMap<SheetKey, SchematicSheet> = [("a.snxsch", a), ("b.snxsch", b)]
        .into_iter()
        .map(|(key, sheet)| (SheetKey::new(key), sheet))
        .collect();
    let resolved: HashMap<SheetKey, HashMap<String, SheetKey>> = (sheets.keys())
        .map(|k| (k.clone(), HashMap::new()))
        .collect();
    let roots: Vec<ProjectRoot> = ["a.snxsch", "b.snxsch"]
        .into_iter()
        .map(|key| ProjectRoot {
            key: SheetKey::new(key),
        })
        .collect();
    let reach = crate::global_harness_peer_paths(&ProjectGraph {
        sheets: &sheets,
        resolved: &resolved,
        roots: &roots,
    });
    let of = |key: &str, port| -> Vec<Vec<String>> {
        let paths = reach.get(&(SheetKey::new(key), port)).expect("a port");
        paths.iter().cloned().collect()
    };
    let one = |names: &[&str]| -> Vec<String> { names.iter().map(|n| n.to_string()).collect() };
    assert_eq!(of("b.snxsch", b_port), [one(&["A.B"]), one(&["TX"])]);
    assert_eq!(of("a.snxsch", a_port), [one(&["TX"])]);
}

#[test]
fn a_one_sheet_project_has_the_sheets_own_netlist() {
    for kind in [LabelType::Global, LabelType::Hierarchical] {
        let sheet = one_sheet(kind);
        let p = project(&["a.snxsch"], vec![("a.snxsch", sheet.clone())]);
        assert_eq!(
            golden_text(&p.netlist),
            golden_text(&build_netlist(&sheet)),
            "{kind:?}"
        );
    }
}
