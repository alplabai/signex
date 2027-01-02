//! #1313: `query_power_tree` answers the project's power tree off the UI
//! thread from a closed sheet's part parameters: each rail with its source,
//! loads, total, limit and budget level, the converters, the roots and the
//! budget per sheet. A variant leaves out the parts it does not fit; a
//! variant the project does not have is refused; nothing is changed.

use std::path::PathBuf;

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_types::format::SnxSchematic;
use signex_types::project::RailEdit;
use signex_types::schematic::Symbol;
use uuid::Uuid;

use crate::app::Signex;
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::command::project_name_tests::{child, project_app};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::keymap::AppCommandId;

const CHILD_ID: Uuid = Uuid::from_u128(0xc41d);

/// [`project_app`] with its folder bound, as an open leaves it.
fn bound_app(dir: &tempfile::TempDir) -> Signex {
    let mut app = project_app(dir);
    bound_project(&mut app, dir.path());
    app
}

fn project_path(app: &Signex) -> PathBuf {
    app.document_state.projects[0].path.clone()
}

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

/// The closed child sheet: J1 supplies VIN_12V (1.5 A), U1 draws 250 mA
/// from it and supplies +3V3 (3 A), U2 draws 640 mA from +3V3 and is not
/// fitted in Lite.
pub(crate) fn write_child_with_rails(dir: &tempfile::TempDir) {
    let mut sheet = child();
    sheet.uuid = CHILD_ID;
    sheet
        .symbols
        .push(part("J1", &[("Rail Supply VIN_12V", "1.5A")]));
    sheet.symbols.push(part(
        "U1",
        &[("Rail Load VIN_12V", "250mA"), ("Rail Supply +3V3", "3A")],
    ));
    sheet.symbols.push(part(
        "U2",
        &[("Rail Load +3V3", "640mA"), ("DNP@Lite", "yes")],
    ));
    let text = SnxSchematic::new(sheet).write_string().expect("encode");
    std::fs::write(dir.path().join("child.snxsch"), text).expect("write sheet");
}

fn run(app: &mut Signex, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new("query_power_tree").expect("a catalog id");
    let document = format!("document={}", project_path(app).display());
    let mut all = vec![document.as_str()];
    all.extend_from_slice(operands);
    let args = CommandArgs::parse_operands(&command, &all).expect("operands parse");
    match app.run_query(&command, &args).expect("a query") {
        (CommandOutcome::Deferred { ticket }, task) => app.settle_deferred(ticket, task).0,
        (outcome, _) => outcome,
    }
}

fn answer(app: &mut Signex, operands: &[&str]) -> Value {
    match run(app, operands) {
        CommandOutcome::Answered(value) => value,
        other => panic!("query_power_tree did not answer: {other:?}"),
    }
}

fn rail<'a>(answer: &'a Value, net: &str) -> &'a Value {
    answer["rails"]
        .as_array()
        .expect("rails")
        .iter()
        .find(|rail| rail["net"] == net)
        .unwrap_or_else(|| panic!("no rail {net}: {answer}"))
}

fn refusal(app: &mut Signex, operands: &[&str]) -> String {
    match run(app, operands) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("query_power_tree was not refused: {other:?}"),
    }
}

fn close(value: &Value, expected: f64) -> bool {
    value.as_f64().is_some_and(|v| (v - expected).abs() < 1e-9)
}

#[test]
fn the_power_tree_is_answered_from_a_closed_sheet_and_nothing_changes() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = bound_app(&dir);
    write_child_with_rails(&dir);
    let path = project_path(&app);
    let on_disk = std::fs::read(&path).ok();
    let tree = answer(&mut app, &[]);

    // The child's VCC port is a rail of its own with nothing on it.
    let roots = tree["roots"].as_array().expect("roots");
    assert!(roots.contains(&json!("VIN_12V")), "{tree}");
    assert!(!roots.contains(&json!("+3V3")), "U1 feeds +3V3: {tree}");
    assert_eq!(tree["variant"], Value::Null);
    let out = rail(&tree, "+3V3");
    assert_eq!(out["voltage"], json!(3.3));
    assert_eq!(out["voltage_from"], "net_name");
    assert_eq!(out["sources"][0]["part"]["designator"], "U1");
    assert_eq!(out["sources"][0]["converter"], true);
    assert_eq!(out["sources"][0]["part"]["sheet"], CHILD_ID.to_string());
    assert_eq!(out["loads"][0]["part"]["designator"], "U2");
    assert_eq!(out["loads"][0]["current_from"], "parameter");
    assert!(close(&out["total_a"], 0.64), "{out}");
    assert!(close(&out["headroom_a"], 2.36), "{out}");
    assert_eq!(out["limit_a"], json!(3.0));
    assert_eq!(out["level"], "fine");
    assert_eq!(out["fed_from"], json!(["VIN_12V"]));
    assert_eq!(out["problems"], json!([]));

    let input = rail(&tree, "VIN_12V");
    assert_eq!(input["sources"][0]["part"]["designator"], "J1");
    assert_eq!(input["loads"][0]["part"]["designator"], "U1");
    assert!(close(&input["total_a"], 0.25), "{input}");
    assert_eq!(input["level"], "fine");

    let converter = &tree["converters"][0];
    assert_eq!(converter["part"]["designator"], "U1");
    assert_eq!(converter["inputs"], json!(["VIN_12V"]));
    assert_eq!(converter["outputs"], json!(["+3V3"]));
    assert_eq!(converter["efficiency"], Value::Null, "no Efficiency given");

    let sheets = tree["sheet_budgets"].as_array().expect("sheet_budgets");
    assert_eq!(sheets.len(), 1, "{tree}");
    assert_eq!(sheets[0]["sheet"], CHILD_ID.to_string());
    assert_eq!(sheets[0]["sheet_path"], "child.snxsch");
    let draws: Vec<&str> = sheets[0]["draws"]
        .as_array()
        .unwrap()
        .iter()
        .map(|draw| draw["net"].as_str().unwrap())
        .collect();
    assert_eq!(draws, ["+3V3", "VIN_12V"]);

    assert!(!app.document_state.is_document_dirty(&path));
    assert_eq!(std::fs::read(&path).ok(), on_disk, "nothing is written");
}

#[test]
fn a_variant_leaves_out_what_it_does_not_fit_and_an_unknown_one_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = bound_app(&dir);
    write_child_with_rails(&dir);
    app.document_state.projects[0]
        .data
        .variant_definitions
        .push("Lite".into());

    let lite = answer(&mut app, &["variant=Lite"]);
    assert_eq!(lite["variant"], "Lite");
    let out = rail(&lite, "+3V3");
    assert_eq!(out["loads"], json!([]), "U2 is not fitted in Lite: {out}");
    assert!(close(&out["total_a"], 0.0));

    let base = answer(&mut app, &["variant=Base"]);
    assert_eq!(base["variant"], Value::Null);
    assert_eq!(rail(&base, "+3V3")["loads"][0]["part"]["designator"], "U2");

    let refused = match run(&mut app, &["variant=Full"]) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    };
    assert!(refused.contains("no variant `Full`"), "{refused}");
}

/// The `query_rail_budget` answer of the open project.
fn rail_budget(app: &mut Signex) -> Value {
    let command = AppCommandId::new("query_rail_budget").expect("a catalog id");
    let document = format!("document={}", project_path(app).display());
    let args = CommandArgs::parse_operands(&command, &[document.as_str()]).expect("operands");
    let (outcome, task) = app.run_query(&command, &args).expect("a query");
    let CommandOutcome::Deferred { ticket } = outcome else {
        panic!("the parts are read off the UI thread: {outcome:?}");
    };
    match app.settle_deferred(ticket, task).0 {
        CommandOutcome::Answered(value) => value,
        other => panic!("query_rail_budget did not answer: {other:?}"),
    }
}

#[test]
fn a_listed_voltage_beats_the_net_name_in_the_power_tree_and_the_budget() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = bound_app(&dir);
    write_child_with_rails(&dir);
    let edit = RailEdit {
        voltage: Some("3.0".into()),
        tolerance_percent: Some("2".into()),
        ..RailEdit::default()
    };
    app.document_state.projects[0]
        .data
        .set_rail("+3V3", &edit)
        .expect("the rail is listed");

    let tree = answer(&mut app, &[]);
    let listed = rail(&tree, "+3V3");
    assert_eq!(listed["voltage"], json!(3.0), "the name says 3.3: {listed}");
    assert_eq!(listed["voltage_from"], "project");

    let budget = rail_budget(&mut app);
    let listed = budget["rails"]
        .as_array()
        .and_then(|rails| rails.iter().find(|rail| rail["net"] == "+3V3"))
        .unwrap_or_else(|| panic!("no rail +3V3: {budget}"));
    assert_eq!(listed["voltage"], json!(3.0), "{listed}");
    assert_eq!(listed["tolerance_percent"], json!(2.0), "{listed}");
}

#[test]
fn a_rail_the_list_leaves_out_still_takes_the_voltage_its_name_spells() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = bound_app(&dir);
    write_child_with_rails(&dir);
    let edit = RailEdit {
        voltage: Some("3.0".into()),
        ..RailEdit::default()
    };
    app.document_state.projects[0]
        .data
        .set_rail("+3V3", &edit)
        .expect("the rail is listed");

    let tree = answer(&mut app, &[]);
    let unlisted = rail(&tree, "VIN_12V");
    assert_eq!(unlisted["voltage"], json!(12.0), "{unlisted}");
    assert_eq!(unlisted["voltage_from"], "net_name");
}

/// #3052: the tree and the budget read the rail's listed current limit, and
/// without one the source part's `Rail Supply` parameter (3 A here).
#[test]
fn a_listed_current_limit_beats_the_rail_supply_parameter_in_the_tree_and_the_budget() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = bound_app(&dir);
    write_child_with_rails(&dir);
    let budget_of = |budget: &Value| {
        budget["rails"]
            .as_array()
            .and_then(|rails| rails.iter().find(|rail| rail["net"] == "+3V3"))
            .unwrap_or_else(|| panic!("no rail +3V3: {budget}"))
            .clone()
    };
    let list = |app: &mut Signex, limit: Option<&str>| {
        let edit = RailEdit {
            voltage: Some("3.3".into()),
            current_limit_a: limit.map(str::to_string),
            ..RailEdit::default()
        };
        app.document_state.projects[0]
            .data
            .set_rail("+3V3", &edit)
            .expect("the rail is listed");
    };

    list(&mut app, None);
    let tree = answer(&mut app, &[]);
    let by_parameter = rail(&tree, "+3V3");
    assert!(close(&by_parameter["limit_a"], 3.0), "{by_parameter}");
    assert_eq!(by_parameter["limit_from"], "parameter");
    let budget = budget_of(&rail_budget(&mut app));
    assert!(close(&budget["supply_a"], 3.0), "{budget}");

    list(&mut app, Some("1.5"));
    let tree = answer(&mut app, &[]);
    let by_list = rail(&tree, "+3V3");
    assert!(close(&by_list["limit_a"], 1.5), "{by_list}");
    assert_eq!(by_list["limit_from"], "project");
    let budget = budget_of(&rail_budget(&mut app));
    assert!(close(&budget["supply_a"], 1.5), "{budget}");
    assert!(close(&budget["current_limit_a"], 1.5), "{budget}");
}

/// The words of the refusals, a script may match them.
#[test]
fn a_power_tree_that_is_refused_says_why_in_these_words() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = bound_app(&dir);
    assert_eq!(
        refusal(&mut app, &["variant=Full"]),
        "`query_power_tree`: the project has no variant `Full`"
    );

    app.document_state.projects[0].data.schematic_root = None;
    assert_eq!(
        refusal(&mut app, &[]),
        "The power tree could not be read: the project has no root sheet"
    );
}

/// The project's list cannot be read: the tree is still answered.
#[test]
fn a_rail_list_that_cannot_be_read_is_a_warning_of_the_power_tree() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = bound_app(&dir);
    write_child_with_rails(&dir);
    app.document_state.projects[0]
        .data
        .restore_rails_value(Some(json!("no list")));

    let tree = answer(&mut app, &[]);

    let warnings = tree["warnings"].to_string();
    assert!(warnings.contains("rails cannot be read"), "{tree}");
    assert_eq!(rail(&tree, "+3V3")["voltage_from"], "net_name");
}
