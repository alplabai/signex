//! #2943: `project_set_rail` sets a power rail's voltage and tolerance as
//! one undo step of the project's history, and `query_rail_budget` answers
//! every rail of the project off the UI thread: its voltage, source, loads,
//! total and headroom, from the parts' rail parameters on a closed sheet.

use std::path::PathBuf;

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_types::format::{SnxPcb, SnxSchematic};
use signex_types::pcb::{Footprint, PcbBoard, SymbolLink};
use signex_types::pcb_component::ComponentType;
use signex_types::project::VariantPart;
use signex_types::schematic::{InstancePath, Symbol};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::command::project_name_tests::{child, project_app};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::keymap::AppCommandId;

/// [`project_app`] with its folder bound, as an open leaves it.
fn bound_app(dir: &tempfile::TempDir) -> Signex {
    let mut app = project_app(dir);
    bound_project(&mut app, dir.path());
    app
}

fn project_path(app: &Signex) -> PathBuf {
    app.document_state.projects[0].path.clone()
}

/// A part `reference` with the rail parameters `fields`.
fn part(reference: &str, fields: &[(&str, &str)]) -> Symbol {
    Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:U".into(),
        reference: reference.into(),
        value: reference.into(),
        unit: 1,
        fields: fields
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect(),
        ..Symbol::default()
    }
}

/// The closed child sheet with two rails' sources and loads.
fn write_child_with_rails(dir: &tempfile::TempDir) {
    let mut sheet = child();
    sheet.symbols.push(part(
        "U1",
        &[("Rail Supply +3V3", "1A"), ("Rail Load +5V", "0.2")],
    ));
    sheet
        .symbols
        .push(part("U2", &[("Rail Load +3V3", "250mA")]));
    sheet.symbols.push(part("U3", &[("Rail Supply +5V", "2")]));
    let text = SnxSchematic::new(sheet).write_string().expect("encode");
    std::fs::write(dir.path().join("child.snxsch"), text).expect("write sheet");
}

/// The project gets a closed board on which the part `reference` of the child
/// sheet is of a type the BOM leaves out.
fn write_board_without(app: &mut Signex, dir: &tempfile::TempDir, reference: &str) {
    let text = std::fs::read_to_string(dir.path().join("child.snxsch")).expect("the child");
    let sheet = SnxSchematic::parse(&text).expect("the child reads").sheet;
    let part = (sheet.symbols.iter()).find(|part| part.reference == reference);
    let part = part.expect("the part").uuid;
    let top = &app.document_state.engines[&dir.path().join("top.snxsch")];
    let placed = InstancePath::from_chain(vec![top.document().child_sheets[0].uuid]);
    let mut footprint: Footprint = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(0xf2), "reference": reference, "value": "",
        "position": {"x": 0.0, "y": 0.0}, "layer": "TopCopper"
    }))
    .expect("a footprint");
    footprint.schematic_link = Some(SymbolLink::new(placed, [part]));
    footprint.component.component_type = ComponentType::Mechanical;
    let mut board: PcbBoard =
        serde_json::from_value(json!({ "uuid": Uuid::from_u128(0xb0) })).expect("a board");
    board.footprints = vec![footprint];
    let text = SnxPcb::new(board).write_string().expect("encode");
    std::fs::write(dir.path().join("board.snxpcb"), text).expect("write board");
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
}

fn run(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let document = format!("document={}", project_path(app).display());
    let mut all = vec![document.as_str()];
    all.extend_from_slice(operands);
    let args = CommandArgs::parse_operands(&command, &all).expect("operands parse");
    let ran = match app.run_query(&command, &args) {
        Some(ran) => ran,
        None => app.run_operands(&command, &args),
    };
    match ran {
        (CommandOutcome::Deferred { ticket }, task) => app.settle_deferred(ticket, task).0,
        (outcome, task) => {
            crate::task_driver::TaskDriver::new()
                .settle(app, task)
                .expect("the task settles");
            outcome
        }
    }
}

fn answer(app: &mut Signex, id: &str, operands: &[&str]) -> Value {
    match run(app, id, operands) {
        CommandOutcome::Answered(value) => value,
        other => panic!("{id} did not answer: {other:?}"),
    }
}

fn refusal(app: &mut Signex, id: &str, operands: &[&str]) -> String {
    match run(app, id, operands) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("{id} was not refused: {other:?}"),
    }
}

#[test]
fn a_rail_edit_is_one_undo_step_that_dirties_and_a_refused_one_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = bound_app(&dir);
    let path = project_path(&app);
    let on_disk = std::fs::read(&path).ok();
    let set = answer(
        &mut app,
        "project_set_rail",
        &["net=+3V3", "voltage=3.3", "tolerance_percent=5"],
    );
    assert_eq!(
        set,
        json!({"rails": {"+3V3": {"voltage": 3.3, "tolerance_percent": 5}},
               "unreadable": null, "changed": true})
    );
    assert!(app.document_state.is_document_dirty(&path));
    assert_eq!(std::fs::read(&path).ok(), on_disk, "nothing is written");
    let reason = refusal(&mut app, "project_set_rail", &["net=+3V3", "voltage=0"]);
    assert!(reason.contains("not a voltage"), "{reason}");
    let reason = refusal(&mut app, "project_set_rail", &["net=+1V8", "remove=true"]);
    assert!(reason.contains("no rail +1V8"), "{reason}");

    let id = app.document_state.projects[0].id;
    assert!(app.step_project_tab_history(id, true), "one step to undo");
    assert_eq!(app.document_state.projects[0].data.rails_value(), None);
    assert!(
        !app.step_project_tab_history(id, true),
        "the refusals made none"
    );
    assert!(app.step_project_tab_history(id, false));
    let rails = app.document_state.projects[0].data.rails().unwrap();
    assert_eq!(rails["+3V3"].tolerance_percent, Some(5.0));
}

#[test]
fn the_rail_budget_answers_every_rail_from_the_closed_sheets_parts() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = bound_app(&dir);
    write_child_with_rails(&dir);
    let _ = answer(&mut app, "project_set_rail", &["net=+3V3", "voltage=3.3"]);
    let _ = answer(&mut app, "project_set_rail", &["net=+5V", "voltage=5"]);
    let command = AppCommandId::new("query_rail_budget").expect("a catalog id");
    let document = format!("document={}", project_path(&app).display());
    let args = CommandArgs::parse_operands(&command, &[document.as_str()]).expect("operands");
    let (outcome, task) = app.run_query(&command, &args).expect("a query");
    let CommandOutcome::Deferred { ticket } = outcome else {
        panic!("the parts are read off the UI thread: {outcome:?}");
    };
    let CommandOutcome::Answered(value) = app.settle_deferred(ticket, task).0 else {
        panic!("not answered");
    };
    assert_eq!(value["count"], 2, "{value}");
    assert_eq!(value["project"], project_path(&app).display().to_string());
    let three = &value["rails"][0];
    assert_eq!(three["net"], "+3V3");
    assert_eq!(three["voltage"], 3.3);
    assert_eq!(
        three["source"],
        json!({"designator": "U1", "current_a": 1.0})
    );
    assert_eq!(
        three["loads"],
        json!([{"designator": "U2", "current_a": 0.25}])
    );
    assert_eq!(three["total_a"], 0.25);
    assert_eq!(three["headroom_a"], 0.75);
    assert_eq!(three["problems"], json!([]));
    let five = &value["rails"][1];
    assert_eq!(five["net"], "+5V");
    assert_eq!(five["source"]["designator"], "U3");
    assert_eq!(five["loads"][0]["designator"], "U1");
    assert!(
        !app.document_state.projects[0]
            .data
            .rails()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn the_rail_budget_names_a_project_and_says_what_it_could_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = bound_app(&dir);
    let reason = refusal(
        &mut app,
        "project_set_rail",
        &["net=+3V3", "voltage=3.3", "remove=true"],
    );
    assert!(reason.contains("`remove`"), "{reason}");
    let value = answer(&mut app, "query_rail_budget", &[]);
    assert_eq!(value["count"], 0, "no rail listed or named: {value}");
    assert_eq!(value["rails"], json!([]));
}

/// The rail budget counts the active variant as the Variant Manager sets
/// it: a load left out of that variant draws nothing from its rail.
#[test]
fn the_rail_budget_follows_a_fit_set_in_the_projects_variant_settings() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = bound_app(&dir);
    write_child_with_rails(&dir);
    let _ = answer(&mut app, "project_set_rail", &["net=+3V3", "voltage=3.3"]);
    let data = &mut app.document_state.projects[0].data;
    data.variant_definitions = vec!["Lite".into()];
    data.active_variant = Some("Lite".into());
    data.variant_settings.parts.push(VariantPart {
        variant: "Lite".into(),
        designator: "U2".into(),
        fitted: Some(false),
        ..Default::default()
    });
    let value = answer(&mut app, "query_rail_budget", &[]);
    let three = &value["rails"][0];
    assert_eq!(three["net"], "+3V3", "{value}");
    assert_eq!(three["source"]["designator"], "U1");
    let loads = three["loads"].as_array().cloned().unwrap_or_default();
    assert!(
        loads.iter().all(|load| load["designator"] != "U2"),
        "U2 is not fitted in Lite: {value}"
    );
}

/// The words of the refusals, a script may match them.
#[test]
fn a_rail_budget_that_is_refused_says_why_in_these_words() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = bound_app(&dir);
    app.document_state.projects[0].data.schematic_root = None;
    assert_eq!(
        refusal(&mut app, "query_rail_budget", &[]),
        "Rail budget not read: the project has no root sheet"
    );

    (app.document_state.projects[0].data).restore_rails_value(Some(json!("no list")));
    let reason = refusal(&mut app, "query_rail_budget", &[]);
    assert!(
        reason.starts_with("Rail budget not read: the project's rails cannot be read: "),
        "{reason}"
    );
}

/// A board only says which parts the BOM leaves out: without it the budget is
/// worked out from the other parts (Hakan, 2027-01-02), with a warning that
/// names the board and fields a program reads. No rail that a part is on
/// comes out with a headroom or without a problem.
#[test]
fn a_board_that_cannot_be_read_is_a_warning_of_the_rail_budget() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = bound_app(&dir);
    write_child_with_rails(&dir);
    let _ = answer(&mut app, "project_set_rail", &["net=+3V3", "voltage=3.3"]);
    let _ = answer(&mut app, "project_set_rail", &["net=+5V", "voltage=5"]);
    let _ = answer(&mut app, "project_set_rail", &["net=+9V", "voltage=9"]);
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let board = dir.path().join("board.snxpcb").display().to_string();
    for (content, reason) in [(None, "missing"), (Some("no board"), "not_a_board")] {
        if let Some(content) = content {
            std::fs::write(dir.path().join("board.snxpcb"), content).expect("write");
        }

        let value = answer(&mut app, "query_rail_budget", &[]);

        let warnings = value["warnings"].to_string();

        assert!(
            warnings.contains("board.snxpcb could not be read"),
            "{value}"
        );
        assert!(warnings.contains("out of the BOM are counted"), "{value}");
        assert_eq!(value["rails"][0]["loads"][0]["designator"], "U2", "{value}");
        assert_eq!(value["incomplete"], true, "{value}");
        assert_eq!(
            value["unread_boards"],
            json!([{"path": board, "reason": reason}])
        );
        for rail in &value["rails"].as_array().expect("rails")[..2] {
            assert_eq!(rail["incomplete"], true, "{rail}");
            assert_eq!(rail["headroom_a"], Value::Null, "{rail}");
            assert_ne!(rail["problems"], json!([]), "{rail}");
        }
        let untouched = &value["rails"][2];
        assert_eq!(untouched["net"], "+9V", "{value}");
        assert_eq!(untouched["incomplete"], false, "no part is on it");
        assert_eq!(untouched["uncertain"], json!([]));
    }
}

/// With the board read, open or closed, the answer is complete and says so.
#[test]
fn a_rail_budget_with_its_board_read_is_complete() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = bound_app(&dir);
    write_child_with_rails(&dir);
    let _ = answer(&mut app, "project_set_rail", &["net=+3V3", "voltage=3.3"]);
    let without_board = answer(&mut app, "query_rail_budget", &[]);
    write_board_without(&mut app, &dir, "U3");
    let with_board = answer(&mut app, "query_rail_budget", &[]);

    for value in [without_board, with_board] {
        assert_eq!(value["incomplete"], false, "{value}");
        assert_eq!(value["unread_boards"], json!([]), "{value}");
        let three = &value["rails"][0];
        assert_eq!(three["incomplete"], false, "{value}");
        assert_eq!(three["uncertain"], json!([]), "{value}");
        assert_eq!(three["headroom_a"], 0.75, "{value}");
    }
}

/// The closed board marks U2 as no part of the BOM, so it draws nothing.
#[test]
fn a_part_the_closed_board_leaves_out_of_the_bom_draws_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = bound_app(&dir);
    write_child_with_rails(&dir);
    let with_u2 = answer(&mut app, "query_rail_budget", &[]);
    assert_eq!(with_u2["rails"][0]["total_a"], 0.25, "{with_u2}");

    write_board_without(&mut app, &dir, "U2");
    let value = answer(&mut app, "query_rail_budget", &[]);

    assert!(!value["warnings"].to_string().contains("board"), "{value}");
    assert_eq!(value["rails"][0]["total_a"], 0.0, "{value}");
}
