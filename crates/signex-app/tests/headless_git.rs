//! A headless run never opens, creates or commits to a git repository (#1923);
//! a window's app commits. Whichever of the two a host configures first, a
//! headless app keeps no version recorder.

use signex_app::app::{LoadedProject, Message, Signex, UiMsg};
use signex_app::diagnostics;
use signex_app::task_driver::TaskDriver;
use signex_app::test_adapter::saves_to_disk;
use signex_types::project::ProjectData;
use std::path::Path;
use tempfile::TempDir;

fn push_git_project(app: &mut Signex, dir: &Path) {
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(LoadedProject {
        id,
        path: dir.join("p.snxprj"),
        data: ProjectData {
            document_id: None,
            description: None,
            name: "p".into(),
            dir: dir.to_string_lossy().into_owned(),
            schematic_root: None,
            pcb_file: None,
            sheets: Vec::new(),
            variant_definitions: Vec::new(),
            active_variant: None,
            variant_settings: Default::default(),
            libraries: Vec::new(),
            enable_git: true,
            net_classes: Vec::new(),
            rules: None,
            annotation: None,
            schematic_defaults: Default::default(),
            project_defaults: Default::default(),
            agent_journal: Default::default(),
            schematic_design: Default::default(),
            fab_outputs: None,
            router_tool_diameter: None,
            bom_alternates: Vec::new(),
            layout: None,
            extensions: Default::default(),
            lib_symbols: Default::default(),
            requirements: Default::default(),
            parameters: Default::default(),
            unknown: Default::default(),
        },
        pending_libraries: std::collections::HashMap::new(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
}

/// An app on a desktop's ports with a git project, its folder bound.
fn app_on_native_ports(dir: &Path) -> Signex {
    let (mut app, _task) = Signex::new();
    push_git_project(&mut app, dir);
    saves_to_disk(&mut app);
    app
}

/// Save `file` in `app`, then let an update run what was queued.
fn save(app: &mut Signex, file: &Path) {
    std::fs::write(file, b"saved").unwrap();
    app.commit_save_to_project_git(file, "m");
    let task = app.update(Message::Ui(UiMsg::DragMove(12.0, 34.0)));
    (TaskDriver::new().settle(app, task)).expect("the update settles");
}

fn assert_skips_the_commit(mut app: Signex, dir: &Path, file: &str) {
    diagnostics::init_logging().ok();
    let mark = diagnostics::newest_entry_id();

    save(&mut app, &dir.join(file));

    assert_eq!(
        app.document_state.version_queue.files_committing(|_| true),
        0
    );
    let said = format!("[git] commit skipped in a headless run: {file}");
    let entries = diagnostics::entries_since(mark).entries;
    assert!(entries.iter().any(|entry| entry.message == said));
    assert!(!dir.join(".git").exists(), "no repository was created");
}

#[test]
fn a_window_on_the_native_ports_commits() {
    signex_library::git_identity::test_identity::install();
    let tmp = TempDir::new().unwrap();
    let mut app = app_on_native_ports(tmp.path());

    save(&mut app, &tmp.path().join("a.snxsch"));

    assert!(tmp.path().join(".git").exists(), "the save was committed");
}

#[test]
fn an_app_made_headless_after_its_ports_were_installed_commits_nothing() {
    let tmp = TempDir::new().unwrap();
    let mut app = app_on_native_ports(tmp.path());
    app.configure_headless(Default::default());
    assert_skips_the_commit(app, tmp.path(), "headless-last.snxsch");
}

#[test]
fn an_app_made_headless_before_its_ports_were_installed_commits_nothing() {
    let tmp = TempDir::new().unwrap();
    let (mut app, _task) = Signex::new();
    push_git_project(&mut app, tmp.path());
    app.configure_headless(Default::default());
    saves_to_disk(&mut app);
    assert_skips_the_commit(app, tmp.path(), "headless-first.snxsch");
}
