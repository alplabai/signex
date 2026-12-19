//! An edit list's answers name their nets on the document the list leaves: a
//! label or power port item answers its net, the list lists every net its
//! items touched, and a power port placed on a part's pin without a wire is
//! reported. `query_pins` rows carry their net.

use serde_json::{Value, json};
use signex_types::schematic::{Point, Symbol};

use super::super::queries::tests::{answer, path};
use super::{applied, fixture, r1_sheet};
use crate::app::Signex;

/// One sheet per test file name: the log is shared with the tests beside.
const FILE: &str = "item-nets.snxsch";
const SHEET: u128 = 320;
/// An empty point right of R1, as in the final-state tests.
const X: [f64; 2] = [30.0, 10.0];
/// R1's pin 2.
const R1_2: [f64; 2] = [23.81, 10.0];

/// R1 at (20, 10) with pins at x 16.19 and 23.81, R2 at (50, 10) with pins
/// at x 46.19 and 53.81, on a 0.01 mm grid so a pin tip is a point a click
/// lands on; clean and in view, snap off.
fn app_with_parts() -> Signex {
    let _ = crate::diagnostics::init_logging();
    let (mut app, _task) = Signex::new();
    let mut sheet = r1_sheet(SHEET, 20.0);
    let r2 = Symbol {
        uuid: uuid::Uuid::now_v7(),
        reference: "R2".into(),
        position: Point::new(50.0, 10.0),
        ..sheet.symbols[0].clone()
    };
    sheet.symbols.push(r2);
    sheet.grid_mm = 0.01;
    fixture::add_sheet_with(&mut app, &path(FILE), sheet);
    app.document_state.mark_document_clean(&path(FILE));
    app.ui_state.snap_enabled = false;
    app
}

fn wire_to_x() -> Value {
    json!({"id": "place_wire", "args": {"start": "R1.2", "end": X}})
}

fn port_at(at: [f64; 2], name: &str) -> Value {
    json!({"id": "place_power_symbol", "args": {"at": at, "net_name": name, "lib_id": format!("power:{name}")}})
}

fn pins(net: &Value) -> Vec<String> {
    (net["pins"].as_array().into_iter().flatten())
        .filter_map(|p| p.as_str().map(str::to_string))
        .collect()
}

/// A wire, a label on its end and a junction off every net: the wire keeps
/// its report and its `{name, pins}` net, the label answers its net, the
/// junction still answers `null`, and the list names the one net it touched.
#[test]
fn a_label_item_answers_its_net_and_the_wire_keeps_its_report() {
    let mut app = app_with_parts();
    let label = json!({"id": "place_net_label", "args": {"at": X, "text": "SIG"}});
    let junction = json!({"id": "place_junction", "args": {"at": [40, 40]}});
    let answer = applied(&mut app, FILE, json!([wire_to_x(), label, junction]));
    let results = answer["results"].as_array().expect("results");
    assert_eq!(results.len(), 3, "{answer}");

    let wire = &results[0];
    assert_eq!(wire["dry_run"], false, "{answer}");
    assert!(wire["segments"].is_array(), "{answer}");
    assert_eq!(wire["net"]["name"], "SIG", "{answer}");
    assert_eq!(pins(&wire["net"]), ["R1.2"], "{answer}");

    assert_eq!(results[1], json!({"net": {"name": "SIG"}}), "{answer}");
    assert_eq!(results[2], Value::Null, "{answer}");

    assert_eq!(
        answer["nets"],
        json!({"SIG": {"pins": ["R1.2"]}}),
        "{answer}"
    );
    assert!(answer.get("warnings").is_none(), "{answer}");
}

/// A power port that joins a wire's end answers its net, and the list names
/// it once though two items touched it.
#[test]
fn a_power_port_item_answers_its_net() {
    let mut app = app_with_parts();
    let answer = applied(&mut app, FILE, json!([wire_to_x(), port_at(X, "GND")]));
    assert_eq!(answer["results"][0]["net"]["name"], "GND", "{answer}");
    assert_eq!(
        answer["results"][1],
        json!({"net": {"name": "GND"}}),
        "{answer}"
    );
    let nets = answer["nets"].as_object().expect("nets");
    assert_eq!(nets.len(), 1, "{answer}");
    assert!(pins(&nets["GND"]).contains(&"R1.2".to_string()), "{answer}");
    assert!(answer.get("warnings").is_none(), "{answer}");
}

/// A power port on R1's pin 2 with no wire only touches the pin: the list
/// lands, says so in `warnings`, and the port is on no net.
#[test]
fn a_power_port_on_a_pin_without_a_wire_is_warned_about() {
    let mut app = app_with_parts();
    let answer = applied(&mut app, FILE, json!([port_at(R1_2, "GND")]));
    assert_eq!(answer["changed"], true, "{answer}");
    assert_eq!(
        answer["warnings"],
        json!([
            "The GND power port sits on pin R1.2 without a wire, so it does not connect; draw a wire to the pin."
        ]),
        "{answer}"
    );
    assert_eq!(answer["results"][0], Value::Null, "{answer}");
    assert!(answer.get("nets").is_none(), "{answer}");
}

/// The same port with a wire from the pin: it connects, so no warning, and
/// `query_pins` names the pin's net while R1's other pin is on none.
#[test]
fn a_power_port_a_wire_joins_is_not_warned_about_and_query_pins_names_the_net() {
    let mut app = app_with_parts();
    let wire = json!({"id": "place_wire", "args": {"start": "R1.2", "end": "R2.1"}});
    let answer = applied(&mut app, FILE, json!([port_at(R1_2, "GND"), wire]));
    assert!(answer.get("warnings").is_none(), "{answer}");
    assert_eq!(
        answer["results"][0],
        json!({"net": {"name": "GND"}}),
        "{answer}"
    );
    let gnd = &answer["nets"]["GND"];
    for pin in ["R1.2", "R2.1"] {
        assert!(pins(gnd).contains(&pin.to_string()), "{pin}: {answer}");
    }
    // The wire's answer names the port its end joins (#4088).
    let joins = answer["results"][1]["joins_ports"]
        .as_array()
        .expect("joins_ports");
    assert_eq!(joins.len(), 1, "{answer}");
    assert_eq!(joins[0]["net"], "GND", "{answer}");
    assert_eq!(joins[0]["at"], "R1.2", "{answer}");
    assert!(
        joins[0]["port"].as_str().is_some_and(|p| !p.is_empty()),
        "{answer}"
    );

    let document = format!("document={}", path(FILE).display());
    let found = answer_pins(&mut app, &document, "R1");
    let net_of = |number: &str| {
        (found.iter())
            .find(|p| p["number"] == number)
            .map(|p| p["net"].clone())
            .expect("the pin is listed")
    };
    assert_eq!(net_of("2"), "GND", "{found:?}");
    assert_eq!(net_of("1"), Value::Null, "{found:?}");
}

/// A label placed on a wire's end in one list and renamed by `set_object_text`
/// in the next: the rename keeps its own answer and gains the renamed net,
/// which the list's `nets` names with its pins.
#[test]
fn a_rename_answers_the_renamed_net_beside_its_own_answer() {
    let mut app = app_with_parts();
    let label = json!({"id": "place_net_label", "args": {"at": X, "text": "SIG"}});
    applied(&mut app, FILE, json!([wire_to_x(), label]));
    let sheet = app.document_state.engines[&path(FILE)].document();
    let uuid = (sheet.labels.iter())
        .find(|l| l.text == "SIG")
        .map(|l| l.uuid.to_string())
        .expect("the label is placed");

    let rename =
        json!({"id": "set_object_text", "args": {"id": uuid, "field": "text", "value": "DATA"}});
    let answer = applied(&mut app, FILE, json!([rename]));
    let renamed = &answer["results"][0];
    assert_eq!(renamed["id"], uuid, "{answer}");
    assert_eq!(renamed["text"]["field"], "text", "{answer}");
    assert_eq!(renamed["text"]["value"], "DATA", "{answer}");
    assert_eq!(renamed["net"], json!({"name": "DATA"}), "{answer}");
    assert_eq!(
        answer["nets"],
        json!({"DATA": {"pins": ["R1.2"]}}),
        "{answer}"
    );
}

fn answer_pins(app: &mut Signex, document: &str, designator: &str) -> Vec<Value> {
    let designator = format!("designator={designator}");
    let answered = answer(app, "query_pins", &[document, &designator]);
    answered["pins"].as_array().expect("pins").clone()
}
