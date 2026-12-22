//! #2182: on a comma layout the keypad's decimal key types `.` in each
//! Requirements field that takes a decimal (a length, cost, current,
//! voltage or percentage), typed through the Project tab as it lays out.

use serde_json::{Value, json};
use signex_types::project::RequirementField;

use super::super::RequirementsMsg;
use super::tests::app;
use crate::app::{Message, ProjectMsg, ProjectTabMsg};

const WINDOW: iced::Size = iced::Size::new(1600.0, 2400.0);

/// The text `field` of the one requirement `entry`, whose box shows `77`,
/// publishes when it takes the keypad's decimal key on a comma layout.
fn keypad_decimal_typed(entry: Value, field: RequirementField) -> String {
    let (app, id, _dir) = app(json!([entry]));
    let messages =
        crate::keypad_probe::keypad_decimal_in(|| app.view_project_tab(id), WINDOW, "77");
    crate::keypad_probe::last_typed(messages, |m| match m {
        Message::Project(ProjectMsg::Tab(ProjectTabMsg::Requirements {
            msg: RequirementsMsg::FieldEdited { field: f, text, .. },
            ..
        })) if f == field => Some(text),
        _ => None,
    })
}

/// The keypad's decimal key typed a point, never a comma.
fn assert_typed_point(typed: &str) {
    assert!(typed.contains('.') && !typed.contains(','), "{typed:?}");
}

#[test]
fn the_keypad_decimal_key_types_a_point_in_the_board_size_max_width() {
    let entry = json!({"id": "b", "kind": "board_size", "max_width_mm": 77, "max_height_mm": 40});
    assert_typed_point(&keypad_decimal_typed(entry, RequirementField::MaxWidthMm));
}

#[test]
fn the_keypad_decimal_key_types_a_point_in_the_board_size_max_height() {
    let entry = json!({"id": "b", "kind": "board_size", "max_width_mm": 50, "max_height_mm": 77});
    assert_typed_point(&keypad_decimal_typed(entry, RequirementField::MaxHeightMm));
}

#[test]
fn the_keypad_decimal_key_types_a_point_in_the_net_class_min_trace_width() {
    let entry = json!({"id": "n", "kind": "net_class", "nets": "*",
        "min_trace_width_mm": 77, "min_clearance_mm": 0.15});
    assert_typed_point(&keypad_decimal_typed(
        entry,
        RequirementField::MinTraceWidthMm,
    ));
}

#[test]
fn the_keypad_decimal_key_types_a_point_in_the_net_class_min_clearance() {
    let entry = json!({"id": "n", "kind": "net_class", "nets": "*",
        "min_trace_width_mm": 0.15, "min_clearance_mm": 77});
    assert_typed_point(&keypad_decimal_typed(
        entry,
        RequirementField::MinClearanceMm,
    ));
}

#[test]
fn the_keypad_decimal_key_types_a_point_in_the_bom_cost_max_unit_cost() {
    let entry = json!({"id": "c", "kind": "bom_cost", "quantity": 100,
        "currency": "USD", "max_unit_cost": 77});
    assert_typed_point(&keypad_decimal_typed(entry, RequirementField::MaxUnitCost));
}

/// A rail budget on `VCC` with every number set, `field` holding 77.
fn rail_budget(field: RequirementField) -> Value {
    let mut entry = json!({"id": "r", "kind": "rail_budget", "net": "VCC", "voltage": 3.3,
        "tolerance_percent": 5, "max_current_a": 2, "margin_percent": 10});
    entry[field.key()] = json!(77);
    entry
}

#[test]
fn the_keypad_decimal_key_types_a_point_in_the_rail_budget_voltage() {
    let field = RequirementField::Voltage;
    assert_typed_point(&keypad_decimal_typed(rail_budget(field), field));
}

#[test]
fn the_keypad_decimal_key_types_a_point_in_the_rail_budget_tolerance() {
    let field = RequirementField::TolerancePercent;
    assert_typed_point(&keypad_decimal_typed(rail_budget(field), field));
}

#[test]
fn the_keypad_decimal_key_types_a_point_in_the_rail_budget_max_current() {
    let field = RequirementField::MaxCurrentA;
    assert_typed_point(&keypad_decimal_typed(rail_budget(field), field));
}

#[test]
fn the_keypad_decimal_key_types_a_point_in_the_rail_budget_margin() {
    let field = RequirementField::MarginPercent;
    assert_typed_point(&keypad_decimal_typed(rail_budget(field), field));
}
