//! #3666: the module commands. `list_modules` answers the project's modules;
//! `create_module`, `rename_module`, `set_module_core`,
//! `add_module_members`, `remove_module_members` and `delete_module` edit
//! them as one step of the project's General history, mark it dirty and
//! write nothing. A part belongs to one module: adding it elsewhere moves
//! it, and the answer says from where. Parts are looked up in memory only
//! (the open sheets, a cached project index); one not found there is taken
//! with a note, and no sheet file is read.

use serde_json::json;
use signex_i18n::RenderTranslatable;

use super::layout_rules_tests::{answer, layout_app, project_path, refusal, without_dry_run};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::keymap::AppCommandId;

fn modules(app: &Signex) -> Vec<signex_types::project::Module> {
    let data = &app.document_state.projects[0].data;
    data.layout
        .as_ref()
        .map(|l| l.modules.clone())
        .unwrap_or_default()
}

#[test]
fn a_module_is_created_with_an_id_from_its_title_and_listed() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = layout_app(&dir);
    let created = answer(
        &mut app,
        "create_module",
        &["title=Power supply", "members=U1, U2", "core=U1"],
    );
    let module = json!({"id": "power_supply", "title": "Power supply", "core": "U1",
                        "members": ["U1", "U2"]});
    assert_eq!(
        created,
        json!({"changed": true, "dry_run": false, "module": module, "moved": [],
               "modules": [module], "not_found_in_open_sheets": ["U1", "U2"]})
    );
    assert_eq!(
        answer(&mut app, "list_modules", &[]),
        json!({"modules": [module], "unreadable": false})
    );
    let got = answer(&mut app, "get_schematic_layout_rules", &[]);
    assert_eq!(got["modules"], json!([module]));
    let renamed = answer(
        &mut app,
        "rename_module",
        &["id=power_supply", "title=Supply"],
    );
    assert_eq!(renamed["module"]["id"], "power_supply", "the id stays");
    assert_eq!(renamed["module"]["title"], "Supply");
}

#[test]
fn a_part_added_to_another_module_moves_and_the_answer_says_from_where() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = layout_app(&dir);
    let _ = answer(
        &mut app,
        "create_module",
        &["title=Power supply", "members=U1,U2", "core=U1"],
    );
    let second = answer(
        &mut app,
        "create_module",
        &["title=Power supply", "members=U2,U3"],
    );
    assert_eq!(second["module"]["id"], "power_supply_2");
    assert_eq!(
        second["moved"],
        json!([{"part": "U2", "from": "power_supply", "was_core": false}])
    );
    let added = answer(
        &mut app,
        "add_module_members",
        &["id=power_supply_2", "members=U1"],
    );
    assert_eq!(
        added["moved"],
        json!([{"part": "U1", "from": "power_supply", "was_core": true}])
    );
    let left = modules(&app);
    assert_eq!(left[0].members, Vec::<String>::new());
    assert_eq!(left[0].core, None, "the core that moved is cleared");
    assert_eq!(left[1].members, ["U2", "U3", "U1"]);
}

#[test]
fn module_edits_refuse_unknown_modules_and_members_and_a_core_outside() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = layout_app(&dir);
    let why = refusal(
        &mut app,
        "create_module",
        &["title=IO", "members=U1", "core=U2"],
    );
    assert!(why.contains("U2 is not a member of module io"), "{why}");
    let why = refusal(&mut app, "create_module", &["title=IO", "members= , "]);
    assert!(why.contains("`members` names no part"), "{why}");
    let why = refusal(&mut app, "rename_module", &["id=nope", "title=X"]);
    assert!(why.contains("has no module nope"), "{why}");
    let _ = answer(&mut app, "create_module", &["title=IO", "members=U1"]);
    let why = refusal(&mut app, "set_module_core", &["id=io", "core=U3"]);
    assert!(why.contains("U3 is not a member of module io"), "{why}");
    let why = refusal(&mut app, "remove_module_members", &["id=io", "members=U2"]);
    assert!(why.contains("U2 is not a member of module io"), "{why}");
    let why = refusal(&mut app, "delete_module", &["id=psu"]);
    assert!(why.contains("has no module psu"), "{why}");
    assert_eq!(modules(&app).len(), 1, "the refusals changed nothing");
}

#[test]
fn a_dry_run_answers_the_edit_and_changes_nothing_and_each_edit_is_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = layout_app(&dir);
    let path = project_path(&app);
    let on_disk = std::fs::read(&path).ok();
    let operands = ["title=IO", "members=U1,U2", "core=U2"];
    let mut dry_operands = operands.to_vec();
    dry_operands.push("dry_run=true");
    let dry = answer(&mut app, "create_module", &dry_operands);
    assert_eq!(dry["dry_run"], true);
    assert!(modules(&app).is_empty());
    assert!(!app.document_state.is_document_dirty(&path));
    let applied = answer(&mut app, "create_module", &operands);
    assert_eq!(without_dry_run(dry), without_dry_run(applied));
    assert!(app.document_state.is_document_dirty(&path));
    let core = answer(&mut app, "set_module_core", &["id=io", "core=none"]);
    assert_eq!(core["module"]["core"], json!(null));
    assert_eq!(std::fs::read(&path).ok(), on_disk, "nothing is written");
    let id = app.document_state.projects[0].id;
    assert!(app.step_project_tab_history(id, true), "the core edit");
    assert_eq!(modules(&app)[0].core.as_deref(), Some("U2"));
    assert!(app.step_project_tab_history(id, true), "the create");
    assert_eq!(app.document_state.projects[0].data.layout, None);
    assert!(
        !app.step_project_tab_history(id, true),
        "the dry run made no step"
    );
    assert!(app.step_project_tab_history(id, false), "redo the create");
    let dry_delete = answer(&mut app, "delete_module", &["id=io", "dry_run=true"]);
    assert_eq!(dry_delete["module"]["id"], "io");
    assert_eq!(dry_delete["modules"], json!([]));
    assert_eq!(modules(&app).len(), 1, "a dry delete keeps the module");
}

#[test]
fn removing_members_and_deleting_answer_the_module_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = layout_app(&dir);
    let _ = answer(
        &mut app,
        "create_module",
        &["title=IO", "members=U1,U2,U3", "core=U1"],
    );
    let removed = answer(
        &mut app,
        "remove_module_members",
        &["id=io", "members=U1,U3"],
    );
    assert_eq!(
        removed["module"],
        json!({"id": "io", "title": "IO", "core": null, "members": ["U2"]})
    );
    let deleted = answer(&mut app, "delete_module", &["id=io"]);
    assert_eq!(deleted["module"]["members"], json!(["U2"]));
    assert_eq!(deleted["modules"], json!([]));
    assert_eq!(
        app.document_state.projects[0].data.layout, None,
        "no module left: the project saves without a layout key"
    );
}

/// The project is named by one of its sheets as well: the edit is the
/// project's, and a sheet that takes no edit does not bar it.
#[test]
fn a_module_is_deleted_through_a_read_only_sheet_of_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = layout_app(&dir);
    let _ = answer(&mut app, "create_module", &["title=IO", "members=U1"]);
    let sheet = app.document_state.active_path.clone().expect("a sheet");
    let mut newer = app.document_state.engines[&sheet].document().clone();
    newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
    let engine = signex_engine::Engine::new(newer).expect("engine");
    app.document_state.engines.insert(sheet.clone(), engine);
    let mut delete = |module: &str| {
        let command = AppCommandId::new("delete_module").expect("a catalog id");
        let document = format!("document={}", sheet.display());
        let args = CommandArgs::parse_operands(&command, &[document.as_str(), module])
            .expect("operands parse");
        app.run_operands(&command, &args).0
    };

    let CommandOutcome::Disabled { reason } = delete("id=psu") else {
        panic!("an unknown module is refused");
    };
    let why = reason.render_en_us();
    assert!(why.contains("has no module psu"), "{why}");
    let deleted = delete("id=io");
    assert!(
        matches!(deleted, CommandOutcome::Answered(_)),
        "{deleted:?}"
    );
    assert!(modules(&app).is_empty());
}

/// A part not in the open sheets is taken with a note, in the dry run too,
/// and the command reads no sheet file: the closed child is gone from disk
/// and the edit still answers.
#[test]
fn a_part_not_in_the_open_sheets_is_taken_with_a_note_and_no_file_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = layout_app(&dir);
    std::fs::remove_file(dir.path().join("child.snxsch")).expect("remove the closed sheet");
    let dry = answer(
        &mut app,
        "create_module",
        &["title=IO", "members=U1,U9", "dry_run=true"],
    );
    assert_eq!(dry["not_found_in_open_sheets"], json!(["U1", "U9"]));
    let created = answer(&mut app, "create_module", &["title=IO", "members=U1,U9"]);
    assert_eq!(without_dry_run(dry), without_dry_run(created));
    let added = answer(&mut app, "add_module_members", &["id=io", "members=U7"]);
    assert_eq!(added["not_found_in_open_sheets"], json!(["U7"]));
    assert_eq!(modules(&app)[0].members, ["U1", "U9", "U7"]);
}
