//! #4074: `query_provenance` names the nets each step of a sheet joined,
//! split or renamed, by the engine's own netlist; a step that changed no
//! connectivity carries no `nets`.

use serde_json::Value;
use signex_engine::{Command, TextTarget};
use signex_net::join_cases::label_port_join::{
    LABEL_R3_2, WIRE_PIN1_B, labels_only, labels_only_r3_1_wired,
};
use signex_types::schematic::{Junction, Point, SchematicSheet, SelectedItem, SelectedKind, Wire};
use uuid::Uuid;

use super::super::tests::{answer, path};
use crate::app::Signex;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;

/// One sheet per test file name: the fixture folder is the test's own.
const FILE: &str = "provenance-nets.snxsch";

/// The #4046 sheet (R1, R2, R3, their pins 1 wired together, R1.2 on an
/// unnamed stub at y = 20, R2.2 on a stub labelled GND at y = 40, R3.2 on
/// one labelled X at y = 60, each stub from x = 25 to x = 35), and a wire at
/// x = 30 from y = 10 to y = 50 crossing the stubs of R1.2 and R2.2, tied by
/// a junction to R2.2's only.
fn sheet() -> SchematicSheet {
    sheet_from(labels_only())
}

/// [`sheet`] built on `base`, one of the #4046 sheets.
fn sheet_from(base: SchematicSheet) -> SchematicSheet {
    let mut sheet = base;
    let label = sheet.labels.iter_mut().find(|l| l.uuid == LABEL_R3_2);
    label.expect("the fixture label").text = "X".into();
    sheet.wires.push(Wire {
        uuid: Uuid::now_v7(),
        start: Point::new(30.0, 10.0),
        end: Point::new(30.0, 50.0),
        ..Default::default()
    });
    sheet.junctions.push(junction(30.0, 40.0));
    sheet
}

fn junction(x: f64, y: f64) -> Junction {
    Junction {
        uuid: Uuid::now_v7(),
        position: Point::new(x, y),
        ..Default::default()
    }
}

fn app() -> Signex {
    app_with(sheet())
}

fn app_with(sheet: SchematicSheet) -> Signex {
    let _ = crate::diagnostics::init_logging();
    let (mut app, _task) = Signex::new();
    add_sheet_with(&mut app, &path(FILE), sheet);
    app
}

/// Run `command` on the sheet as one step.
fn step(app: &mut Signex, command: Command) {
    let engine = app.document_state.engines.get_mut(&path(FILE));
    let done = engine.expect("the sheet is open").execute(command);
    assert!(done.expect("the step runs").changed);
}

/// The newest step `query_provenance` lists for the sheet.
fn last_step(app: &mut Signex) -> Value {
    let document = format!("document={}", path(FILE).display());
    let answered = answer(app, "query_provenance", &[&document]);
    let steps = answered["steps"].as_array().expect("steps");
    steps.last().cloned().expect("a step")
}

fn sorted(names: &Value) -> Vec<String> {
    let mut out: Vec<String> = (names.as_array().into_iter().flatten())
        .filter_map(|name| name.as_str().map(str::to_string))
        .collect();
    out.sort();
    out
}

#[test]
fn a_junction_where_wires_of_two_nets_cross_reports_one_join_with_both_names() {
    let mut app = app();
    step(
        &mut app,
        Command::PlaceJunction {
            junction: junction(30.0, 20.0),
        },
    );
    let nets = &last_step(&mut app)["nets"];
    let joined = nets["joined"].as_array().expect("joined");
    assert_eq!(joined.len(), 1, "{nets}");
    assert_eq!(joined[0]["into"], "GND", "{nets}");
    let from = sorted(&joined[0]["from"]);
    assert_eq!(from.len(), 2, "{nets}");
    assert!(from.contains(&"GND".to_string()), "{nets}");
    assert!(
        from.iter().any(|name| name.starts_with("N$")),
        "R1.2's unnamed net, by its auto name: {nets}"
    );
    assert_eq!(nets["split"], serde_json::json!([]), "{nets}");
    assert_eq!(nets["renamed"], serde_json::json!([]), "{nets}");
}

#[test]
fn a_junction_on_a_wire_of_one_net_reports_no_net_change() {
    let mut app = app();
    step(
        &mut app,
        Command::PlaceJunction {
            junction: junction(30.0, 45.0),
        },
    );
    let last = last_step(&mut app);
    assert_eq!(last["added"][0]["kind"], "junction", "{last}");
    assert!(last.get("nets").is_none(), "{last}");
}

#[test]
fn deleting_the_wire_that_bridged_a_net_reports_a_split() {
    // R3.1 keeps its own stub: both sides keep a wired pin.
    let mut app = app_with(sheet_from(labels_only_r3_1_wired()));
    step(
        &mut app,
        Command::DeleteSelection {
            items: vec![SelectedItem::new(WIRE_PIN1_B, SelectedKind::Wire)],
        },
    );
    let nets = &last_step(&mut app)["nets"];
    let split = nets["split"].as_array().expect("split");
    assert_eq!(split.len(), 1, "{nets}");
    assert_eq!(split[0]["into"].as_array().map(Vec::len), Some(2), "{nets}");
    assert_eq!(nets["joined"], serde_json::json!([]), "{nets}");
}

#[test]
fn a_net_label_edit_reports_a_rename() {
    let mut app = app();
    step(
        &mut app,
        Command::UpdateText {
            target: TextTarget::Label(LABEL_R3_2),
            value: "SDA".to_string(),
        },
    );
    let nets = &last_step(&mut app)["nets"];
    assert_eq!(
        nets["renamed"],
        serde_json::json!([{"from": "X", "to": "SDA"}]),
        "{nets}"
    );
}
