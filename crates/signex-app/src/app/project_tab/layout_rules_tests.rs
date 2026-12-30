//! #3666: the layout rule commands. `get_schematic_layout_rules` answers the
//! block; `set_net_drawing_policy`, `set_sheet_rule`, `add_sheet_keepout` and
//! `remove_sheet_keepout` edit it as one step of the project's rule history,
//! mark the project dirty and write nothing; `dry_run` answers the same and
//! changes nothing; every refusal is a catalog message.

use std::path::PathBuf;

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_types::format::SnxSchematic;
use signex_types::net_class::NetClass;
use signex_types::project::LayoutRules;
use signex_types::schematic::Symbol;
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::project_name_tests::{child, project_app};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::keymap::AppCommandId;

pub(super) fn project_path(app: &Signex) -> PathBuf {
    app.document_state.projects[0].path.clone()
}

fn part(reference: &str) -> Symbol {
    Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:U".into(),
        reference: reference.into(),
        value: reference.into(),
        unit: 1,
        ..Symbol::default()
    }
}

/// The project of `project_app` with parts U1, U2 and U3 on its closed
/// child sheet. Its nets include `X` (a global label on the open top sheet).
pub(super) fn layout_app(dir: &tempfile::TempDir) -> Signex {
    let app = project_app(dir);
    let mut sheet = child();
    for reference in ["U1", "U2", "U3"] {
        sheet.symbols.push(part(reference));
    }
    let text = SnxSchematic::new(sheet).write_string().expect("encode");
    std::fs::write(dir.path().join("child.snxsch"), text).expect("write sheet");
    app
}

pub(super) fn run(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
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

pub(super) fn answer(app: &mut Signex, id: &str, operands: &[&str]) -> Value {
    match run(app, id, operands) {
        CommandOutcome::Answered(value) => value,
        other => panic!("{id} did not answer: {other:?}"),
    }
}

pub(super) fn refusal(app: &mut Signex, id: &str, operands: &[&str]) -> String {
    match run(app, id, operands) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("{id} was not refused: {other:?}"),
    }
}

/// `answer` without its `dry_run` flag, to compare a dry run with the edit.
pub(super) fn without_dry_run(mut answer: Value) -> Value {
    if let Value::Object(map) = &mut answer {
        map.remove("dry_run");
    }
    answer
}

fn stored_layout(app: &Signex) -> Option<LayoutRules> {
    let data = &app.document_state.projects[0].data;
    data.rules.as_ref().and_then(|rules| rules.layout.clone())
}

fn give_class(app: &mut Signex, name: &str) {
    app.document_state.projects[0]
        .data
        .net_classes
        .push(NetClass {
            name: name.into(),
            ..NetClass::default()
        });
}

#[test]
fn an_empty_project_answers_an_empty_layout_block() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = layout_app(&dir);
    assert_eq!(
        answer(&mut app, "get_schematic_layout_rules", &[]),
        json!({
            "net_policies": {"default": "none", "classes": {}, "nets": {}},
            "sheet": [],
            "modules": [],
            "unreadable": {"rules": false, "modules": false},
        })
    );
    assert_eq!(
        answer(&mut app, "list_modules", &[]),
        json!({"modules": [], "unreadable": false})
    );
}

#[test]
fn net_drawing_policies_are_set_per_net_class_and_default_and_none_removes_a_row() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = layout_app(&dir);
    give_class(&mut app, "Power");
    let set = answer(
        &mut app,
        "set_net_drawing_policy",
        &["target=default", "policy=label"],
    );
    assert_eq!(
        set,
        json!({"changed": true, "dry_run": false,
               "net_policies": {"default": "label", "classes": {}, "nets": {}},
               "not_found_in_open_sheets": []})
    );
    let _ = answer(
        &mut app,
        "set_net_drawing_policy",
        &["target=class:Power", "policy=power"],
    );
    let net = answer(
        &mut app,
        "set_net_drawing_policy",
        &["target=net:X", "policy=direct"],
    );
    assert_eq!(
        net["net_policies"],
        json!({"default": "label", "classes": {"Power": "power"}, "nets": {"X": "direct"}})
    );
    assert_eq!(
        net["not_found_in_open_sheets"],
        json!([]),
        "X is a label of the open top sheet"
    );
    let got = answer(&mut app, "get_schematic_layout_rules", &[]);
    assert_eq!(got["net_policies"], net["net_policies"]);
    let removed = answer(
        &mut app,
        "set_net_drawing_policy",
        &["target=net:X", "policy=none"],
    );
    assert_eq!(removed["changed"], true);
    assert_eq!(removed["net_policies"]["nets"], json!({}));
    let again = answer(
        &mut app,
        "set_net_drawing_policy",
        &["target=net:X", "policy=none"],
    );
    assert_eq!(again["changed"], false, "no row to remove: {again}");
    let rules = stored_layout(&app).expect("stored");
    assert_eq!(
        rules.policy_for("X", Some("Power")),
        rules.net_policies.classes["Power"]
    );
}

#[test]
fn a_policy_edit_refuses_a_bad_target_or_policy() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = layout_app(&dir);
    let why = refusal(
        &mut app,
        "set_net_drawing_policy",
        &["target=bus:X", "policy=label"],
    );
    assert!(why.contains("`target`") && why.contains("bus:X"), "{why}");
    let why = refusal(
        &mut app,
        "set_net_drawing_policy",
        &["target=net:X", "policy=wire"],
    );
    assert!(why.contains("`policy`") && why.contains("wire"), "{why}");
    assert_eq!(stored_layout(&app), None, "a refusal changes nothing");
    assert!(app.document_state.projects[0].data.rules.is_none());
}

/// A net or a class not found in memory (the open sheets, the project's
/// classes, a cached project index) is set all the same, with a note; the
/// dry run gives the same note. ERC flags a stale row.
#[test]
fn a_policy_for_a_name_not_in_the_open_sheets_is_set_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = layout_app(&dir);
    let operands = ["target=net:NOPE", "policy=label"];
    let mut dry_operands = operands.to_vec();
    dry_operands.push("dry_run=true");
    let dry = answer(&mut app, "set_net_drawing_policy", &dry_operands);
    assert_eq!(dry["not_found_in_open_sheets"], json!(["NOPE"]));
    assert_eq!(stored_layout(&app), None, "a dry run stores nothing");
    let set = answer(&mut app, "set_net_drawing_policy", &operands);
    assert_eq!(without_dry_run(dry), without_dry_run(set.clone()));
    assert_eq!(set["net_policies"]["nets"], json!({"NOPE": "label"}));
    let class = answer(
        &mut app,
        "set_net_drawing_policy",
        &["target=class:Nope", "policy=power"],
    );
    assert_eq!(class["not_found_in_open_sheets"], json!(["Nope"]));
    assert_eq!(class["net_policies"]["classes"], json!({"Nope": "power"}));
}

#[test]
fn a_dry_run_answers_the_edit_and_changes_nothing_and_the_edit_is_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = layout_app(&dir);
    let path = project_path(&app);
    let on_disk = std::fs::read(&path).ok();
    let operands = ["target=net:X", "policy=port"];
    let dry = answer(
        &mut app,
        "set_net_drawing_policy",
        &["target=net:X", "policy=port", "dry_run=true"],
    );
    assert_eq!(dry["dry_run"], true);
    assert!(app.document_state.projects[0].data.rules.is_none());
    assert!(!app.document_state.is_document_dirty(&path));
    let applied = answer(&mut app, "set_net_drawing_policy", &operands);
    assert_eq!(without_dry_run(dry), without_dry_run(applied));
    assert!(app.document_state.is_document_dirty(&path));
    assert_eq!(std::fs::read(&path).ok(), on_disk, "nothing is written");
    let id = app.document_state.projects[0].id;
    assert!(app.step_rules_of(id, true), "one step to undo");
    assert_eq!(stored_layout(&app), None);
    assert!(app.document_state.projects[0].data.rules.is_none());
    assert!(!app.step_rules_of(id, true), "the dry run made none");
    assert!(app.step_rules_of(id, false));
    let rules = stored_layout(&app).expect("redone");
    assert_eq!(
        rules.policy_for("X", None),
        signex_types::project::NetPolicy::Port
    );
}

#[test]
fn a_sheet_rule_spacing_is_set_cleared_and_checked() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = layout_app(&dir);
    let set = answer(
        &mut app,
        "set_sheet_rule",
        &["applies=size:A4", "min_spacing=2.54"],
    );
    assert_eq!(
        set,
        json!({"changed": true, "dry_run": false, "sheet": [
            {"applies": "size:A4", "min_spacing_mm": 2.54, "keepouts": []}
        ]})
    );
    let why = refusal(
        &mut app,
        "set_sheet_rule",
        &["applies=page:A4", "min_spacing=1"],
    );
    assert!(
        why.contains("`applies`") && why.contains("page:A4"),
        "{why}"
    );
    let why = refusal(
        &mut app,
        "set_sheet_rule",
        &["applies=other", "min_spacing=wide"],
    );
    assert!(why.contains("`min_spacing` is not a number: wide"), "{why}");
    let why = refusal(
        &mut app,
        "set_sheet_rule",
        &["applies=other", "min_spacing=0"],
    );
    assert!(
        why.contains("`min_spacing` must be a number above 0"),
        "{why}"
    );
    let cleared = answer(
        &mut app,
        "set_sheet_rule",
        &["applies=size:A4", "min_spacing=none"],
    );
    assert_eq!(cleared["sheet"], json!([]), "an empty rule is dropped");
}

#[test]
fn keepouts_are_added_and_removed_by_name_and_a_bad_one_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = layout_app(&dir);
    let keepout = [
        "applies=template:frame_a3",
        "name=logo",
        "x=10",
        "y=5",
        "w=40",
        "h=20",
    ];
    let mut dry_operands = keepout.to_vec();
    dry_operands.push("dry_run=true");
    let dry = answer(&mut app, "add_sheet_keepout", &dry_operands);
    assert_eq!(stored_layout(&app), None, "a dry run stores nothing");
    let added = answer(&mut app, "add_sheet_keepout", &keepout);
    assert_eq!(without_dry_run(dry), without_dry_run(added.clone()));
    assert_eq!(
        added["sheet"],
        json!([{"applies": "template:frame_a3", "min_spacing_mm": null, "keepouts": [
            {"name": "logo", "x": 10.0, "y": 5.0, "w": 40.0, "h": 20.0}
        ]}])
    );
    let why = refusal(&mut app, "add_sheet_keepout", &keepout);
    assert!(why.contains("already has a keepout named logo"), "{why}");
    let bad = ["applies=other", "name=corner", "x=0", "y=0", "w=0", "h=5"];
    let why = refusal(&mut app, "add_sheet_keepout", &bad);
    assert!(why.contains("`w` must be a number above 0"), "{why}");
    let bad = ["applies=other", "name=corner", "x=inf", "y=0", "w=1", "h=5"];
    let why = refusal(&mut app, "add_sheet_keepout", &bad);
    assert!(why.contains("`x` must be a finite number"), "{why}");
    let why = refusal(
        &mut app,
        "remove_sheet_keepout",
        &["applies=template:frame_a3", "name=title"],
    );
    assert!(why.contains("has no keepout named title"), "{why}");
    let id = app.document_state.projects[0].id;
    let removed = answer(
        &mut app,
        "remove_sheet_keepout",
        &["applies=template:frame_a3", "name=logo"],
    );
    assert_eq!(removed["sheet"], json!([]));
    assert!(app.step_rules_of(id, true), "the remove is one step");
    assert_eq!(
        stored_layout(&app).expect("back").sheet[0].keepouts.len(),
        1
    );
}

/// #4142: `resize_sheet_keepout` places a keepout anew as a grip drop does,
/// one step of the project's rule history; a dry run changes nothing; a
/// keepout its rule does not hold is refused.
#[test]
fn a_keepout_is_resized_in_one_step_and_an_unknown_one_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = layout_app(&dir);
    let base = [
        "applies=size:A4",
        "name=logo",
        "x=10",
        "y=5",
        "w=40",
        "h=20",
    ];
    let _ = answer(&mut app, "add_sheet_keepout", &base);
    let before = stored_layout(&app);
    let resize = [
        "applies=size:A4",
        "name=logo",
        "x=12",
        "y=6",
        "w=30",
        "h=25",
    ];
    let mut dry_operands = resize.to_vec();
    dry_operands.push("dry_run=true");
    let dry = answer(&mut app, "resize_sheet_keepout", &dry_operands);
    assert_eq!(stored_layout(&app), before, "a dry run changes nothing");
    let resized = answer(&mut app, "resize_sheet_keepout", &resize);
    assert_eq!(without_dry_run(dry), without_dry_run(resized.clone()));
    assert_eq!(resized["changed"], json!(true));
    assert_eq!(
        resized["sheet"],
        json!([{"applies": "size:A4", "min_spacing_mm": null, "keepouts": [
            {"name": "logo", "x": 12.0, "y": 6.0, "w": 30.0, "h": 25.0}
        ]}])
    );
    let id = app.document_state.projects[0].id;
    assert!(app.step_rules_of(id, true), "the resize is one step");
    assert_eq!(stored_layout(&app), before, "one undo puts it back");

    let unknown = ["applies=size:A4", "name=title", "x=0", "y=0", "w=1", "h=1"];
    let why = refusal(&mut app, "resize_sheet_keepout", &unknown);
    assert!(why.contains("has no keepout named title"), "{why}");
    let other_rule = ["applies=other", "name=logo", "x=0", "y=0", "w=1", "h=1"];
    let why = refusal(&mut app, "resize_sheet_keepout", &other_rule);
    assert!(why.contains("has no keepout named logo"), "{why}");
    assert_eq!(stored_layout(&app), before, "a refusal changes nothing");
}

/// The first rule edit of a project that stores no rules stores this
/// machine's with it, in one step. The project is named by one of its sheets
/// as well, and a sheet that takes no edit does not bar it.
#[test]
fn a_sheet_rule_set_through_a_read_only_sheet_stores_the_machines_rules_too() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = layout_app(&dir);
    let sheet = app.document_state.active_path.clone().expect("a sheet");
    let mut newer = app.document_state.engines[&sheet].document().clone();
    newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
    let engine = signex_engine::Engine::new(newer).expect("engine");
    app.document_state.engines.insert(sheet.clone(), engine);
    let mut expected = app.document_state.seeded_project_rules();

    let command = AppCommandId::new("set_sheet_rule").expect("a catalog id");
    let document = format!("document={}", sheet.display());
    let operands = [document.as_str(), "applies=size:A4", "min_spacing=2.54"];
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    let (outcome, _) = app.run_operands(&command, &args);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );

    expected.layout = stored_layout(&app);
    assert!(expected.layout.is_some());
    assert_eq!(app.document_state.projects[0].data.rules, Some(expected));
    let id = app.document_state.projects[0].id;
    assert!(app.step_rules_of(id, true), "one step to undo");
    assert!(app.document_state.projects[0].data.rules.is_none());
}

/// #2182: a sheet rule length typed with a comma is refused with the
/// reason, `1,000` too, and the same length with `.` is set.
#[test]
fn a_comma_in_a_sheet_rule_length_is_refused_with_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = layout_app(&dir);
    for typed in ["1,27", "1,000"] {
        let spacing = format!("min_spacing={typed}");
        let why = refusal(
            &mut app,
            "set_sheet_rule",
            &["applies=size:A4", spacing.as_str()],
        );
        let want =
            format!("operand `min_spacing` got `{typed}`: Use '.' as the decimal separator.");
        assert!(why.contains(&want), "{why}");
    }
    let set = answer(
        &mut app,
        "set_sheet_rule",
        &["applies=size:A4", "min_spacing=1.27"],
    );
    assert_eq!(set["sheet"][0]["min_spacing_mm"], json!(1.27));
}
