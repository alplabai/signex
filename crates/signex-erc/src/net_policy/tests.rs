//! The net drawing policies (#3666): a seeded drawing per policy fails
//! naming the rule, the net or pin and the sheet; the same net drawn to its
//! policy passes; a net with no policy is never checked.

use signex_types::net_class::NetClass;
use signex_types::project::{NetPolicies, NetPolicy};
use signex_types::schematic::{LabelType, SelectedKind};

use super::fixtures::{Draw, nets, pt, run};
use crate::{RuleKind, Severity, Violation};

fn only(found: &[(String, Violation)]) -> (&str, &Violation) {
    assert_eq!(found.len(), 1, "{found:#?}");
    (found[0].0.as_str(), &found[0].1)
}

/// `SDA` as two wire trees on `root`, joined only by their local labels.
fn sda_in_two_trees() -> (Draw, uuid::Uuid) {
    let mut d = Draw::new(1);
    d.part("R1", pt(0.0, 0.0));
    d.wire(pt(0.0, 0.0), pt(10.0, 0.0));
    d.label("SDA", pt(10.0, 0.0), LabelType::Net);
    d.part("R2", pt(50.0, 0.0));
    let second = d.wire(pt(50.0, 0.0), pt(60.0, 0.0));
    d.label("SDA", pt(60.0, 0.0), LabelType::Net);
    (d, second)
}

#[test]
fn a_direct_net_in_two_wire_trees_is_one_finding_on_its_sheet() {
    let (d, second) = sda_in_two_trees();
    let found = run(
        vec![("root.snxsch", d.sheet)],
        &nets(&[("SDA", NetPolicy::Direct)]),
        &[],
    );
    let (sheet, v) = only(&found);
    assert_eq!(sheet, "root.snxsch");
    assert_eq!(v.builtin_kind(), Some(RuleKind::NetPolicyDirect));
    assert_eq!(v.severity, Severity::Warning);
    assert_eq!(
        v.message,
        "Net SDA is drawn as 2 separate wire trees on sheet root.snxsch; its policy is Direct"
    );
    let primary = v.primary.expect("the second tree's wire");
    assert_eq!((primary.uuid, primary.kind), (second, SelectedKind::Wire));
    assert_eq!((v.location.x, v.location.y), (55.0, 0.0));
}

#[test]
fn a_direct_net_drawn_as_one_tree_passes() {
    let mut d = Draw::new(2);
    d.part("R1", pt(0.0, 0.0));
    d.part("R2", pt(50.0, 0.0));
    d.part("R3", pt(25.0, 10.0));
    d.wire(pt(0.0, 0.0), pt(50.0, 0.0));
    // A T joined by its junction is one tree.
    d.wire(pt(25.0, 0.0), pt(25.0, 10.0));
    d.sheet.junctions.push(signex_types::schematic::Junction {
        uuid: uuid::Uuid::from_u128(0x2_ffff),
        position: pt(25.0, 0.0),
        ..Default::default()
    });
    d.label("SDA", pt(10.0, 0.0), LabelType::Net);
    let found = run(
        vec![("root.snxsch", d.sheet)],
        &nets(&[("SDA", NetPolicy::Direct)]),
        &[],
    );
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn no_policy_checks_nothing() {
    for policies in [NetPolicies::default(), nets(&[("SDA", NetPolicy::None)])] {
        let (d, _) = sda_in_two_trees();
        let found = run(vec![("root.snxsch", d.sheet)], &policies, &[]);
        assert!(found.is_empty(), "{found:#?}");
    }
}

/// The net's own entry wins over its class's, the class's over the default.
#[test]
fn a_class_policy_applies_unless_the_net_names_its_own() {
    let fast = NetClass {
        name: "Fast".into(),
        nets: vec!["SDA".into()],
        ..Default::default()
    };
    let mut by_class = NetPolicies::default();
    by_class.classes.insert("Fast".into(), NetPolicy::Direct);
    let (d, _) = sda_in_two_trees();
    let found = run(
        vec![("root.snxsch", d.sheet)],
        &by_class,
        std::slice::from_ref(&fast),
    );
    assert_eq!(
        only(&found).1.builtin_kind(),
        Some(RuleKind::NetPolicyDirect)
    );

    let mut own = by_class.clone();
    own.nets.insert("SDA".into(), NetPolicy::None);
    let (d, _) = sda_in_two_trees();
    let found = run(vec![("root.snxsch", d.sheet)], &own, &[fast]);
    assert!(found.is_empty(), "{found:#?}");

    let by_default = NetPolicies {
        default: NetPolicy::Direct,
        ..NetPolicies::default()
    };
    let (d, _) = sda_in_two_trees();
    let found = run(vec![("root.snxsch", d.sheet)], &by_default, &[]);
    assert_eq!(
        only(&found).1.builtin_kind(),
        Some(RuleKind::NetPolicyDirect)
    );
}

#[test]
fn a_pin_wired_to_another_pin_of_a_label_net_has_no_label() {
    let mut d = Draw::new(3);
    d.part("R1", pt(0.0, 0.0));
    let r2 = d.part("R2", pt(20.0, 0.0));
    d.wire(pt(0.0, 0.0), pt(20.0, 0.0));
    d.label("LBL", pt(10.0, 0.0), LabelType::Net);
    let found = run(
        vec![("root.snxsch", d.sheet)],
        &nets(&[("LBL", NetPolicy::Label)]),
        &[],
    );
    let (sheet, v) = only(&found);
    assert_eq!(sheet, "root.snxsch");
    assert_eq!(v.builtin_kind(), Some(RuleKind::NetPolicyLabel));
    assert_eq!(
        v.message,
        "Pin R2.1 on net LBL has no LBL label; its policy is Label"
    );
    let primary = v.primary.expect("the pin's part");
    assert_eq!((primary.uuid, primary.kind), (r2, SelectedKind::Symbol));
    assert_eq!(v.anchor_pin.as_deref(), Some("1"));
    assert_eq!((v.location.x, v.location.y), (20.0, 0.0));
}

/// A label at the pin, on the pin's own stub, a power port of the net and a
/// sheet port in a child all count.
#[test]
fn every_way_of_labelling_a_pin_passes() {
    let mut root = Draw::new(4);
    root.part("R1", pt(0.0, 0.0));
    root.label("LBL", pt(0.0, 0.0), LabelType::Net);
    root.part("R2", pt(0.0, 20.0));
    root.wire(pt(0.0, 20.0), pt(10.0, 20.0));
    root.label("LBL", pt(10.0, 20.0), LabelType::Global);
    root.child("child.snxsch", &[("LBL", pt(0.0, 60.0))]);
    root.label("LBL", pt(0.0, 60.0), LabelType::Net);
    root.part("R5", pt(0.0, 80.0));
    root.wire(pt(0.0, 80.0), pt(10.0, 80.0));
    root.port("VDD", pt(10.0, 80.0));
    root.part("R6", pt(0.0, 100.0));
    root.wire(pt(0.0, 100.0), pt(10.0, 100.0));
    root.port("VDD", pt(10.0, 100.0));
    let mut child = Draw::new(5);
    child.part("R4", pt(0.0, 0.0));
    child.wire(pt(0.0, 0.0), pt(10.0, 0.0));
    child.label("LBL", pt(10.0, 0.0), LabelType::Hierarchical);
    let found = run(
        vec![("root.snxsch", root.sheet), ("child.snxsch", child.sheet)],
        &nets(&[("LBL", NetPolicy::Label), ("VDD", NetPolicy::Label)]),
        &[],
    );
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn a_power_net_pin_reached_by_a_wire_or_a_label_is_a_finding() {
    let mut d = Draw::new(6);
    d.part("R1", pt(0.0, 0.0));
    d.wire(pt(0.0, 0.0), pt(0.0, -5.0));
    d.port("VCC", pt(0.0, -5.0));
    // R2 hangs off R1's wire; R3 joins by a label, not a port.
    d.part("R2", pt(20.0, 0.0));
    d.wire(pt(0.0, 0.0), pt(20.0, 0.0));
    d.part("R3", pt(40.0, 0.0));
    d.wire(pt(40.0, 0.0), pt(40.0, -5.0));
    d.label("VCC", pt(40.0, -5.0), LabelType::Global);
    let found = run(
        vec![("root.snxsch", d.sheet)],
        &nets(&[("VCC", NetPolicy::Power)]),
        &[],
    );
    let messages: Vec<&str> = found.iter().map(|(_, v)| v.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "Net VCC reaches R2.1 by a wire, not a power port; its policy is Power",
            "Net VCC reaches R3.1 by a wire, not a power port; its policy is Power",
        ]
    );
    for (sheet, v) in &found {
        assert_eq!(sheet, "root.snxsch");
        assert_eq!(v.builtin_kind(), Some(RuleKind::NetPolicyPower));
        assert_eq!(v.severity, Severity::Warning);
    }
}

#[test]
fn a_power_net_with_a_port_at_every_pin_passes() {
    let mut d = Draw::new(7);
    for (i, x) in [0.0, 20.0, 40.0].into_iter().enumerate() {
        d.part(&format!("R{}", i + 1), pt(x, 0.0));
        d.wire(pt(x, 0.0), pt(x, -5.0));
        d.port("VCC", pt(x, -5.0));
    }
    let found = run(
        vec![("root.snxsch", d.sheet)],
        &nets(&[("VCC", NetPolicy::Power)]),
        &[],
    );
    assert!(found.is_empty(), "{found:#?}");
}

/// `XS` reaches the child by its global label, not through a sheet pin.
#[test]
fn a_port_net_crossing_by_a_global_label_is_a_finding_on_the_sheet_it_reaches() {
    let mut root = Draw::new(8);
    root.part("R1", pt(0.0, 0.0));
    root.label("XS", pt(0.0, 0.0), LabelType::Global);
    root.child("child.snxsch", &[]);
    let mut child = Draw::new(9);
    child.part("R2", pt(0.0, 0.0));
    let global = child.label("XS", pt(0.0, 0.0), LabelType::Global);
    let found = run(
        vec![("root.snxsch", root.sheet), ("child.snxsch", child.sheet)],
        &nets(&[("XS", NetPolicy::Port)]),
        &[],
    );
    let (sheet, v) = only(&found);
    assert_eq!(sheet, "child.snxsch");
    assert_eq!(v.builtin_kind(), Some(RuleKind::NetPolicyPort));
    assert_eq!(
        v.message,
        "Net XS crosses to sheet child.snxsch without a sheet port; its policy is Port"
    );
    let primary = v.primary.expect("the global label");
    assert_eq!((primary.uuid, primary.kind), (global, SelectedKind::Label));
}

#[test]
fn a_port_net_crossing_through_a_sheet_pin_passes() {
    let mut root = Draw::new(10);
    root.part("R1", pt(180.0, 105.0));
    root.wire(pt(180.0, 105.0), pt(200.0, 105.0));
    root.child("child.snxsch", &[("XS", pt(200.0, 105.0))]);
    let mut child = Draw::new(11);
    child.part("R2", pt(0.0, 0.0));
    child.label("XS", pt(0.0, 0.0), LabelType::Hierarchical);
    // A global label on one sheet only crosses nowhere.
    root.part("R3", pt(0.0, 0.0));
    root.label("G1", pt(0.0, 0.0), LabelType::Global);
    let found = run(
        vec![("root.snxsch", root.sheet), ("child.snxsch", child.sheet)],
        &nets(&[("XS", NetPolicy::Port), ("G1", NetPolicy::Port)]),
        &[],
    );
    assert!(found.is_empty(), "{found:#?}");
}

/// A child net is found by the name its sheet port gives it, and its trees
/// are counted on the child, where they are drawn.
#[test]
fn a_child_net_takes_the_policy_of_its_port_name() {
    let mut root = Draw::new(12);
    root.part("R0", pt(180.0, 105.0));
    root.wire(pt(180.0, 105.0), pt(200.0, 105.0));
    root.child("child.snxsch", &[("SDA", pt(200.0, 105.0))]);
    let mut child = Draw::new(13);
    child.part("R1", pt(0.0, 0.0));
    child.wire(pt(0.0, 0.0), pt(10.0, 0.0));
    child.label("SDA", pt(10.0, 0.0), LabelType::Hierarchical);
    child.part("R2", pt(50.0, 0.0));
    child.wire(pt(50.0, 0.0), pt(60.0, 0.0));
    child.label("SDA", pt(60.0, 0.0), LabelType::Hierarchical);
    let found = run(
        vec![("root.snxsch", root.sheet), ("child.snxsch", child.sheet)],
        &nets(&[("SDA", NetPolicy::Direct)]),
        &[],
    );
    let (sheet, v) = only(&found);
    assert_eq!(sheet, "child.snxsch");
    assert_eq!(v.builtin_kind(), Some(RuleKind::NetPolicyDirect));
    assert!(
        v.message.ends_with(
            "is drawn as 2 separate wire trees on sheet child.snxsch; its policy is Direct"
        ),
        "{}",
        v.message
    );
}
