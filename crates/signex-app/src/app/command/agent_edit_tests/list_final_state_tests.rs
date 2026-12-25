//! An edit list is judged and answered by the document it leaves: a wire's
//! open end may be joined by a later edit of the list, and a wire edit
//! answers the net its run is on once the whole list has run.

use serde_json::{Value, json};
use signex_types::schematic::{Label, LabelType, Point, SchematicSheet, Symbol};

use super::super::CommandOutcome;
use super::super::agent_edit_cross_sheet_tests::{apply_both, kid, top, two_sheets};
use super::super::queries::tests::path;
use super::{applied, apply, fixture, r1_sheet, refusal, revision, run};
use crate::app::Signex;

/// One sheet per test file name: the log is shared with the tests beside.
const FILE: &str = "final-state.snxsch";
const SHEET: u128 = 300;
/// The point the wires below leave open, then join.
const X: [f64; 2] = [30.0, 10.0];

/// R1 at (20, 10) with pins at x 16.19 and 23.81, R2 at (50, 10) with pins
/// at x 46.19 and 53.81; clean and in view, snap off.
fn app_with_parts() -> Signex {
    app_with_parts_and(|_| {})
}

/// [`app_with_parts`] with `more` added to the sheet.
fn app_with_parts_and(more: impl FnOnce(&mut SchematicSheet)) -> Signex {
    let _ = crate::diagnostics::init_logging();
    let (mut app, _task) = Signex::new();
    let mut sheet = r1_sheet(SHEET, 20.0);
    more(&mut sheet);
    let r2 = Symbol {
        uuid: uuid::Uuid::now_v7(),
        reference: "R2".into(),
        position: Point::new(50.0, 10.0),
        ..sheet.symbols[0].clone()
    };
    sheet.symbols.push(r2);
    sheet.grid_mm = 0.1;
    fixture::add_sheet_with(&mut app, &path(FILE), sheet);
    app.document_state.mark_document_clean(&path(FILE));
    app.ui_state.snap_enabled = false;
    app
}

/// A wire from R1's pin 2 to `X`, where nothing is yet.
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

fn wires(app: &Signex) -> usize {
    app.document_state.engines[&path(FILE)]
        .document()
        .wires
        .len()
}

/// The open end of the first edit is joined by the power port the second
/// places there: the list lands, and the wire answers the port's net.
#[test]
fn a_wire_whose_end_a_later_power_port_joins_is_accepted_and_answers_its_net() {
    let mut app = app_with_parts();
    let answer = applied(&mut app, FILE, json!([wire_to_x(), port_at(X, "GND")]));
    assert_eq!(answer["changed"], true, "{answer}");
    let net = &answer["results"][0]["net"];
    assert_eq!(net["name"], "GND", "{answer}");
    assert!(pins(net).contains(&"R1.2".to_string()), "{answer}");
    assert_eq!(wires(&app), 1);
}

/// Nothing later in the list joins the end: the list is refused, naming the
/// edit and the end, and nothing of it stays.
#[test]
fn a_wire_end_nothing_in_the_list_joins_is_refused_and_nothing_is_applied() {
    let mut app = app_with_parts();
    let before = revision(&app, FILE);
    let reason = refusal(apply(
        &mut app,
        FILE,
        json!([
            {"id": "place_junction", "args": {"at": [40, 40]}},
            wire_to_x(),
        ]),
    ));
    assert!(reason.contains("edit 2 (`place_wire`)"), "{reason}");
    assert!(
        reason.contains("`end` 30,10 has nothing to connect to"),
        "{reason}"
    );
    assert!(!reason.contains("`start`"), "{reason}");
    assert!(reason.contains("allow_open=true"), "{reason}");
    assert!(reason.ends_with("Nothing was applied"), "{reason}");
    assert_eq!(revision(&app, FILE), before);
    let sheet = app.document_state.engines[&path(FILE)].document();
    assert!(sheet.wires.is_empty() && sheet.junctions.is_empty());
    assert!(!app.document_state.is_document_dirty(&path(FILE)));
}

/// A later label, or a later wire that runs on from the end, joins it too.
#[test]
fn a_wire_end_a_later_label_or_wire_joins_is_accepted() {
    let mut app = app_with_parts();
    let label = json!({"id": "place_net_label", "args": {"at": X, "text": "SIG"}});
    let answer = applied(&mut app, FILE, json!([wire_to_x(), label]));
    assert_eq!(answer["results"][0]["net"]["name"], "SIG", "{answer}");

    let mut app = app_with_parts();
    let on = json!({"id": "place_wire", "args": {"start": X, "end": "R2.1"}});
    let answer = applied(&mut app, FILE, json!([wire_to_x(), on]));
    assert_eq!(answer["changed"], true, "{answer}");
    for result in [&answer["results"][0], &answer["results"][1]] {
        let pins = pins(&result["net"]);
        assert!(
            pins.contains(&"R1.2".to_string()) && pins.contains(&"R2.1".to_string()),
            "{answer}"
        );
    }
}

/// Two wires on islands a later pair of GND ports names: every wire answer
/// carries the name `find_items` finds them by after the commit, not the
/// name its net had when the edit ran.
#[test]
fn wire_answers_name_their_nets_as_find_items_does_after_the_list() {
    let mut app = app_with_parts();
    let second = json!({"id": "place_wire", "args": {"start": [40, 10], "end": "R2.1"}});
    let answer = applied(
        &mut app,
        FILE,
        json!([
            wire_to_x(),
            second,
            port_at(X, "GND"),
            port_at([40.0, 10.0], "GND"),
        ]),
    );
    for index in [0, 1] {
        assert_eq!(
            answer["results"][index]["net"]["name"], "GND",
            "edit {index}: {answer}"
        );
    }
    let document = format!("document={}", path(FILE).display());
    let found = super::super::queries::tests::answer(
        &mut app,
        "find_items",
        &["net=GND", "kind=wire", &document],
    );
    assert_eq!(found["count"], 2, "{found}");

    // The negative copy: the same wire answered alone, before any port, is
    // on a net that is not GND.
    let mut alone = app_with_parts();
    let wire = json!({"id": "place_wire", "args": {"start": "R1.2", "end": X, "allow_open": true}});
    let answer = applied(&mut alone, FILE, json!([wire]));
    assert_ne!(answer["results"][0]["net"]["name"], "GND", "{answer}");
}

/// The first edits of a list in the shape that answered `GND_10`: a GND
/// power port and a wire to it, then a hierarchical GND label and a wire to
/// it. A hierarchical label does not join a net by name, so the sheet has two
/// nets named GND and the netlist numbers one of them.
fn two_gnd_islands() -> Vec<Value> {
    let label_at = [40.0, 10.0];
    vec![
        port_at(X, "GND"),
        wire_to_x(),
        json!({"id": "place_hierarchical_label", "args": {"at": label_at, "text": "GND"}}),
        json!({"id": "place_wire", "args": {"start": "R2.1", "end": label_at}}),
    ]
}

/// A later wire joins the two GND islands: every wire answer says `GND`, the
/// name `find_items` finds every wire of the sheet by after the commit, not
/// the `GND_<n>` one of them had when its edit ran.
#[test]
fn a_numbered_name_a_net_had_partway_through_the_list_is_not_answered() {
    // The negative copy: the islands alone. They stay apart after the list,
    // so the two answers keep two names, one of them numbered.
    let mut app = app_with_parts();
    let answer = applied(&mut app, FILE, Value::Array(two_gnd_islands()));
    let names: Vec<String> = [1, 3]
        .iter()
        .map(|i| {
            answer["results"][*i]["net"]["name"]
                .as_str()
                .unwrap_or("")
                .to_string()
        })
        .collect();
    let numbered = names.iter().filter(|n| n.starts_with("GND_")).count();
    assert_eq!(numbered, 1, "{answer}");
    assert!(names.iter().any(|n| n == "GND"), "{answer}");

    // The same edits and a wire from the port to the label: one GND net.
    let mut app = app_with_parts();
    let mut edits = two_gnd_islands();
    edits.push(json!({"id": "place_wire", "args": {"start": X, "end": [40, 10]}}));
    let answer = applied(&mut app, FILE, Value::Array(edits));
    for index in [1, 3, 4] {
        assert_eq!(
            answer["results"][index]["net"]["name"], "GND",
            "edit {index}: {answer}"
        );
    }
    let net = &answer["results"][1]["net"];
    for pin in ["R1.2", "R2.1"] {
        assert!(pins(net).contains(&pin.to_string()), "{pin}: {answer}");
    }
    let document = format!("document={}", path(FILE).display());
    let found = super::super::queries::tests::answer(
        &mut app,
        "find_items",
        &["net=GND", "kind=wire", &document],
    );
    assert_eq!(found["count"], wires(&app), "{found}");
}

/// Outside a list a wire is judged alone, as before: an open end is refused.
#[test]
fn a_single_wire_command_with_an_open_end_is_still_refused() {
    let mut app = app_with_parts();
    let before = revision(&app, FILE);
    let reason = refusal(run(
        &mut app,
        "place_wire",
        &[
            "start=R1.2".to_string(),
            "end=30,10".to_string(),
            format!("document={}", path(FILE).display()),
        ],
    ));
    assert!(
        reason.contains("`end` 30,10 has nothing to connect to"),
        "{reason}"
    );
    assert!(!reason.contains("edit "), "{reason}");
    assert_eq!(revision(&app, FILE), before);
    assert_eq!(wires(&app), 0);
}

/// `list` on the fixture sheet is refused for edit `index`'s `end` 30,10
/// alone, and nothing of it stays.
fn refused_for_the_end_at_x(mut app: Signex, list: Value, index: usize) -> String {
    let before = revision(&app, FILE);
    let wires_before = wires(&app);
    let reason = refusal(apply(&mut app, FILE, list));
    assert!(
        reason.contains(&format!("edit {index} (`place_wire`)")),
        "{reason}"
    );
    assert!(
        reason.contains("`end` 30,10 has nothing to connect to"),
        "{reason}"
    );
    assert!(!reason.contains("`start`"), "{reason}");
    assert_eq!(revision(&app, FILE), before);
    assert_eq!(wires(&app), wires_before);
    reason
}

/// A later edit that moves R1 stretches the wire at its pin end; the end at
/// `X` still has nothing to connect to, so the list is refused.
#[test]
fn a_part_move_that_stretches_the_wire_leaves_its_open_end_refused() {
    let app = app_with_parts();
    let r1 = app.document_state.engines[&path(FILE)].document().symbols[0].uuid;
    let moved =
        json!({"id": "set_object_position", "args": {"id": r1.to_string(), "at": [22, 10]}});
    refused_for_the_end_at_x(app, json!([wire_to_x(), moved]), 1);
}

/// The wire's end met a label when it was placed; a later edit deletes that
/// label, so on the sheet the list leaves the end has nothing.
#[test]
fn a_later_edit_that_deletes_what_joined_the_end_refuses_the_list() {
    let delete = json!({"id": "delete_selection", "args": {"ids": [label_sig().to_string()]}});
    let reason = refused_for_the_end_at_x(app_with_sig_at_x(), json!([wire_to_x(), delete]), 1);
    // The end met the label when the wire landed: the refusal names the
    // edit that cut it off, by index and id.
    assert!(
        reason.contains(
            "`end` 30,10 has nothing to connect to: edit 2 (`delete_selection`) cut it off"
        ),
        "{reason}"
    );
    assert!(reason.contains("allow_open=true"), "{reason}");
}

/// A later edit that moves the label the end met off it: the refusal names
/// the moving edit.
#[test]
fn a_later_edit_that_moves_what_joined_the_end_is_named() {
    let at = json!({"id": label_sig().to_string(), "at": [30, 20]});
    let moved = json!({"id": "set_object_position", "args": at});
    let reason = refused_for_the_end_at_x(app_with_sig_at_x(), json!([wire_to_x(), moved]), 1);
    assert!(
        reason.contains("edit 2 (`set_object_position`) cut it off"),
        "{reason}"
    );
}

/// An end cut off and joined again later in the list is connected on the
/// sheet the list leaves: the list lands.
#[test]
fn an_end_cut_off_and_joined_again_is_accepted() {
    let mut app = app_with_sig_at_x();
    let delete = json!({"id": "delete_selection", "args": {"ids": [label_sig().to_string()]}});
    let again = json!({"id": "place_net_label", "args": {"at": X, "text": "SIG2"}});
    let answer = applied(&mut app, FILE, json!([wire_to_x(), delete, again]));
    assert_eq!(answer["changed"], true, "{answer}");
    assert_eq!(answer["results"][0]["net"]["name"], "SIG2", "{answer}");
}

/// The same list with `allow_open=true` on the wire: the cut-off end is
/// intended, and the list lands.
#[test]
fn a_cut_off_end_of_a_wire_placed_with_allow_open_is_accepted() {
    let mut app = app_with_sig_at_x();
    let wire = json!({"id": "place_wire", "args": {"start": "R1.2", "end": X, "allow_open": true}});
    let delete = json!({"id": "delete_selection", "args": {"ids": [label_sig().to_string()]}});
    let answer = applied(&mut app, FILE, json!([wire, delete]));
    assert_eq!(answer["changed"], true, "{answer}");
    assert_eq!(wires(&app), 1);
}

/// A later edit that moves R1 with both ends of the wire on pins: the wire
/// follows the pin and both ends stay connected, so the list lands.
#[test]
fn a_part_move_that_keeps_both_ends_connected_is_accepted() {
    let mut app = app_with_parts();
    let r1 = app.document_state.engines[&path(FILE)].document().symbols[0].uuid;
    let wire = json!({"id": "place_wire", "args": {"start": "R1.2", "end": "R2.1"}});
    let moved =
        json!({"id": "set_object_position", "args": {"id": r1.to_string(), "at": [22, 10]}});
    let answer = applied(&mut app, FILE, json!([wire, moved]));
    assert_eq!(answer["changed"], true, "{answer}");
}

/// The id of the net label `SIG` [`app_with_sig_at_x`] puts at `X`.
fn label_sig() -> uuid::Uuid {
    uuid::Uuid::from_u128(310)
}

/// [`app_with_parts`] with the net label `SIG` at `X`.
fn app_with_sig_at_x() -> Signex {
    app_with_parts_and(|sheet| {
        sheet.labels.push(Label {
            uuid: label_sig(),
            ..Label::new("SIG", Point::new(X[0], X[1]), LabelType::Net)
        });
    })
}

/// A route of two wires whose last end meets nothing: the joint is joined,
/// and the refusal names the second edit.
#[test]
fn a_chain_whose_last_end_stays_open_names_the_last_edit() {
    let mut app = app_with_parts();
    let on = json!({"id": "place_wire", "args": {"start": X, "end": [30, 20]}});
    let reason = refusal(apply(&mut app, FILE, json!([wire_to_x(), on])));
    assert!(reason.contains("edit 2 (`place_wire`)"), "{reason}");
    assert!(
        reason.contains("`end` 30,20 has nothing to connect to"),
        "{reason}"
    );
    assert!(!reason.contains("edit 1"), "{reason}");
    assert_eq!(wires(&app), 0);
}

/// An open end on the second sheet of a two-sheet list is judged on that
/// sheet: refused while nothing there joins it, accepted once a later edit
/// on that sheet does.
#[test]
fn an_open_end_on_the_second_sheet_of_a_list_is_judged_on_that_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = two_sheets(&dir);
    let (top, kid) = (top(&dir), kid(&dir));
    let revisions = |app: &Signex| {
        let of = |p: &std::path::Path| app.document_state.engines[p].revision();
        (of(&top), of(&kid))
    };
    let before = revisions(&app);
    let on_kid = kid.display().to_string();
    let wire = json!({"id": "place_wire", "args": {"start": [34, 34], "end": [36, 34], "document": on_kid}});
    let label = |x: f64| json!({"id": "place_net_label", "args": {"at": [x, 34.0], "text": "P", "document": on_kid}});
    let junction = json!({"id": "place_junction", "args": {"at": [20, 20]}});
    let reason = refusal(apply_both(
        &mut app,
        &dir,
        json!([junction, wire, label(34.0)]),
    ));
    assert!(reason.contains("edit 2 (`place_wire`)"), "{reason}");
    assert!(
        reason.contains("`end` 36,34 has nothing to connect to"),
        "{reason}"
    );
    assert!(!reason.contains("`start`"), "{reason}");
    assert_eq!(revisions(&app), before);

    let outcome = apply_both(&mut app, &dir, json!([wire, label(34.0), label(36.0)]));
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
}
