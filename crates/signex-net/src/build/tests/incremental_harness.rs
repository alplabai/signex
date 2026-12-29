//! `NetBase` joins the nets of same-path signal harness entries as the full
//! derive does (#2657): a harness edit is derived from the base, not in full,
//! and gives the full derive's nets, queried points and net ids.
use signex_types::schematic::{Label, LabelType, Point, SchematicSheet};
use uuid::Uuid;

use crate::harness_fixture::{connector, harness_wire, id, place_part, wire, wire_entries};
use crate::uf::Key;
use crate::{NetBase, net_signatures, net_signatures_at, pt_key};

fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// Two `T` connectors on one harness wire. `A`: R1.1 and R2.1. `B`: R1.2
/// and a bare stub whose far end, at (-50, 45.08), is the least point of
/// the net. `C`: a net label on the left, nothing on the right. R3 is placed
/// but not wired, for an edit to wire it.
fn flat_sheet() -> SchematicSheet {
    let mut s = SchematicSheet::default();
    let r1 = place_part(&mut s, "R1", 2, pt(0.0, 0.0));
    let r2 = place_part(&mut s, "R2", 2, pt(100.0, 40.0));
    place_part(&mut s, "R3", 2, pt(0.0, 80.0));
    let left = connector("T", pt(20.0, 0.0), &["A", "B", "C"]);
    let right = connector("T", pt(60.0, 40.0), &["A", "B", "C"]);
    wire_entries(&mut s, &left, &r1);
    s.wires.push(wire(left.entry_point(2), pt(15.0, 7.62)));
    s.labels.push(Label {
        uuid: id(),
        ..Label::new("NC_L", pt(15.0, 7.62), LabelType::Net)
    });
    s.wires.push(wire(r2[0], right.entry_point(0)));
    s.wires.push(wire(right.entry_point(1), stub_end()));
    s.harness
        .wires
        .push(harness_wire(left.tip_point(), right.tip_point()));
    s.harness.connectors.extend([left, right]);
    s
}

fn stub_end() -> Point {
    pt(-50.0, 45.08)
}

/// Two `DEBUG` connectors on one harness wire, each nesting a `UART`
/// connector at its `UART` entry: J1's pins on the left `UART`, J2's on the
/// right. `SWDIO` is wired to nothing on either side.
fn nested_sheet() -> SchematicSheet {
    let mut s = SchematicSheet::default();
    let j1 = place_part(&mut s, "J1", 2, pt(0.0, 0.0));
    let j2 = place_part(&mut s, "J2", 2, pt(200.0, 0.0));
    let uart_l = connector("UART", pt(20.0, 0.0), &["TX", "RX"]);
    let uart_r = connector("UART", pt(160.0, 0.0), &["TX", "RX"]);
    let debug_l = connector("DEBUG", pt(50.0, 40.0), &["SWDIO", "UART"]);
    let debug_r = connector("DEBUG", pt(120.0, 40.0), &["SWDIO", "UART"]);
    wire_entries(&mut s, &uart_l, &j1);
    wire_entries(&mut s, &uart_r, &j2);
    s.harness.wires.extend([
        harness_wire(uart_l.tip_point(), debug_l.entry_point(1)),
        harness_wire(uart_r.tip_point(), debug_r.entry_point(1)),
        harness_wire(debug_l.tip_point(), debug_r.tip_point()),
    ]);
    s.harness
        .connectors
        .extend([uart_l, uart_r, debug_l, debug_r]);
    s
}

/// The symbol `reference` of `sheet`.
fn symbol(sheet: &SchematicSheet, reference: &str) -> Uuid {
    sheet
        .symbols
        .iter()
        .find(|s| s.reference == reference)
        .map(|s| s.uuid)
        .expect("placed")
}

/// Whether pin 1 of `a` and of `b` are on one net of the full derive.
fn joined(sheet: &SchematicSheet, a: &str, b: &str) -> bool {
    let (a, b) = (symbol(sheet, a), symbol(sheet, b));
    net_signatures(sheet).iter().any(|net| {
        net.terminals.contains(&(a, "1".to_string()))
            && net.terminals.contains(&(b, "1".to_string()))
    })
}

/// Every entry point of both sheets and the stub's far end, on and off a
/// wire's interior.
fn queries(before: &SchematicSheet, cand: &SchematicSheet) -> Vec<(Key, bool)> {
    let mut points = vec![stub_end()];
    for sheet in [before, cand] {
        for c in &sheet.harness.connectors {
            points.extend((0..c.entries.len()).map(|i| c.entry_point(i)));
        }
    }
    points
        .iter()
        .flat_map(|p| [(pt_key(p), true), (pt_key(p), false)])
        .collect()
}

/// The derive and the delta of `cand` from a base of `before` are the full
/// derive's, and neither falls back to it.
fn assert_same(before: &SchematicSheet, cand: &SchematicSheet, what: &str) {
    let base = NetBase::new(before);
    assert_eq!(base.derive(before), net_signatures(before), "{what}: base");
    assert!(base.derives_incrementally(cand), "{what}: fell back");
    let at = queries(before, cand);
    let (full, full_at) = net_signatures_at(cand, &at);
    assert_eq!(
        base.derive_at(cand, &at),
        (full.clone(), full_at.clone()),
        "{what}"
    );
    let delta = base.derive_delta(cand, &at).expect("a delta");
    assert_eq!(base.nets_with(&delta), full, "{what}: delta");
    for ((net_id, in_added), (full_id, in_full)) in delta.found.iter().zip(&full_at) {
        assert_eq!(net_id, full_id, "{what}: delta id");
        assert_eq!(
            in_added.map(|n| &delta.added[n]),
            in_full.map(|n| &full[n]),
            "{what}: delta net"
        );
    }
}

type Edit = (&'static str, fn(&mut SchematicSheet));

fn flat_edits() -> Vec<Edit> {
    let edits: [Edit; 9] = [
        ("the harness wire is deleted", |s| s.harness.wires.clear()),
        ("an entry is renamed", |s| {
            s.harness.connectors[1].entries[0].name = "X".into();
        }),
        ("a connector is deleted", |s| {
            s.harness.connectors.remove(1);
        }),
        ("a connector moves off its wires", |s| {
            s.harness.connectors[1].position = pt(60.0, 60.0);
            s.harness.wires[0].end = s.harness.connectors[1].tip_point();
        }),
        ("a net wire into an entry is deleted", |s| {
            s.wires.remove(0);
        }),
        ("a part moves with its wire", |s| {
            s.symbols[1].position = pt(100.0, 50.0);
            s.wires[3].start = pt(100.0, 52.54);
        }),
        ("a third connector joins the bundle", |s| {
            let third = connector("T", pt(20.0, 80.0), &["A"]);
            s.wires.push(wire(pt(0.0, 82.54), third.entry_point(0)));
            let left_tip = s.harness.connectors[0].tip_point();
            s.harness
                .wires
                .push(harness_wire(third.tip_point(), left_tip));
            s.harness.connectors.push(third);
        }),
        ("the label on an entry's net is renamed", |s| {
            s.labels[0].text = "OTHER".into();
        }),
        ("the bare stub's far end moves", |s| {
            s.wires[4].end = pt(-60.0, 45.08);
        }),
    ];
    edits.to_vec()
}

fn nested_edits() -> Vec<Edit> {
    let edits: [Edit; 4] = [
        ("a nested connector is unhooked", |s| {
            s.harness.wires.remove(1);
        }),
        ("an outer entry is renamed", |s| {
            s.harness.connectors[2].entries[1].name = "SER".into();
        }),
        ("a nested connector is deleted", |s| {
            s.harness.connectors.remove(0);
        }),
        ("a wire into a nested entry is deleted", |s| {
            s.wires.remove(0);
        }),
    ];
    edits.to_vec()
}

#[test]
fn the_fixtures_join_across_their_harnesses() {
    assert!(joined(&flat_sheet(), "R1", "R2"));
    assert!(joined(&nested_sheet(), "J1", "J2"));
    let mut unhooked = flat_sheet();
    unhooked.harness.wires.clear();
    assert!(!joined(&unhooked, "R1", "R2"));
}

#[test]
fn each_harness_edit_derives_the_same_nets_as_the_full_derive() {
    for (sheet, edits) in [
        (flat_sheet(), flat_edits()),
        (nested_sheet(), nested_edits()),
    ] {
        for (what, edit) in edits {
            let mut cand = sheet.clone();
            edit(&mut cand);
            assert_same(&sheet, &cand, what);
        }
    }
}

/// One base, as a drag keeps it, under edits that pile up.
#[test]
fn one_base_follows_a_chain_of_harness_edits() {
    for (sheet, edits) in [
        (flat_sheet(), flat_edits()),
        (nested_sheet(), nested_edits()),
    ] {
        let mut cand = sheet.clone();
        for (what, edit) in edits.into_iter().rev() {
            edit(&mut cand);
            assert_same(&sheet, &cand, what);
        }
    }
}

#[test]
fn a_harness_drawn_on_a_plain_sheet_and_erased_again_derives_from_the_base() {
    let drawn = flat_sheet();
    let mut plain = drawn.clone();
    plain.harness = Default::default();
    assert_same(&plain, &drawn, "drawn");
    assert_same(&drawn, &plain, "erased");
}

/// The bare stub's net takes its id from the stub's far end, a point no
/// pin, label or child-sheet pin is on, as the full derive gives it.
#[test]
fn a_bare_stub_on_a_harness_entry_gives_its_net_the_full_derives_id() {
    let sheet = flat_sheet();
    let end = pt_key(&stub_end());
    let (_, full_at) = net_signatures_at(&sheet, &[(end, false)]);
    assert_eq!(full_at[0].0, end);
    assert!(full_at[0].1.is_some(), "the stub is on R1.2's net");
    let base = NetBase::new(&sheet);
    assert_eq!(base.derive_at(&sheet, &[(end, false)]).1, full_at);
}

/// `flat_sheet` with a Global label `T` at each end of its harness wire: a
/// Global harness port on each connector (#4374). Both ports sit on one
/// bundle, so they add no join to the sheet's own derive; joining them with
/// ports of other sheets is the project stitch's (`harness_global_tests`).
/// The derive from a base must agree with the full one all the same.
fn global_port_sheet() -> SchematicSheet {
    let mut s = flat_sheet();
    for at in [
        s.harness.connectors[0].tip_point(),
        s.harness.connectors[1].tip_point(),
    ] {
        s.labels.push(Label {
            uuid: id(),
            ..Label::new("T", at, LabelType::Global)
        });
    }
    s
}

fn global_port_edits() -> Vec<Edit> {
    let edits: [Edit; 4] = [
        ("a Global port is renamed", |s| {
            s.labels[1].text = "OTHER".into();
        }),
        ("a Global port becomes Hierarchical", |s| {
            s.labels[1].label_type = LabelType::Hierarchical;
        }),
        ("a Global port is deleted", |s| {
            s.labels.remove(2);
        }),
        ("the harness wire is deleted under the ports", |s| {
            s.harness.wires.clear();
        }),
    ];
    edits.to_vec()
}

#[test]
fn a_global_harness_port_edit_derives_the_same_nets_as_the_full_derive() {
    let sheet = global_port_sheet();
    for (what, edit) in global_port_edits() {
        let mut cand = sheet.clone();
        edit(&mut cand);
        assert_same(&sheet, &cand, what);
    }
    let mut cand = sheet.clone();
    for (what, edit) in global_port_edits().into_iter().rev() {
        edit(&mut cand);
        assert_same(&sheet, &cand, what);
    }
}

#[test]
fn global_harness_ports_placed_and_removed_derive_from_the_base() {
    let with = global_port_sheet();
    let mut without = with.clone();
    without.labels.truncate(1);
    assert_same(&without, &with, "ports placed");
    assert_same(&with, &without, "ports removed");
}

/// Two bundles on one sheet: R1 and R2 each wired to a connector `T`
/// (entries `A`, `B`) whose harness wire ends at a Global port `P` (#4374).
/// The ports join the bundles' leaves, in the sheet's own derive.
fn two_bundle_sheet() -> SchematicSheet {
    let mut s = SchematicSheet::default();
    for (reference, dy) in [("R1", 0.0), ("R2", 60.0)] {
        let pins = place_part(&mut s, reference, 2, pt(0.0, dy));
        let c = connector("T", pt(20.0, dy), &["A", "B"]);
        wire_entries(&mut s, &c, &pins);
        let end = pt(60.0, dy + 10.0);
        s.harness.wires.push(harness_wire(c.tip_point(), end));
        s.labels.push(Label {
            uuid: id(),
            ..Label::new("P", end, LabelType::Global)
        });
        s.harness.connectors.push(c);
    }
    s
}

fn two_bundle_edits() -> Vec<Edit> {
    let edits: [Edit; 6] = [
        ("a port is renamed", |s| {
            s.labels[1].text = "Q".into();
        }),
        ("a port becomes Hierarchical", |s| {
            s.labels[1].label_type = LabelType::Hierarchical;
        }),
        ("a port is deleted", |s| {
            s.labels.remove(1);
        }),
        ("a harness wire is deleted", |s| {
            s.harness.wires.remove(1);
        }),
        ("an entry is renamed", |s| {
            s.harness.connectors[1].entries[0].name = "X".into();
        }),
        ("a second port of the name is added", |s| {
            let at = s.harness.connectors[0].tip_point();
            s.labels.push(Label {
                uuid: id(),
                ..Label::new("P", at, LabelType::Global)
            });
        }),
    ];
    edits.to_vec()
}

#[test]
fn global_ports_on_one_sheet_join_their_bundles_in_the_full_derive() {
    let sheet = two_bundle_sheet();
    assert!(joined(&sheet, "R1", "R2"));
    let mut local = sheet.clone();
    for label in &mut local.labels {
        label.label_type = LabelType::Hierarchical;
    }
    assert!(!joined(&local, "R1", "R2"));
}

#[test]
fn an_edit_of_global_ports_on_one_sheet_derives_the_same_nets_as_the_full_derive() {
    let sheet = two_bundle_sheet();
    for (what, edit) in two_bundle_edits() {
        let mut cand = sheet.clone();
        edit(&mut cand);
        assert_same(&sheet, &cand, what);
    }
    let mut cand = sheet.clone();
    for (what, edit) in two_bundle_edits().into_iter().rev() {
        edit(&mut cand);
        assert_same(&sheet, &cand, what);
    }
}

#[test]
fn global_ports_on_one_sheet_placed_and_removed_derive_from_the_base() {
    let with = two_bundle_sheet();
    let mut without = with.clone();
    without.labels.clear();
    assert_same(&without, &with, "ports placed");
    assert_same(&with, &without, "ports removed");
}
