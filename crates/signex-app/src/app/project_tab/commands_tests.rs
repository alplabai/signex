//! #1689-#1693: the `project_*` commands run the tab's commit path (one
//! General step each), answer with their section as JSON, and refuse what
//! the tab refuses, with the reason.

use std::path::PathBuf;

use signex_i18n::RenderTranslatable;

use serde_json::Value;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectMsg, ProjectTabMsg, Signex};
use crate::keymap::AppCommandId;

fn app() -> (Signex, ProjectId) {
    let dir = std::env::temp_dir().join(format!("signex-prj-cmd-{}", uuid::Uuid::now_v7()));
    let mut app = app_workspace(&dir.to_string_lossy(), &["a.snxsch", "b.snxsch"]);
    app.document_state.machine_rules.severity.clear();
    app.document_state.machine_rules.pin_matrix.clear();
    let id = app.document_state.projects[0].id;
    (app, id)
}

fn run(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let document = format!("document={}", app.document_state.projects[0].path.display());
    let mut all = vec![document.as_str()];
    all.extend_from_slice(operands);
    let command = AppCommandId::new(id).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, &all).expect("operands parse");
    match app.run_query(&command, &args) {
        Some((outcome, _)) => outcome,
        None => app.run_operands(&command, &args).0,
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
fn project_settings_answers_every_section() {
    let (mut app, _) = app();
    let value = answer(&mut app, "project_settings", &[]);
    assert_eq!(value["sheets"][0]["file"], "a.snxsch");
    assert_eq!(value["sheets"][1]["page"], 2);
    assert_eq!(value["variants"]["active"], "Base");
    assert!(value["libraries"].as_array().is_some_and(Vec::is_empty));
    assert_eq!(value["annotation"]["annotate_undo"], Value::Null);
    assert_eq!(value["annotation"]["erc_rules"], "preferences");
    assert_eq!(value["version_control"]["commit_on_save"], false);
}

/// #4187: each sheet entry carries the stored `file` and its `path`, the
/// file resolved against the project folder, so a command client can judge
/// it by the run's folders.
#[test]
fn project_settings_sheets_carry_their_resolved_path() {
    let (mut app, _) = app();
    let dir = app.document_state.projects[0].dir().to_path_buf();
    let value = answer(&mut app, "project_settings", &[]);
    for (index, file) in ["a.snxsch", "b.snxsch"].iter().enumerate() {
        let sheet = &value["sheets"][index];
        assert_eq!(sheet["file"], *file, "{sheet}");
        let expected = dir.join(file).display().to_string();
        assert_eq!(sheet["path"], expected.as_str(), "{sheet}");
    }
}

/// #4187 review: `path` is the project folder joined with the stored file
/// as the app opens it, `..` kept: taking `sub/..` out as text would report
/// a file inside the folder where a link at `sub` leads the app outside.
/// The command client judges it where the OS takes it.
#[test]
fn project_settings_reports_a_sheet_path_with_its_dot_dot_as_stored() {
    let (mut app, _) = app();
    let dir = app.document_state.projects[0].dir().to_path_buf();
    app.document_state.projects[0].data.sheets[0].filename = "sub/../a.snxsch".into();
    let value = answer(&mut app, "project_settings", &[]);
    let sheet = &value["sheets"][0];
    assert_eq!(sheet["file"], "sub/../a.snxsch", "{sheet}");
    let expected = dir.join("sub/../a.snxsch").display().to_string();
    assert_eq!(sheet["path"], expected.as_str(), "{sheet}");
}

/// The command and the Move down button make the same change.
#[test]
fn project_move_sheet_matches_the_tab_button() {
    let (mut by_command, _) = app();
    let value = answer(
        &mut by_command,
        "project_move_sheet",
        &["sheet=a.snxsch", "direction=down"],
    );
    assert_eq!(value["changed"], true);
    assert_eq!(value["sheets"][0]["file"], "b.snxsch");

    let (mut by_click, id) = app();
    let _ = by_click.update(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::SheetMoved {
            project_id: id,
            filename: "a.snxsch".into(),
            step: signex_types::project::ListMove::Down,
        },
    )));
    assert_eq!(
        by_command.document_state.projects[0].data.sheet_order(),
        by_click.document_state.projects[0].data.sheet_order()
    );

    let refused = refusal(
        &mut by_command,
        "project_move_sheet",
        &["sheet=missing.snxsch", "direction=up"],
    );
    assert!(refused.contains("no sheet"), "{refused}");
    let refused = refusal(
        &mut by_command,
        "project_move_sheet",
        &["sheet=a.snxsch", "direction=left"],
    );
    assert!(refused.contains("up or down"), "{refused}");
}

#[test]
fn variant_commands_are_undo_steps_and_refuse_a_taken_name() {
    let (mut app, id) = app();
    answer(&mut app, "project_add_variant", &["name=Lite"]);
    let value = answer(&mut app, "project_set_active_variant", &["name=lite"]);
    assert_eq!(value["variants"]["active"], "Lite");
    let refused = refusal(&mut app, "project_add_variant", &["name=LITE"]);
    assert!(refused.contains("already has a variant"), "{refused}");
    let value = answer(
        &mut app,
        "project_rename_variant",
        &["name=Lite", "value=Mini"],
    );
    assert_eq!(value["variants"]["defined"][0], "Mini");
    assert_eq!(value["variants"]["active"], "Mini");
    let value = answer(&mut app, "project_set_active_variant", &[]);
    assert_eq!(value["variants"]["active"], "Base");
    let value = answer(&mut app, "project_remove_variant", &["name=Mini"]);
    assert!(
        value["variants"]["defined"]
            .as_array()
            .is_some_and(Vec::is_empty)
    );
    // Five steps: add, pick, rename, Base, remove.
    for _ in 0..5 {
        assert!(app.step_project_tab_history(id, true));
    }
    assert!(!app.step_project_tab_history(id, true));
}

#[test]
fn project_move_library_names_the_stored_path() {
    let (mut app, _) = app();
    app.document_state.projects[0].data.libraries = ["x", "y"]
        .iter()
        .map(|name| signex_types::project::LibraryEntry {
            path: PathBuf::from(format!("{name}.snxlib")),
            kind: signex_types::project::LibraryEntryKind::ProjectLocal,
            library_id: None,
            unknown: Default::default(),
        })
        .collect();
    let value = answer(
        &mut app,
        "project_move_library",
        &["library=y.snxlib", "direction=up"],
    );
    assert_eq!(value["libraries"][0]["path"], "y.snxlib");
    assert_eq!(value["libraries"][0]["kind"], "project_local");
    assert_eq!(value["libraries"][0]["state"], "not_mounted");
    let value = answer(
        &mut app,
        "project_move_library",
        &["library=y.snxlib", "direction=up"],
    );
    assert_eq!(value["changed"], false, "already first");
    let refused = refusal(
        &mut app,
        "project_move_library",
        &["library=z.snxlib", "direction=up"],
    );
    assert!(refused.contains("no library"), "{refused}");
}

#[test]
fn project_set_annotate_undo_stores_and_clears_the_choice() {
    let (mut app, _) = app();
    let value = answer(&mut app, "project_set_annotate_undo", &["value=per_sheet"]);
    assert_eq!(value["annotation"]["annotate_undo"], "per_sheet");
    assert_eq!(value["annotation"]["annotate_undo_effective"], "per_sheet");
    let refused = refusal(&mut app, "project_set_annotate_undo", &["value=each"]);
    assert!(refused.contains("per_sheet"), "{refused}");
    let value = answer(&mut app, "project_set_annotate_undo", &[]);
    assert_eq!(value["annotation"]["annotate_undo"], Value::Null);
}

/// #1292: the scheme is stored in the project, answered with the section,
/// one General step, and continuous again with no value.
#[test]
fn project_set_annotate_numbering_stores_and_clears_the_scheme() {
    use signex_types::designator::NumberingScheme;
    let (mut app, id) = app();
    let value = answer(&mut app, "project_settings", &[]);
    assert_eq!(value["annotation"]["numbering"], "continuous");
    let value = answer(
        &mut app,
        "project_set_annotate_numbering",
        &["value=page_hundreds"],
    );
    assert_eq!(value["annotation"]["numbering"], "page_hundreds");
    assert_eq!(value["changed"], true);
    assert_eq!(
        app.document_state.projects[0].data.annotate_numbering(),
        NumberingScheme::PageHundreds
    );
    let refused = refusal(&mut app, "project_set_annotate_numbering", &["value=sheet"]);
    assert!(refused.contains("page_thousands"), "{refused}");
    let value = answer(&mut app, "project_set_annotate_numbering", &[]);
    assert_eq!(value["annotation"]["numbering"], "continuous");
    let stored = (app.document_state.projects[0].data.annotation.as_ref())
        .and_then(|settings| settings.numbering);
    assert_eq!(stored, None, "continuous is stored as no key");
    // Two steps: the page scheme, then continuous again.
    assert!(app.step_project_tab_history(id, true));
    assert_eq!(
        app.document_state.projects[0].data.annotate_numbering(),
        NumberingScheme::PageHundreds
    );
    assert!(app.step_project_tab_history(id, true));
    assert!(!app.step_project_tab_history(id, true));
}

#[test]
fn project_set_version_control_refuses_without_a_repository() {
    let (mut app, _) = app();
    let folder = app.document_state.projects[0]
        .path
        .parent()
        .unwrap()
        .to_path_buf();
    app.document_state
        .project_fs
        .facts
        .set_exists(crate::app::state::project_fs::git_marker(&folder), false);
    let refused = refusal(&mut app, "project_set_version_control", &["on=true"]);
    assert!(refused.contains("Enable Version Control"), "{refused}");
    let value = answer(&mut app, "project_settings", &[]);
    assert_eq!(value["version_control"]["repository"], "absent");
    app.document_state
        .project_fs
        .facts
        .set_exists(crate::app::state::project_fs::git_marker(&folder), true);
    let value = answer(&mut app, "project_set_version_control", &["on=true"]);
    assert_eq!(value["version_control"]["commit_on_save"], true);
    assert_eq!(value["version_control"]["repository"], "present");
    assert_eq!(value["version_control"]["pending_commits"], 0);
    assert_eq!(value["changed"], true);
    // Already on, a repository that went away does not matter; off neither.
    app.document_state
        .project_fs
        .facts
        .set_exists(crate::app::state::project_fs::git_marker(&folder), false);
    let value = answer(&mut app, "project_set_version_control", &["on=true"]);
    assert_eq!(value["changed"], false, "{value}");
    let value = answer(&mut app, "project_set_version_control", &["on=false"]);
    assert_eq!(value["changed"], true, "{value}");
    assert_eq!(value["version_control"]["commit_on_save"], false);
}

/// The whole block is answered, also when the sheet is already at the end.
#[test]
fn project_move_sheet_answers_the_sheets_in_order() {
    let (mut app, id) = app();
    let operands = ["sheet=b.snxsch", "direction=up"];
    let moved = answer(&mut app, "project_move_sheet", &operands);
    assert_eq!(moved["changed"], true, "{moved}");
    let again = answer(&mut app, "project_move_sheet", &operands);
    assert_eq!(again["changed"], false, "already first");
    assert_eq!(again["sheets"], moved["sheets"]);
    let settings = answer(&mut app, "project_settings", &[]);
    assert_eq!(settings["sheets"], moved["sheets"]);
    assert_eq!(settings["sheets"][0]["file"], "b.snxsch");
    assert!(app.step_project_tab_history(id, true));
    assert!(!app.step_project_tab_history(id, true), "one step");
}

#[test]
fn project_set_font_license_answers_the_fonts() {
    let (mut app, id) = app();
    app.document_state.projects[0]
        .data
        .restore_project_fonts_raw(Some(serde_json::json!([{ "family": "House" }])));
    let operands = ["family=house", "value=OFL-1.1"];
    let set = answer(&mut app, "project_set_font_license", &operands);
    assert_eq!(set["changed"], true, "{set}");
    assert_eq!(set["fonts"][0]["license"], "OFL-1.1");
    assert_eq!(set["fonts_unreadable"], false);
    let again = answer(&mut app, "project_set_font_license", &operands);
    assert_eq!(again["changed"], false, "{again}");
    assert_eq!(again["fonts"], set["fonts"]);
    assert_eq!(
        refusal(
            &mut app,
            "project_set_font_license",
            &["family=Other", "value=OFL-1.1"]
        ),
        "The project has no font Other"
    );
    assert!(app.step_project_tab_history(id, true));
    assert!(!app.step_project_tab_history(id, true), "one step");
}

/// A sheet of the project names it as well, and one that takes no edit does
/// not bar the project's.
#[test]
fn a_read_only_sheet_of_the_project_names_it() {
    let (mut app, id) = app();
    let sheet = app.document_state.projects[0].dir().join("a.snxsch");
    let mut newer = signex_types::schematic::SchematicSheet::default();
    newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
    open_with(&mut app.document_state, &sheet, newer);
    let document = format!("document={}", sheet.display());
    for (name, operands) in [
        ("project_add_variant", ["name=Lite", ""]),
        ("project_set_rail", ["net=+3V3", "voltage=3.3"]),
        ("project_add_requirement", ["kind=bom_cost", "id=cost"]),
    ] {
        let command = AppCommandId::new(name).expect("a catalog id");
        let all: Vec<&str> = (std::iter::once(document.as_str()).chain(operands))
            .filter(|operand| !operand.is_empty())
            .collect();
        let args = CommandArgs::parse_operands(&command, &all).expect("operands parse");

        let (outcome, _task) = app.run_operands(&command, &args);

        assert!(
            matches!(&outcome, CommandOutcome::Answered(answer) if answer["changed"] == true),
            "{name}: {outcome:?}"
        );
        assert!(app.step_project_tab_history(id, true), "{name}: one step");
        assert!(!app.step_project_tab_history(id, true), "{name}: no other");
    }
}

/// What is wrong with an Annotate value is said before a project that is not
/// open; a requirement is looked up before the field it sets.
#[test]
fn a_command_with_two_mistakes_names_the_first() {
    let (mut app, _) = app();
    let nowhere = app.document_state.projects[0]
        .path
        .with_file_name("none.snxprj");
    let document = format!("document={}", nowhere.display());
    for (name, value, said) in [
        ("project_set_annotate_undo", "value=each", "per_sheet"),
        (
            "project_set_annotate_numbering",
            "value=sheet",
            "page_thousands",
        ),
    ] {
        let command = AppCommandId::new(name).expect("a catalog id");
        let operands = [document.as_str(), value];
        let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
        let (outcome, _task) = app.run_operands(&command, &args);
        let CommandOutcome::Disabled { reason } = outcome else {
            panic!("{name} was not refused: {outcome:?}");
        };
        let why = reason.render_en_us();
        assert!(why.contains(said), "{why}");
    }
    let why = refusal(
        &mut app,
        "project_set_requirement",
        &["requirement=ghost", "field=nothing", "value=1"],
    );
    assert!(why.contains("no requirement `ghost`"), "{why}");
}

/// A project that is not open: it lists no sheet, a font command names the
/// document as given, and a wrong direction is said first.
#[test]
fn a_project_that_is_not_open_is_refused_in_each_commands_words() {
    let (mut app, _) = app();
    let nowhere = app.document_state.projects[0]
        .path
        .with_file_name("none.snxprj");
    let nowhere = nowhere.display().to_string();
    let document = format!("document={nowhere}");
    for (name, operands, said) in [
        (
            "project_move_sheet",
            vec!["sheet=a.snxsch", "direction=up"],
            "the project lists no sheet `a.snxsch`".to_string(),
        ),
        (
            "project_move_sheet",
            vec!["sheet=a.snxsch", "direction=left"],
            "`direction` is up or down".to_string(),
        ),
        (
            "project_set_version_control",
            vec!["on=true"],
            format!("not an open or referenced document: {nowhere}"),
        ),
        (
            "project_set_font_license",
            vec!["family=House", "value=OFL-1.1"],
            format!("{nowhere} is not an open project or a document of one"),
        ),
    ] {
        let command = AppCommandId::new(name).expect("a catalog id");
        let operands: Vec<&str> = (std::iter::once(document.as_str()).chain(operands)).collect();
        let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
        let (outcome, _task) = app.run_operands(&command, &args);
        let CommandOutcome::Disabled { reason } = outcome else {
            panic!("{name} was not refused: {outcome:?}");
        };
        assert_eq!(reason.render_en_us(), said, "{name}");
    }
}

/// From the palette or a key, with no operands, an edit points at the tab.
#[test]
fn an_edit_without_operands_names_the_project_tab() {
    let (mut app, _) = app();
    let command = AppCommandId::new("project_add_variant").unwrap();
    let (outcome, _) = app.dispatch_command_reporting(&command, CommandArgs::none(), None);
    assert!(
        matches!(&outcome, CommandOutcome::Disabled { reason } if reason.render_en_us().contains("Project tab")),
        "{outcome:?}"
    );
    assert!(
        app.document_state.projects[0]
            .data
            .variant_definitions
            .is_empty()
    );
}
