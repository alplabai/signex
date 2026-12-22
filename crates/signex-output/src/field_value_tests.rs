//! The one rule a value is shown by (#1596, #1986), for the canvas and every
//! output alike.

use super::*;
use std::collections::BTreeMap;

fn part(reference: &str, value: &str) -> Symbol {
    Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: "Device:R".to_string(),
        reference: reference.to_string(),
        value: value.to_string(),
        ..Default::default()
    }
}

fn project() -> ProjectMetadata {
    let params = BTreeMap::from([
        ("title".to_string(), "Supply".to_string()),
        ("VCC".to_string(), "5V".to_string()),
    ]);
    let mut metadata = ProjectMetadata::from_values(&params);
    metadata.project_parameters = Some(params);
    metadata
}

#[test]
fn an_expression_markup_and_a_special_string_resolve_by_one_rule() {
    let metadata = project();
    let special = sheet_context(&metadata);
    let mut tolerance = part("R1", "${TITLE} @{Tolerance}");
    tolerance
        .fields
        .insert("Tolerance".to_string(), "1%".to_string());
    let symbols = vec![tolerance, part("R2", "= VCC / 10mA")];
    let scope = ValueScope::of_sheet(&symbols, Some(&special));
    assert_eq!(shown_value(&scope, &symbols[0]).text, "Supply 1%");
    assert_eq!(shown_value(&scope, &symbols[1]).text, "500Ω");
}

#[test]
fn a_value_that_does_not_evaluate_shows_its_source_and_says_why() {
    let symbols = vec![part("R1", "= R9.Value")];
    let shown = shown_value(&ValueScope::of_sheet(&symbols, None), &symbols[0]);
    assert_eq!(shown.text, "= R9.Value");
    assert_eq!(
        shown.error,
        Some(ExprError::Unknown("R9.Value".to_string()))
    );
}

#[test]
fn a_power_port_value_is_a_net_name() {
    let metadata = project();
    let special = sheet_context(&metadata);
    let mut port = part("#PWR1", "${VCC}");
    port.is_power = true;
    let mut evaluated = part("#PWR2", "= VCC");
    evaluated.is_power = true;
    let symbols = vec![port, evaluated];
    let scope = ValueScope::of_sheet(&symbols, Some(&special));
    assert_eq!(shown_value(&scope, &symbols[0]).text, "${VCC}");
    assert_eq!(shown_value(&scope, &symbols[1]).text, "= VCC");
}

/// #4070: a parameter text reads by the value's rule, its name in front
/// when asked, and draws nothing hidden, without its parameter or on a
/// power port.
#[test]
fn a_parameter_text_reads_as_the_value_does() {
    let metadata = project();
    let special = sheet_context(&metadata);
    let mut resistor = part("R1", "10k");
    resistor
        .fields
        .insert("Note".to_string(), "${TITLE}".to_string());
    resistor
        .fields
        .insert("Current".to_string(), "= VCC / 10mA".to_string());
    let note = resistor.new_field_text("Note", uuid::Uuid::from_u128(1));
    let mut current = resistor.new_field_text("Current", uuid::Uuid::from_u128(2));
    current.show_name = true;
    let symbols = vec![resistor];
    let scope = ValueScope::of_sheet(&symbols, Some(&special));
    let r1 = &symbols[0];
    assert_eq!(
        shown_field_text(&scope, r1, &note).as_deref(),
        Some("Supply")
    );
    assert_eq!(
        shown_field_text(&scope, r1, &current).as_deref(),
        Some("Current: 500Ω")
    );

    let mut hidden = note.clone();
    hidden.text.hidden = true;
    assert_eq!(shown_field_text(&scope, r1, &hidden), None);
    let gone = r1.new_field_text("Gone", uuid::Uuid::from_u128(3));
    assert_eq!(shown_field_text(&scope, r1, &gone), None);
    let mut port = r1.clone();
    port.is_power = true;
    assert_eq!(shown_field_text(&scope, &port, &note), None);
}
