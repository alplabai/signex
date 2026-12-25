//! A project file's save through the document store (write-ledger.md,
//! Stage D): an outside change gets its card before anything is created, and
//! what Signex itself wrote to the file (a sheet added, renamed or deleted, a
//! library, file or folder rename) never does.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::RenderTranslatable;
use signex_io::{BindOutcome, BindRefusal};
use signex_types::project::{encode_project, parse_project, write_project};

use super::save_port::PortSaveMsg;
use super::save_port_tests::{Scene, rename, scene, unbound_scene};
use crate::app::contracts::SaveAllNext;
use crate::app::core::ports::admission::{BindCompletion, BindHolder};
use crate::app::handlers::menu::export::settle;
use crate::app::root_binding::folder_key;
use crate::app::{FileMsg, Message, OverlayMsg, ProjectMsg, Signex};

use crate::library::commands::PendingLibrarySpec;
use crate::persist::{ContentHash, DiskDrift};

fn project_path(app: &Signex) -> PathBuf {
    app.document_state.projects[0].path.clone()
}

/// Put the scene's project on disk, as opening it would have found it.
fn on_disk(mut s: Scene) -> Scene {
    let path = project_path(&s.app);
    write_project(&path, &s.app.document_state.projects[0].data).expect("the project file");
    let bytes = std::fs::read(&path).expect("the project file");
    s.app.record_disk_baseline(&path, ContentHash::of(&bytes));
    s
}

/// The user edits the project's description.
fn describe(app: &mut Signex, text: &str) {
    let path = project_path(app);
    app.document_state.projects[0].data.description = Some(text.into());
    app.document_state.mark_document_dirty(&path);
}

/// The description the project file at `path` holds.
fn description(path: &Path) -> Option<String> {
    parse_project(path).expect("the project file").description
}

fn begin(app: &mut Signex) -> Task<Message> {
    let id = app.document_state.projects[0].id;
    app.begin_project_save(id).expect("the save starts")
}

fn save(app: &mut Signex) {
    let task = begin(app);
    settle(app, task);
}

fn overwrite(app: &mut Signex) {
    let task = app.update(Message::Overlay(OverlayMsg::DiskConflictOverwriteChosen));
    settle(app, task);
}

/// Another program saves the project file with its own description.
fn changed_outside(app: &Signex, text: &str) -> Vec<u8> {
    let path = project_path(app);
    let mut data = parse_project(&path).expect("the project file");
    data.description = Some(text.into());
    write_project(&path, &data).expect("an outside change");
    std::fs::read(&path).expect("the project file")
}

/// The project saves over what Signex last wrote, with no card.
fn assert_saves_without_a_card(app: &mut Signex, after: &str) {
    describe(app, after);
    save(app);
    let path = project_path(app);
    let failure = app.document_state.document_saves.failure(&path);
    assert_eq!(failure, None, "after {after}");
    assert_eq!(app.document_view.error_notice, None, "after {after}");
    assert!(!app.document_state.is_document_dirty(&path), "{after}");
    let saved = encode_project(&app.document_state.projects[0].data).expect("encode");
    let found = std::fs::read(&path).expect("the project file");
    assert_eq!(found, saved, "after {after}");
}

/// The project file changed outside: the card says how to take that file, the
/// file stays, the edits stay, and no pending library is created for a save
/// that is refused. Overwrite then saves it all.
#[test]
fn an_outside_change_gets_its_card_before_any_library_is_created() {
    let mut s = on_disk(scene());
    let path = project_path(&s.app);
    let theirs = changed_outside(&s.app, "theirs");
    let library = s.dir.path().join("New.snxlib");
    let pending = PendingLibrarySpec {
        lib_path: library.clone(),
        enable_git: false,
        use_lfs: false,
        display_name: "New".into(),
    };
    (s.app.document_state.projects[0].pending_libraries).insert(uuid::Uuid::now_v7(), pending);
    describe(&mut s.app, "mine");
    save(&mut s.app);

    assert_eq!(s.writes(), 0, "the store was not asked to write");
    assert_eq!(std::fs::read(&path).expect("the file"), theirs);
    assert!(!library.exists(), "no library for a refused save");
    assert!(s.app.document_state.is_document_dirty(&path));
    let card = s.app.document_view.error_notice.as_ref().expect("the card");
    assert!(!card.offers_reload(), "nothing reloads a project in place");
    let said = card.detail.render_en_us();
    assert!(said.contains("close the project"), "{said}");

    overwrite(&mut s.app);
    assert!(library.exists());
    assert_eq!(description(&path).as_deref(), Some("mine"));
    assert!(!s.app.document_state.is_document_dirty(&path));
}

/// Overwrite replaces only what the card was about.
#[test]
fn overwrite_asks_again_when_the_project_file_changed_once_more() {
    let mut s = on_disk(scene());
    let path = project_path(&s.app);
    changed_outside(&s.app, "theirs");
    describe(&mut s.app, "mine");
    save(&mut s.app);
    let again = changed_outside(&s.app, "theirs, again");
    overwrite(&mut s.app);

    assert_eq!(std::fs::read(&path).expect("the file"), again);
    assert!(s.app.document_state.is_document_dirty(&path));
    let drift = s.app.document_view.error_notice.as_ref();
    assert!(drift.is_some(), "the card is up again");
    overwrite(&mut s.app);
    assert_eq!(description(&path).as_deref(), Some("mine"));
}

/// Adding and renaming a sheet write the project file themselves:
/// the next save is no surprise.
#[test]
fn the_projects_own_entry_writes_raise_no_card() {
    let mut s = on_disk(scene());
    let project_id = s.app.document_state.projects[0].id;
    let added = s.dir.path().join("added.snxsch");
    let task = s
        .app
        .update(Message::Project(ProjectMsg::AddNewSchematicPicked {
            project_id,
            path: Some(added.clone()),
            choice: None,
        }));
    settle(&mut s.app, task);
    assert_saves_without_a_card(&mut s.app, "a sheet was added");

    let task = rename(&mut s.app, &added, "renamed.snxsch", false);
    settle(&mut s.app, task);
    let renamed = s.dir.path().join("renamed.snxsch");
    assert!(renamed.exists(), "the sheet was renamed");
    assert_saves_without_a_card(&mut s.app, "a sheet was renamed");
}

/// A library rename rewrites the saved project on its worker.
#[test]
fn a_library_rename_raises_no_card() {
    let mut s = scene();
    let library = s.dir.path().join("Lib.snxlib");
    std::fs::write(&library, b"library").expect("the library file");
    let entry = serde_json::json!({ "path": "Lib.snxlib", "kind": "project_local" });
    let entry = serde_json::from_value(entry).expect("a library entry");
    s.app.document_state.projects[0].data.libraries = vec![entry];
    let mut s = on_disk(s);
    let task = rename(&mut s.app, &library, "Moved.snxlib", false);
    settle(&mut s.app, task);
    assert!(s.dir.path().join("Moved.snxlib").exists(), "it was renamed");
    assert_saves_without_a_card(&mut s.app, "a library was renamed");
}

/// Renaming the project moves its file: later saves compare with the file
/// under its new name.
#[test]
fn a_project_rename_raises_no_card() {
    let mut s = on_disk(scene());
    let old = project_path(&s.app);
    let task = rename(&mut s.app, &old, "Renamed", true);
    settle(&mut s.app, task);
    assert_ne!(project_path(&s.app), old, "the project was renamed");
    assert_saves_without_a_card(&mut s.app, "the project was renamed");
}

/// A sheet rename does not patch a project file another program changed: it
/// stops before the move (write-ledger.md, E3), and the next save still asks
/// before dropping their change.
#[test]
fn a_sheet_rename_stops_at_a_project_file_changed_outside() {
    let mut s = on_disk(scene());
    let theirs = changed_outside(&s.app, "theirs");
    let sheet = s.sheet.clone();
    let task = rename(&mut s.app, &sheet, "b.snxsch", false);
    settle(&mut s.app, task);
    assert!(sheet.exists(), "nothing moved");
    let found = std::fs::read(project_path(&s.app)).expect("the project file");
    assert_eq!(found, theirs, "nothing was patched");
    describe(&mut s.app, "mine");
    save(&mut s.app);

    let path = project_path(&s.app);
    assert_eq!(description(&path).as_deref(), Some("theirs"));
    assert!(s.app.document_view.error_notice.is_some(), "the card is up");
    assert!(s.app.document_state.is_document_dirty(&path));
}

/// An opened project's first save compares with the file as it was read.
#[test]
fn the_first_save_after_an_open_compares_with_the_file_read() {
    let mut s = on_disk(scene());
    let path = project_path(&s.app);
    s.app.document_state.projects.clear();
    (s.app.document_state.document_saves).forget_where(|_| true);
    let task = s.app.open_path_reported(path).expect("the project opens");
    settle(&mut s.app, task);
    assert_saves_without_a_card(&mut s.app, "an open");
    changed_outside(&s.app, "theirs");
    describe(&mut s.app, "mine");
    save(&mut s.app);
    assert!(s.app.document_view.error_notice.is_some(), "the card is up");
}

/// A project whose folder could not be bound is not written, and says why.
#[test]
fn a_project_save_in_an_unbound_folder_names_the_reason() {
    let mut s = on_disk(unbound_scene());
    let refused = BindCompletion::for_tests(
        BindHolder::Project(s.project),
        folder_key(s.dir.path()).expect("a key"),
        BindOutcome::Refused(BindRefusal::NoStableIdentity),
    );
    let task = s.app.handle_root_bound(s.project, Ok(refused));
    settle(&mut s.app, task);
    let path = project_path(&s.app);
    let before = std::fs::read(&path).expect("the project file");
    describe(&mut s.app, "mine");
    let paths = [path.clone()];
    let task = (s.app).begin_save_all("Save All", &paths, &[], SaveAllNext::Nothing);
    settle(&mut s.app, task);

    assert_eq!(std::fs::read(&path).expect("the project file"), before);
    assert!(s.app.document_state.is_document_dirty(&path));
    let failure = s.app.document_state.document_saves.failure(&path);
    let why = BindRefusal::NoStableIdentity.to_string();
    assert!(failure.is_some_and(|f| f.contains(&why)), "{failure:?}");
}

/// A save asked while the project file is being written runs once after it.
#[test]
fn a_second_project_save_runs_after_the_first() {
    let mut s = on_disk(scene());
    describe(&mut s.app, "one");
    let first = begin(&mut s.app);
    describe(&mut s.app, "two");
    let second = begin(&mut s.app);
    settle(&mut s.app, Task::batch([first, second]));

    assert_eq!(s.writes(), 2);
    let path = project_path(&s.app);
    assert_eq!(description(&path).as_deref(), Some("two"));
    assert!(!s.app.document_state.is_document_dirty(&path));
}

/// An agent's save of the project commits as the agent.
#[test]
fn a_project_saves_commit_carries_the_subject_that_asked() {
    let mut s = on_disk(scene());
    s.app.document_state.projects[0].data.enable_git = true;
    describe(&mut s.app, "the agent's");
    let path = project_path(&s.app);
    let agent = crate::app::agent::Origin::agent(None);
    let task = s
        .app
        .with_origin(agent.clone(), |app| app.begin_document_path_save(&path))
        .expect("the save starts");
    for message in crate::persist::run_task::outputs(task) {
        if let Message::File(FileMsg::PortSave(ended @ PortSaveMsg::ProjectEnded { .. })) = message
        {
            let _ = s.app.dispatch_port_save(ended);
        }
    }

    let asker = s.app.subject_of(&agent);
    assert_ne!(asker, s.app.window_subject());
    let commits = &s.app.document_state.version_queue.queued();
    assert!(!commits.is_empty(), "a commit is queued");
    assert!(commits.iter().all(|c| c.asked_by.as_ref() == Some(&asker)));
}

/// The project file went away: the card offers to create it again.
#[test]
fn a_deleted_project_file_is_created_again_only_when_chosen() {
    let mut s = on_disk(scene());
    let path = project_path(&s.app);
    std::fs::remove_file(&path).expect("the file goes");
    describe(&mut s.app, "mine");
    save(&mut s.app);
    assert!(!path.exists());
    let notice = s.app.document_view.error_notice.as_ref().expect("the card");
    let is_missing = matches!(
        &notice.action,
        Some(crate::app::state::NoticeAction::DiskChanged {
            drift: DiskDrift::Missing,
            ..
        })
    );
    assert!(is_missing, "{:?}", notice.action);
    overwrite(&mut s.app);
    assert_eq!(description(&path).as_deref(), Some("mine"));
}
