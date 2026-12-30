//! The Global harness port pass (#4374): the one-release list of joined
//! ports, the type conflict across sheets and the entry mismatch against the
//! peers of one name.

use signex_types::schematic::{LabelType, SchematicSheet};

use crate::project_harness_fixtures::{
    OwnedProject, child_placed_twice, flat_project, port_sheet, two_flat_sheets,
};
use crate::{RuleKind, Severity, project_global_harness_ports};

/// Every finding of `kind`, as `(sheet key, message)`, in order.
fn hits(project: &OwnedProject, kind: RuleKind) -> Vec<(String, String)> {
    project_global_harness_ports(&project.graph())
        .into_iter()
        .filter(|(_, v)| v.rule == kind)
        .map(|(key, v)| (key.to_string(), v.message))
        .collect()
}

fn uart(name: &str, kind: LabelType) -> SchematicSheet {
    port_sheet("UART", &["TX", "RX"], name, kind)
}

/// `sheet` with a part of each of `references` wired to the entries of its
/// one connector, in order.
fn rev4381_wired(mut sheet: SchematicSheet, references: &[&str]) -> SchematicSheet {
    use signex_types::schematic::{Point, Wire};

    for (index, reference) in references.iter().enumerate() {
        let entry = sheet.harness.connectors[0].entry_point(index);
        let pin = Point::new(entry.x - 10.0, entry.y);
        crate::fixtures::class_conflict_pin(&mut sheet, reference, pin);
        sheet.wires.push(Wire {
            uuid: uuid::Uuid::now_v7(),
            start: pin,
            end: entry,
            ..Default::default()
        });
    }
    sheet
}

#[test]
fn rev4381_an_entry_that_stops_at_a_carrying_peer_is_named() {
    let main = || {
        let sheet = port_sheet("UART", &["TX", "RX", "CTS"], "UART", LabelType::Global);
        rev4381_wired(sheet, &["U1", "U2", "U3"])
    };
    let far = |kind| {
        rev4381_wired(
            port_sheet("UART", &["TX", "RX"], "UART", kind),
            &["J1", "J2"],
        )
    };
    let names_cts = |project: &OwnedProject| {
        let found = hits(project, RuleKind::HarnessEntryMismatch);
        let named = (found.iter()).any(|(key, m)| key == "main.snxsch" && m.contains("CTS"));
        (named, found)
    };

    // Control: with the far connector on the peer itself, CTS is named.
    let direct = flat_project(vec![
        ("main.snxsch", main()),
        ("conn.snxsch", far(LabelType::Global)),
    ]);
    let (named, found) = names_cts(&direct);
    assert!(named, "control: a direct peer: {found:?}");

    let carried = crate::project_harness_fixtures::rev4381_global_port_through_a_carry(
        main(),
        far(LabelType::Hierarchical),
    );
    // Control: the netlist joins TX and RX through the carry and leaves CTS alone.
    let nets = signex_net::build_project_netlist(&carried.graph())
        .netlist
        .nets;
    let with = |reference: &str| -> Vec<&str> {
        let net = (nets.iter())
            .find(|n| n.terminals.iter().any(|t| t.reference == reference))
            .expect("a net");
        let mut on: Vec<&str> = (net.terminals.iter())
            .map(|t| t.reference.as_str())
            .collect();
        on.sort_unstable();
        on
    };
    assert_eq!(with("U1"), ["J1", "U1"], "control: TX");
    assert_eq!(with("U2"), ["J2", "U2"], "control: RX");
    assert_eq!(with("U3"), ["U3"], "control: CTS");
    // Control: the carry is counted as a joined peer.
    assert_eq!(hits(&carried, RuleKind::HarnessPortJoined).len(), 2);

    let (named, found) = names_cts(&carried);
    assert!(named, "CTS stops at the carry: {found:?}");
}

/// The rule fixtures `every_rule_emits_its_default_severity` and the waiver
/// identity tests iterate over cover both new rules.
#[test]
fn the_rule_fixtures_cover_the_two_harness_port_rules() {
    for kind in [RuleKind::HarnessPortUnjoined, RuleKind::HarnessPortJoined] {
        let found = crate::fixtures::violations_for(kind);
        assert!(!found.is_empty(), "no fixture finding for {kind:?}");
        for v in &found {
            assert_eq!(v.builtin_kind(), Some(kind));
            assert_eq!(v.severity, kind.default_severity(), "{kind:?}");
            assert!(v.primary.is_some(), "{kind:?} names its port");
        }
        // The waiver identity test builds this context for every rule.
        let _ = crate::fixtures::context_for(kind);
    }
}

#[test]
fn two_joined_global_ports_are_listed_as_info_one_per_sheet() {
    let project = two_flat_sheets();
    let listed = hits(&project, RuleKind::HarnessPortJoined);
    let keys: Vec<&str> = listed.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(listed.len(), 2, "{listed:?}");
    assert!(keys.contains(&"a.snxsch") && keys.contains(&"b.snxsch"));
    assert_eq!(
        listed[0].1,
        "Global harness port UART is joined by name with 1 other Global harness port, on 'a.snxsch', 'b.snxsch'"
    );
    let severities: Vec<Severity> = project_global_harness_ports(&project.graph())
        .into_iter()
        .filter(|(_, v)| v.rule == RuleKind::HarnessPortJoined)
        .map(|(_, v)| v.severity)
        .collect();
    assert_eq!(severities, [Severity::Info, Severity::Info]);
}

#[test]
fn the_two_placements_of_one_child_are_listed_once_on_the_child() {
    let project = child_placed_twice(uart("UART", LabelType::Global));
    let listed = hits(&project, RuleKind::HarnessPortJoined);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0].0, "child.snxsch");
    assert!(listed[0].1.contains("joined by name with 1 other"));
}

#[test]
fn one_global_port_placed_once_has_nothing_to_join() {
    let project = flat_project(vec![("a.snxsch", uart("UART", LabelType::Global))]);
    assert!(project_global_harness_ports(&project.graph()).is_empty());
}

#[test]
fn ports_of_other_names_and_hierarchical_ports_are_not_listed() {
    let apart = flat_project(vec![
        ("a.snxsch", uart("UART", LabelType::Global)),
        ("b.snxsch", uart("UART2", LabelType::Global)),
    ]);
    assert!(project_global_harness_ports(&apart.graph()).is_empty());
    let local = flat_project(vec![
        ("a.snxsch", uart("UART", LabelType::Hierarchical)),
        ("b.snxsch", uart("UART", LabelType::Hierarchical)),
    ]);
    assert!(project_global_harness_ports(&local.graph()).is_empty());
    let mixed = flat_project(vec![
        ("a.snxsch", uart("UART", LabelType::Global)),
        ("b.snxsch", uart("UART", LabelType::Hierarchical)),
    ]);
    assert!(project_global_harness_ports(&mixed.graph()).is_empty());
}

#[test]
fn an_entry_only_one_side_has_is_named_on_each_side_against_its_peers() {
    let project = flat_project(vec![
        ("a.snxsch", uart("UART", LabelType::Global)),
        (
            "b.snxsch",
            port_sheet("UART", &["TX", "CTS"], "UART", LabelType::Global),
        ),
    ]);
    let mut mismatches = hits(&project, RuleKind::HarnessEntryMismatch);
    mismatches.sort();
    assert_eq!(
        mismatches,
        [
            (
                "a.snxsch".to_string(),
                "Global port UART expects entry CTS; this harness has RX".to_string()
            ),
            (
                "b.snxsch".to_string(),
                "Global port UART expects entry RX; this harness has CTS".to_string()
            ),
        ]
    );
}

#[test]
fn equal_entry_sets_have_no_mismatch() {
    assert!(hits(&two_flat_sheets(), RuleKind::HarnessEntryMismatch).is_empty());
}

#[test]
fn an_entry_a_third_port_has_is_expected_by_the_other_two() {
    let project = flat_project(vec![
        ("a.snxsch", uart("UART", LabelType::Global)),
        ("b.snxsch", uart("UART", LabelType::Global)),
        (
            "c.snxsch",
            port_sheet("UART", &["TX", "RX", "CTS"], "UART", LabelType::Global),
        ),
    ]);
    let mismatches = hits(&project, RuleKind::HarnessEntryMismatch);
    let mut keys: Vec<&str> = mismatches.iter().map(|(key, _)| key.as_str()).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["a.snxsch", "b.snxsch", "c.snxsch"]);
    // `c` has an entry the others lack; `a` and `b` lack one of `c`'s.
    let lacks = "Global port UART expects entry CTS; this harness lacks it";
    for (key, message) in &mismatches {
        let expected = if key == "c.snxsch" {
            "Global port UART has no entry CTS"
        } else {
            lacks
        };
        assert_eq!(message, expected, "{key}");
    }
}

#[test]
fn two_types_under_one_name_conflict_on_each_side() {
    let project = flat_project(vec![
        ("a.snxsch", uart("UART", LabelType::Global)),
        (
            "b.snxsch",
            port_sheet("SERIAL", &["TX", "RX"], "UART", LabelType::Global),
        ),
    ]);
    let conflicts = hits(&project, RuleKind::HarnessTypeConflict);
    assert_eq!(conflicts.len(), 2, "{conflicts:?}");
    for (_, message) in &conflicts {
        assert_eq!(
            message,
            "Global harness port UART joins harnesses of types SERIAL and UART"
        );
    }
    assert!(hits(&two_flat_sheets(), RuleKind::HarnessTypeConflict).is_empty());
}
