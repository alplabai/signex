//! Storing and editing a project's ERC rule set (#1085): explicit seeding
//! from the machine preferences, undoable edits, dirty tracking, and the
//! next ERC run reading the project's set.

use std::collections::HashMap;

use signex_erc::{RuleKind, Severity};

use crate::app::handlers::menu::export::tests::{app_workspace, open_with};

fn workspace(tag: &str) -> crate::app::Signex {
    let dir = std::env::temp_dir().join(format!("signex-erc-{tag}-{}", uuid::Uuid::now_v7()));
    let mut app = app_workspace(&dir.to_string_lossy(), &["a_root.snxsch"]);
    // `Signex::new` loads the machine preferences, which tests in this module
    // write; Store seeds from them, and an edit that matches the seed is a
    // no-op, so start from none.
    app.document_state.machine_rules.severity.clear();
    app.document_state.machine_rules.pin_matrix.clear();
    app
}

fn is_dirty(app: &crate::app::Signex) -> bool {
    let path = &app.document_state.projects[0].path;
    app.document_state.is_document_dirty(path)
}

/// Open an empty sheet at `path` and bring it into view.
fn show_sheet(app: &mut crate::app::Signex, path: std::path::PathBuf) {
    open_with(&mut app.document_state, &path, Default::default());
    app.document_state.active_path = Some(path);
}

/// Beside `workspace`'s project, which stays the active one: a second project
/// that is `projects[1]`, with its only sheet in view.
fn second_project_in_view(tag: &str) -> crate::app::Signex {
    let mut app = workspace(tag);
    let mut second = app.document_state.projects[0].clone();
    second.id = app.document_state.mint_project_id();
    let folder = second.path.parent().expect("a folder").join("second");
    second.path = folder.join("Second.snxprj");
    second.data.dir = folder.to_string_lossy().into_owned();
    app.document_state.projects.push(second);
    show_sheet(&mut app, folder.join("a_root.snxsch"));
    app
}

#[test]
fn rule_edits_and_their_steps_go_to_the_project_of_the_sheet_in_view() {
    let mut app = second_project_in_view("second");
    let unused_pin = |app: &crate::app::Signex| {
        let rules = app.document_state.projects[1].data.rules.as_ref();
        rules.map(|rules| rules.erc.severity["unused_pin"].clone())
    };

    let _ = app.handle_store_erc_rules_in_project();
    let stored = unused_pin(&app).expect("the project in view stores its rules");
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Off);
    assert_eq!(unused_pin(&app).as_deref(), Some("off"));
    let _ = app.handle_erc_net_waiver_set("user::net_check", "NET_T", true);
    assert_eq!(app.erc_waiver_entries().len(), 1);

    assert!(app.undo_project_rules(), "the waiver");
    assert!(app.erc_waiver_entries().is_empty());
    assert!(app.undo_project_rules(), "the severity");
    assert_eq!(unused_pin(&app), Some(stored));
    let first = &app.document_state.projects[0];
    assert!(
        first.data.rules.is_none(),
        "the active project is left alone"
    );
    assert!(!app.document_state.is_document_dirty(&first.path));
}

#[test]
fn a_run_reads_the_project_and_the_sheet_in_view() {
    let mut app = second_project_in_view("second-run");
    let _ = app.handle_store_erc_rules_in_project();
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Off);
    let folder = app.document_state.projects[1].dir().to_path_buf();

    let (_, inputs) = app.begin_erc_run();
    assert_eq!(inputs.overrides[&RuleKind::UnusedPin], Severity::Off);
    assert_eq!(inputs.root, Some(folder.join("a_root.snxsch")));
    assert_eq!(inputs.pages, [folder.join("a_root.snxsch")]);

    // A sheet of no project is checked alone, with the machine's rules.
    let loose = folder.with_file_name("loose.snxsch");
    show_sheet(&mut app, loose.clone());
    let (_, inputs) = app.begin_erc_run();
    assert!(!inputs.overrides.contains_key(&RuleKind::UnusedPin));
    assert_eq!(inputs.root, Some(loose));
    assert!(inputs.pages.is_empty());

    // With no sheet in view it is the active project's, with no root.
    app.document_state.active_path = None;
    let (_, inputs) = app.begin_erc_run();
    let first = app.document_state.projects[0].dir().to_path_buf();
    assert_eq!(inputs.pages, [first.join("a_root.snxsch")]);
    assert_eq!(inputs.root, None);
}

#[test]
fn storing_seeds_the_project_from_machine_preferences_and_marks_it_dirty() {
    let mut app = workspace("store");
    app.document_state
        .machine_rules
        .severity
        .insert(RuleKind::DanglingWire, Severity::Off);
    assert!(!is_dirty(&app));
    let _ = app.handle_store_erc_rules_in_project();
    let rules = app.document_state.projects[0].data.rules.clone().unwrap();
    assert_eq!(rules.erc.severity["dangling_wire"], "off");
    assert_eq!(rules.erc.severity.len(), RuleKind::ALL.len());
    assert!(is_dirty(&app));

    // The run now uses the project set even after the machine changes.
    app.document_state.machine_rules.severity = HashMap::new();
    let (_, inputs) = app.begin_erc_run();
    assert_eq!(inputs.overrides[&RuleKind::DanglingWire], Severity::Off);
}

#[test]
fn an_edit_lands_in_the_project_not_the_preferences() {
    let mut app = workspace("edit");
    let _ = app.handle_store_erc_rules_in_project();
    let before = app.document_state.machine_rules.severity.clone();
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Info);
    let rules = app.document_state.projects[0].data.rules.clone().unwrap();
    assert_eq!(rules.erc.severity["unused_pin"], "info");
    assert_eq!(app.document_state.machine_rules.severity, before);
}

#[test]
fn rule_edits_undo_and_redo_in_order() {
    let mut app = workspace("undo");
    let _ = app.handle_store_erc_rules_in_project();
    let seeded = app.document_state.projects[0].data.rules.clone();
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Info);
    let _ = app.handle_pin_matrix_cell_cycled(0, 1);
    let edited = app.document_state.projects[0].data.rules.clone();

    assert!(app.undo_project_rules());
    assert!(app.undo_project_rules());
    assert_eq!(app.document_state.projects[0].data.rules, seeded);
    assert!(app.redo_project_rules());
    assert!(app.redo_project_rules());
    assert_eq!(app.document_state.projects[0].data.rules, edited);
    assert!(!app.redo_project_rules());
}

#[test]
fn storing_can_be_undone_back_to_a_project_without_rules() {
    let mut app = workspace("undo-store");
    let _ = app.handle_store_erc_rules_in_project();
    assert!(app.undo_project_rules());
    assert!(app.document_state.projects[0].data.rules.is_none());
}

#[test]
fn a_project_without_rules_keeps_editing_the_preferences() {
    let mut app = workspace("prefs");
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Info);
    assert!(app.document_state.projects[0].data.rules.is_none());
    assert_eq!(
        app.document_state.machine_rules.severity[&RuleKind::UnusedPin],
        Severity::Info
    );
    assert!(!is_dirty(&app));
}
