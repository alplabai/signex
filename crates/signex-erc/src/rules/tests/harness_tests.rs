//! #1280: the harness rules, and the rules that must read a harness as a
//! connection (ports, typed sheet entries and wires into entries).

use std::sync::Arc;

use signex_types::schematic::{
    ChildSheet, FillType, HarnessWire, Label, LabelType, Point, SchematicSheet, SelectedKind,
    SheetPin, Wire,
};
use uuid::Uuid;

use crate::context::ErcContext;
use crate::fixtures::{harness_connector, harness_definition};
use crate::pin_matrix::ErcConfig;
use crate::{RuleKind, engine};

fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn found(ctx: &ErcContext, kind: RuleKind) -> Vec<crate::Diagnostic> {
    engine::run_all(ctx)
        .into_iter()
        .filter(|d| d.rule_kind == kind)
        .collect()
}

/// The messages of `kind` with the project's harness `definitions`.
fn found_with_definitions(
    ctx: &ErcContext,
    definitions: &[signex_types::schematic::HarnessDefinition],
    kind: RuleKind,
) -> Vec<String> {
    let config = ErcConfig::default().with_harness_definitions(definitions);
    engine::run_all_with_config(ctx, &config)
        .into_iter()
        .filter(|d| d.rule_kind == kind)
        .map(|d| d.message)
        .collect()
}

fn harness_wire(a: Point, b: Point) -> HarnessWire {
    HarnessWire {
        uuid: Uuid::now_v7(),
        start: a,
        end: b,
        locked: false,
    }
}

/// `mcu` with a connector of `names` whose harness runs to the typed entry
/// `SPI_BUS` of the sheet symbol `sensor`.
fn parent(names: &[&str]) -> SchematicSheet {
    let mut s = SchematicSheet::default();
    let c = harness_connector("SPI_BUS", pt(10.0, 10.0), names);
    let to = pt(60.0, 20.0);
    s.harness.wires.push(harness_wire(c.tip_point(), to));
    let pin = SheetPin {
        uuid: Uuid::now_v7(),
        name: "SPI_BUS".into(),
        direction: String::new(),
        position: to,
        rotation: 0.0,
        auto_generated: false,
        user_moved: false,
        font: Default::default(),
    };
    s.harness.entry_types.insert(pin.uuid, "SPI_BUS".into());
    s.child_sheets.push(ChildSheet {
        uuid: Uuid::now_v7(),
        name: "sensor".into(),
        filename: "sensor.snxsch".into(),
        position: pt(60.0, 10.0),
        size: (20.0, 20.0),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: vec![pin],
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    });
    s.harness.connectors.push(c);
    s
}

/// `sensor` with a port `SPI_BUS` on a harness to a connector of `names`.
fn child(names: &[&str]) -> SchematicSheet {
    let mut s = SchematicSheet::default();
    let c = harness_connector("SPI_BUS", pt(30.0, 10.0), names);
    let port = pt(5.0, 5.0);
    s.harness.wires.push(harness_wire(port, c.tip_point()));
    s.labels
        .push(Label::new("SPI_BUS", port, LabelType::Hierarchical));
    s.harness.connectors.push(c);
    s
}

fn with_child(parent: &SchematicSheet, child: &SchematicSheet) -> ErcContext {
    let mut ctx = ErcContext::from_snapshot(parent);
    ctx.children.insert(
        "sensor.snxsch".into(),
        Arc::new(ErcContext::from_snapshot(child)),
    );
    ctx
}

/// U1 and U2, one Output pin each, both wired to an entry `TX`: joined by two
/// Global harness ports `UART` when `harness`, else by two Global labels `TX`
/// at the same points.
fn rev4381_two_outputs(harness: bool) -> SchematicSheet {
    let mut s = SchematicSheet::default();
    for (reference, dy) in [("U1", 0.0), ("U2", 60.0)] {
        let c = harness_connector("UART", pt(30.0, 10.0 + dy), &["TX"]);
        let entry = c.entry_point(0);
        let pin = pt(10.0, entry.y);
        crate::fixtures::class_conflict_pin(&mut s, reference, pin);
        s.wires.push(Wire {
            uuid: Uuid::now_v7(),
            start: pin,
            end: entry,
            ..Default::default()
        });
        if harness {
            let port = pt(70.0, 20.0 + dy);
            s.harness.wires.push(harness_wire(c.tip_point(), port));
            s.labels.push(Label::new("UART", port, LabelType::Global));
            s.harness.connectors.push(c);
        } else {
            s.labels.push(Label::new("TX", entry, LabelType::Global));
        }
    }
    let body = s.lib_symbols.get_mut("R").expect("the body");
    body.pins[0].pin.direction = signex_types::schematic::PinDirection::Output;
    s
}

#[test]
fn rev4381_two_outputs_joined_by_global_harness_ports_conflict() {
    let conflicts = |sheet: &SchematicSheet| {
        let nets = signex_net::build_netlist(sheet).nets;
        let joined: Vec<_> = nets.iter().filter(|n| n.terminals.len() == 2).collect();
        assert_eq!(joined.len(), 1, "control: one net holds both: {nets:?}");
        let ctx = ErcContext::from_snapshot(sheet);
        found(&ctx, RuleKind::PinTypeConflict).len()
    };
    assert_eq!(
        conflicts(&rev4381_two_outputs(false)),
        1,
        "control: joined by Global labels"
    );
    assert_eq!(
        conflicts(&rev4381_two_outputs(true)),
        1,
        "joined by Global harness ports"
    );
}

/// Review of #4381 (#1280): two connectors on one bundle join their `TX`
/// entries with no Global port, and the sheet's ERC sees that net too.
#[test]
fn two_outputs_joined_by_one_bundle_conflict() {
    let mut s = SchematicSheet::default();
    let mut tips = Vec::new();
    for (reference, dy) in [("U1", 0.0), ("U2", 60.0)] {
        let c = harness_connector("UART", pt(30.0, 10.0 + dy), &["TX"]);
        let entry = c.entry_point(0);
        let pin = pt(10.0, entry.y);
        crate::fixtures::class_conflict_pin(&mut s, reference, pin);
        s.wires.push(Wire {
            uuid: Uuid::now_v7(),
            start: pin,
            end: entry,
            ..Default::default()
        });
        tips.push(c.tip_point());
        s.harness.connectors.push(c);
    }
    s.harness.wires.push(harness_wire(tips[0], tips[1]));
    let body = s.lib_symbols.get_mut("R").expect("the body");
    body.pins[0].pin.direction = signex_types::schematic::PinDirection::Output;

    let nets = signex_net::build_netlist(&s).nets;
    let joined = nets.iter().filter(|n| n.terminals.len() == 2).count();
    assert_eq!(joined, 1, "control: the netlist joins both: {nets:?}");
    let ctx = ErcContext::from_snapshot(&s);
    assert_eq!(found(&ctx, RuleKind::PinTypeConflict).len(), 1);
}

#[test]
fn an_entry_the_far_side_lacks_is_named_with_the_one_expected() {
    let ctx = with_child(&parent(&["SCK", "CS"]), &child(&["SCK", "CS_ADC"]));
    let hits = found(&ctx, RuleKind::HarnessEntryMismatch);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(
        hits[0].message,
        "sensor expects entry CS_ADC; this harness has CS"
    );
    let cs = &ctx.harness.connectors[0].entries[1];
    let primary = hits[0].primary.expect("on the entry");
    assert_eq!(primary.uuid, cs.uuid);
    assert_eq!(primary.kind, SelectedKind::HarnessEntry);
}

#[test]
fn matching_sides_report_nothing() {
    let ctx = with_child(&parent(&["SCK", "CS"]), &child(&["CS", "SCK"]));
    assert!(found(&ctx, RuleKind::HarnessEntryMismatch).is_empty());
}

/// #2743: an extra entry here, with nothing missing to pair it with.
#[test]
fn an_entry_only_the_parent_has_is_named() {
    let ctx = with_child(&parent(&["SCK", "CS", "CS2"]), &child(&["SCK", "CS"]));
    let hits = found(&ctx, RuleKind::HarnessEntryMismatch);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].message, "sensor has no entry CS2");
    let cs2 = &ctx.harness.connectors[0].entries[2];
    let primary = hits[0].primary.expect("on the entry");
    assert_eq!(primary.uuid, cs2.uuid);
    assert_eq!(primary.kind, SelectedKind::HarnessEntry);
    assert_eq!(hits[0].tag.as_deref(), Some("extra:sensor:CS2"));
}

#[test]
fn an_entry_only_the_child_has_is_named() {
    let ctx = with_child(&parent(&["SCK", "CS"]), &child(&["SCK", "CS", "CS2"]));
    let hits = found(&ctx, RuleKind::HarnessEntryMismatch);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(
        hits[0].message,
        "sensor expects entry CS2; this harness lacks it"
    );
}

/// Every far-side finding names the sheet entry the harness leaves through as
/// its peer, so the canvas can badge that entry (Caner, 2026-11-25); a
/// definition finding has no sheet entry and no peer.
#[test]
fn a_far_side_finding_names_the_sheet_entry_as_its_peer() {
    // A paired rename (CS for CS_ADC) and an unpaired extra (CS2).
    let ctx = with_child(&parent(&["SCK", "CS", "CS2"]), &child(&["SCK", "CS_ADC"]));
    let entry = ctx.child_sheets[0].pins[0].uuid;
    let hits = found(&ctx, RuleKind::HarnessEntryMismatch);
    let tags: Vec<_> = hits.iter().filter_map(|h| h.tag.as_deref()).collect();
    assert!(tags.iter().any(|t| t.starts_with("far:")), "{tags:?}");
    assert!(tags.iter().any(|t| t.starts_with("extra:")), "{tags:?}");
    for hit in &hits {
        let peer = hit.peer.expect("the sheet entry");
        assert_eq!(peer.uuid, entry, "{}", hit.message);
        assert_eq!(peer.kind, SelectedKind::SheetPin);
    }

    let definitions = [harness_definition("SPI_BUS", &["SCK", "CS_ADC"])];
    let config = ErcConfig::default().with_harness_definitions(&definitions);
    let alone = ErcContext::from_snapshot(&child(&["SCK", "CS"]));
    let definition_hits: Vec<_> = engine::run_all_with_config(&alone, &config)
        .into_iter()
        .filter(|d| d.rule_kind == RuleKind::HarnessEntryMismatch)
        .collect();
    assert!(!definition_hits.is_empty());
    assert!(definition_hits.iter().all(|d| d.peer.is_none()));
}

/// `sensor` passing the harness on (#2657): a port `SPI_BUS` on a harness
/// wire to the typed entry `SPI_BUS` of the sheet symbol `inner`, no
/// connector.
fn pass_through() -> SchematicSheet {
    let mut s = parent(&[]);
    s.harness.connectors.clear();
    let port = s.harness.wires[0].start;
    s.labels
        .push(Label::new("SPI_BUS", port, LabelType::Hierarchical));
    s.child_sheets[0].name = "inner".into();
    s.child_sheets[0].filename = "inner.snxsch".into();
    s
}

/// `parent` -> `sensor` (passing the harness on) -> `inner`, when given.
fn through_sensor(parent: &SchematicSheet, inner: Option<&SchematicSheet>) -> ErcContext {
    let mut sensor = ErcContext::from_snapshot(&pass_through());
    if let Some(inner) = inner {
        sensor.children.insert(
            "inner.snxsch".into(),
            Arc::new(ErcContext::from_snapshot(inner)),
        );
    }
    let mut ctx = ErcContext::from_snapshot(parent);
    ctx.children
        .insert("sensor.snxsch".into(), Arc::new(sensor));
    ctx
}

#[test]
fn a_harness_carried_through_a_child_is_matched_against_the_grandchild() {
    let ctx = through_sensor(&parent(&["SCK", "CS"]), Some(&child(&["CS", "SCK"])));
    assert!(found(&ctx, RuleKind::HarnessEntryMismatch).is_empty());
}

#[test]
fn a_carried_harness_names_the_entry_the_grandchild_expects() {
    let ctx = through_sensor(&parent(&["SCK", "CS"]), Some(&child(&["SCK", "CS_ADC"])));
    let messages: Vec<String> = found(&ctx, RuleKind::HarnessEntryMismatch)
        .into_iter()
        .map(|d| d.message)
        .collect();
    assert_eq!(
        messages,
        ["sensor expects entry CS_ADC; this harness has CS"]
    );
}

#[test]
fn matching_nested_entries_carried_through_a_child_report_nothing() {
    let mut near = parent(&["UART"]);
    nest_uart(&mut near, &["TX", "RX"]);
    let mut far = child(&["UART"]);
    nest_uart(&mut far, &["RX", "TX"]);
    let hits = found(
        &through_sensor(&near, Some(&far)),
        RuleKind::HarnessEntryMismatch,
    );
    assert!(hits.is_empty(), "{hits:?}");
}

/// `parent` -> `sensor` -> `inner` (both passing the harness on) -> `deep`:
/// ERC looks through both carrying sheets, as the netlist joins through both.
#[test]
fn a_harness_carried_through_two_children_is_matched_against_the_far_connector() {
    let mut inner = pass_through();
    inner.child_sheets[0].filename = "deep.snxsch".into();
    let mut inner_ctx = ErcContext::from_snapshot(&inner);
    inner_ctx.children.insert(
        "deep.snxsch".into(),
        Arc::new(ErcContext::from_snapshot(&child(&["SCK", "CS_ADC"]))),
    );
    let mut sensor = ErcContext::from_snapshot(&pass_through());
    sensor
        .children
        .insert("inner.snxsch".into(), Arc::new(inner_ctx));
    let mut ctx = ErcContext::from_snapshot(&parent(&["SCK", "CS"]));
    ctx.children
        .insert("sensor.snxsch".into(), Arc::new(sensor));
    let messages: Vec<String> = found(&ctx, RuleKind::HarnessEntryMismatch)
        .into_iter()
        .map(|d| d.message)
        .collect();
    assert_eq!(
        messages,
        ["sensor expects entry CS_ADC; this harness has CS"]
    );
}

/// The 2026-11-23 rule, kept where the carry reaches no connector: the
/// signals stop at the child, so each entry is reported.
#[test]
fn a_carry_that_reaches_no_connector_reports_every_entry() {
    let ctx = through_sensor(&parent(&["SCK", "CS"]), None);
    let mut messages: Vec<String> = found(&ctx, RuleKind::HarnessEntryMismatch)
        .into_iter()
        .map(|d| d.message)
        .collect();
    messages.sort();
    assert_eq!(
        messages,
        ["sensor has no entry CS", "sensor has no entry SCK"]
    );
}

/// `sheet`'s connector gets a `UART` connector of `names` nested at entry 0.
fn nest_uart(sheet: &mut SchematicSheet, names: &[&str]) {
    let at = sheet.harness.connectors[0].entry_point(0);
    let inner = harness_connector("UART", pt(at.x - 40.0, at.y + 40.0), names);
    sheet
        .harness
        .wires
        .push(harness_wire(inner.tip_point(), at));
    sheet.harness.connectors.push(inner);
}

#[test]
fn a_nested_entry_only_the_parent_has_is_named_by_its_path() {
    let mut near = parent(&["UART"]);
    nest_uart(&mut near, &["TX", "RX"]);
    let mut far = child(&["UART"]);
    nest_uart(&mut far, &["TX"]);
    let hits = found(&with_child(&near, &far), RuleKind::HarnessEntryMismatch);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].message, "sensor has no entry UART.RX");
}

#[test]
fn a_nested_entry_only_the_child_has_is_named_by_its_path() {
    let mut near = parent(&["UART"]);
    nest_uart(&mut near, &["TX"]);
    let mut far = child(&["UART"]);
    nest_uart(&mut far, &["TX", "RX"]);
    let hits = found(&with_child(&near, &far), RuleKind::HarnessEntryMismatch);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(
        hits[0].message,
        "sensor expects entry UART.RX; this harness lacks it"
    );
}

/// A rename of the top entry would move every leaf under it, so a nested
/// difference is never offered as one.
#[test]
fn a_nested_difference_is_never_paired_as_a_rename() {
    let mut near = parent(&["UART"]);
    nest_uart(&mut near, &["TX", "RTS"]);
    let mut far = child(&["UART"]);
    nest_uart(&mut far, &["TX", "RX"]);
    let hits = found(&with_child(&near, &far), RuleKind::HarnessEntryMismatch);
    let mut messages: Vec<&str> = hits.iter().map(|d| d.message.as_str()).collect();
    messages.sort_unstable();
    assert_eq!(
        messages,
        [
            "sensor expects entry UART.RX; this harness lacks it",
            "sensor has no entry UART.RTS",
        ]
    );
}

#[test]
fn matching_nested_entries_report_nothing() {
    let mut near = parent(&["UART"]);
    nest_uart(&mut near, &["TX", "RX"]);
    let mut far = child(&["UART"]);
    nest_uart(&mut far, &["RX", "TX"]);
    let hits = found(&with_child(&near, &far), RuleKind::HarnessEntryMismatch);
    assert!(hits.is_empty(), "{hits:?}");
}

#[test]
fn an_entry_the_definition_does_not_list_is_reported() {
    let ctx = ErcContext::from_snapshot(&child(&["SCK", "CS", "IRQ"]));
    let messages = found_with_definitions(
        &ctx,
        &[harness_definition("SPI_BUS", &["SCK", "CS"])],
        RuleKind::HarnessEntryMismatch,
    );
    assert_eq!(messages, ["SPI_BUS defines no entry IRQ"]);
}

#[test]
fn a_definition_entry_missing_on_the_connector_names_both() {
    let ctx = ErcContext::from_snapshot(&child(&["SCK", "CS"]));
    let messages = found_with_definitions(
        &ctx,
        &[harness_definition("SPI_BUS", &["SCK", "CS_ADC"])],
        RuleKind::HarnessEntryMismatch,
    );
    assert_eq!(
        messages,
        ["SPI_BUS expects entry CS_ADC; this harness has CS"]
    );
    // Without definitions the check is skipped.
    let bare = ErcContext::from_snapshot(&child(&["SCK", "CS"]));
    assert!(found(&bare, RuleKind::HarnessEntryMismatch).is_empty());
}

#[test]
fn two_types_on_one_harness_conflict() {
    let ctx = crate::fixtures::context_for(RuleKind::HarnessTypeConflict);
    let hits = found(&ctx, RuleKind::HarnessTypeConflict);
    assert_eq!(hits.len(), 1);
    assert_eq!(
        hits[0].message,
        "Harness types SPI_BUS and UART meet on one harness"
    );
    assert!(hits[0].peer.is_some());
}

#[test]
fn a_port_and_a_typed_entry_on_a_harness_are_connected() {
    let ctx = with_child(&parent(&["SCK"]), &child(&["SCK"]));
    assert!(found(&ctx, RuleKind::SheetPinUnconnected).is_empty());
    let child_ctx = ErcContext::from_snapshot(&child(&["SCK"]));
    assert!(found(&child_ctx, RuleKind::HierPortDisconnected).is_empty());
}

#[test]
fn a_wire_into_a_harness_entry_does_not_dangle() {
    let mut s = child(&["SCK"]);
    let at = s.harness.connectors[0].entry_point(0);
    s.wires.push(Wire {
        uuid: Uuid::now_v7(),
        start: pt(at.x - 10.0, at.y),
        end: at,
        ..Default::default()
    });
    let ctx = ErcContext::from_snapshot(&s);
    let dangling: Vec<_> = found(&ctx, RuleKind::DanglingWire)
        .into_iter()
        .filter(|d| (d.location.x - at.x).abs() < 1e-6)
        .collect();
    assert!(dangling.is_empty(), "{dangling:?}");
}

/// #4374: a Global port that joins nothing is reported.
#[test]
fn a_global_port_with_no_connector_and_no_typed_entry_is_reported() {
    let ctx = crate::fixtures::context_for(RuleKind::HarnessPortUnjoined);
    let hits = found(&ctx, RuleKind::HarnessPortUnjoined);
    assert_eq!(hits.len(), 1);
    assert_eq!(
        hits[0].message,
        "Global harness port SPI_BUS has no connector of its own or typed sheet entry on its harness; it joins nothing"
    );
    assert_eq!(hits[0].severity, crate::Severity::Warning);
    assert!(hits[0].primary.is_some());
}

#[test]
fn a_hierarchical_port_with_nothing_on_its_harness_is_not_reported() {
    let mut s = SchematicSheet::default();
    let at = pt(40.0, 10.0);
    s.harness.wires.push(harness_wire(pt(20.0, 10.0), at));
    s.labels
        .push(Label::new("SPI_BUS", at, LabelType::Hierarchical));
    let ctx = ErcContext::from_snapshot(&s);
    assert!(found(&ctx, RuleKind::HarnessPortUnjoined).is_empty());
}

#[test]
fn a_global_port_with_a_connector_or_a_typed_entry_is_not_reported() {
    let mut with_connector = child(&["SCK"]);
    with_connector.labels[0].label_type = LabelType::Global;
    let ctx = ErcContext::from_snapshot(&with_connector);
    assert!(found(&ctx, RuleKind::HarnessPortUnjoined).is_empty());
    // The typed entry `SPI_BUS` of `parent` is where the harness ends.
    let mut with_entry = parent(&["SCK"]);
    with_entry.harness.connectors.clear();
    with_entry
        .labels
        .push(Label::new("SPI_BUS", pt(60.0, 20.0), LabelType::Global));
    let ctx = ErcContext::from_snapshot(&with_entry);
    assert!(found(&ctx, RuleKind::HarnessPortUnjoined).is_empty());
}
