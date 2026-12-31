//! New files through the document store (write-ledger.md, Stage D): a sheet
//! and its project entry, a table of contents, an added copy, a new project;
//! what a refused, failed or unanswered creation leaves; and a creation asked
//! while the folder's bind runs. Save Project As is in `save_unbound_tests`.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use iced::Task;
use signex_erc::Severity;
use signex_io::{BindOutcome, BindRefusal};

use super::restore_commit_tests::collect_messages;
use super::save_port_tests::{Scene, edit, scene, unbound_scene};
use super::save_unbound_tests::refused_scene;
use super::store_create::{CreatePlace, Creation, CreationFailed, NotCreated, StoreFiles};
use crate::app::agent::Origin;
use crate::app::core::ports::admission::{BindCompletion, BindHolder};
use crate::app::handlers::menu::export::settle;
use crate::app::root_binding::folder_key;
use crate::app::state::NoticeAction;
use crate::app::state::rule_profile_ui::QueuedWrite;
use crate::app::{Message, ProjectMsg, SaveProjectAsMsg, Signex, TablesMsg};
use crate::rule_profiles::RuleEdit;

/// Write the scene's project file, which the fixture leaves out.
fn saved_project(s: &Scene) -> PathBuf {
    let project = &s.app.document_state.projects[0];
    signex_types::project::write_project(&project.path, &project.data).expect("the project file");
    project.path.clone()
}

fn listed_on_disk(project_file: &Path, sheet: &str) -> bool {
    let data = signex_types::project::parse_project(project_file).expect("reads");
    data.sheets.iter().any(|entry| entry.filename == sheet)
}

fn add_sheet(s: &mut Scene, path: &Path) -> Task<Message> {
    s.app
        .update(Message::Project(ProjectMsg::AddNewSchematicPicked {
            project_id: s.project,
            path: Some(path.to_path_buf()),
            choice: None,
        }))
}

/// Run `work` as a creation in the scene's project folder.
fn create<T: Send + 'static>(
    s: &mut Scene,
    work: impl FnOnce(&mut StoreFiles) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let (tell, told) = std::sync::mpsc::channel();
    let place = CreatePlace {
        project: Some(s.project),
        folder: s.dir.path().to_path_buf(),
        file: s.dir.path().join("made.snxsch"),
        beside: s.sheet.clone(),
    };
    let asked_by = s.app.command_subject();
    let land = move |done: Result<T, CreationFailed>| {
        let done = done.map_err(|failed| failed.why);
        tell.send(done).expect("the test listens");
        Message::noop()
    };
    let task = Creation::new(place, asked_by, work, land).begin(&mut s.app);
    settle(&mut s.app, task);
    told.recv().expect("the creation ended")
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("reads")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .into_string()
                .expect("name")
        })
        .collect();
    names.sort();
    names
}

#[test]
fn add_sheet_writes_the_sheet_and_lists_it_through_the_store() {
    let mut s = scene();
    let project_file = saved_project(&s);
    let new = s.dir.path().join("new.snxsch");
    let task = add_sheet(&mut s, &new);
    settle(&mut s.app, task);

    assert_eq!(s.writes(), 2, "the sheet and the project file");
    let text = std::fs::read_to_string(&new).expect("the sheet");
    signex_types::format::SnxSchematic::parse(&text).expect("parses");
    assert!(listed_on_disk(&project_file, "new.snxsch"));
    let open = &s.app.document_state.projects[0].data;
    assert!(open.sheets.iter().any(|e| e.filename == "new.snxsch"));
}

/// The sheet landed and only its answer was lost: it is there, so it is
/// listed as well.
#[test]
fn a_sheet_whose_answer_was_lost_is_still_listed() {
    let mut s = scene();
    let project_file = saved_project(&s);
    s.watch
        .lands_then_drops
        .store(1, std::sync::atomic::Ordering::SeqCst);
    let new = s.dir.path().join("new.snxsch");
    let task = add_sheet(&mut s, &new);
    settle(&mut s.app, task);

    assert!(new.is_file());
    assert!(listed_on_disk(&project_file, "new.snxsch"));
}

/// A sheet that never reached disk is not listed, on disk or in the window.
#[test]
fn a_sheet_that_was_not_written_is_not_listed() {
    let mut s = scene();
    let project_file = saved_project(&s);
    s.watch.drops.store(1, std::sync::atomic::Ordering::SeqCst);
    let new = s.dir.path().join("new.snxsch");
    let task = add_sheet(&mut s, &new);
    settle(&mut s.app, task);

    assert!(!new.exists());
    assert!(!listed_on_disk(&project_file, "new.snxsch"));
    let open = &s.app.document_state.projects[0].data;
    assert!(!open.sheets.iter().any(|e| e.filename == "new.snxsch"));
}

/// Add Sheet in a project whose folder is not bound writes nothing and
/// offers Save Project As.
#[test]
fn add_sheet_in_an_unbound_project_is_refused_with_its_way_out() {
    let mut s = refused_scene();
    let new = s.dir.path().join("new.snxsch");
    let task = add_sheet(&mut s, &new);
    settle(&mut s.app, task);

    assert!(!new.exists());
    assert_eq!(s.writes(), 0);
    let card = s.app.document_view.error_notice.as_ref().expect("a card");
    let offer = NoticeAction::SaveProjectAs { project: s.project };
    assert_eq!(card.action, Some(offer));
}

#[test]
fn a_creation_asked_while_the_bind_runs_waits_for_it() {
    let mut s = unbound_scene();
    let project_file = saved_project(&s);
    let new = s.dir.path().join("new.snxsch");
    let bind = s.app.bind_project_root(s.project, s.dir.path());
    let task = add_sheet(&mut s, &new);
    assert!(s.app.document_view.error_notice.is_none(), "not refused");
    settle(&mut s.app, Task::batch([bind, task]));

    assert!(listed_on_disk(&project_file, "new.snxsch"));
    assert!(s.app.creations_waiting.is_empty());
}

#[test]
fn a_file_already_there_is_never_replaced() {
    let mut s = scene();
    let before = s.on_disk();
    let sheet = s.sheet.clone();
    let made = create(&mut s, move |files| Ok(files.create(&sheet, b"other")));
    assert_eq!(made, Ok(Err(NotCreated::Exists)));
    assert_eq!(s.on_disk(), before);
}

/// A creation that fails partway takes back its file and the folders it
/// made; what was there stays.
#[test]
fn a_failed_creation_takes_back_what_it_made() {
    let mut s = scene();
    let kept = s.dir.path().join("kept");
    std::fs::create_dir(&kept).expect("a folder of the user's");
    let before = names_in(s.dir.path());
    let new = kept.join("deep").join("new.snxsch");
    let made = create::<()>(&mut s, move |files| {
        files
            .create_with_folders(&new, b"text")
            .map_err(|why| why.to_string())?;
        Err("the next file failed".to_string())
    });

    assert_eq!(made, Err("the next file failed".to_string()));
    assert_eq!(names_in(s.dir.path()), before);
    assert!(names_in(&kept).is_empty(), "the made folder is gone");
}

/// A made folder that holds someone's file by then stays, and the reason
/// names it.
#[test]
fn a_failed_creation_names_a_folder_it_could_not_take_back() {
    let mut s = scene();
    let folder = s.dir.path().join("fresh");
    let new = folder.join("new.snxsch");
    let theirs = folder.join("notes.txt");
    let (made_there, put_there) = (new.clone(), theirs.clone());
    let made = create::<()>(&mut s, move |files| {
        files
            .create_with_folders(&made_there, b"text")
            .map_err(|why| why.to_string())?;
        std::fs::write(&put_there, b"theirs").expect("another program's file");
        Err("the next file failed".to_string())
    });

    let why = made.expect_err("failed");
    let left = folder_key(&folder).expect("a key").to_string();
    assert!(why.contains("may still be there"), "{why}");
    assert!(why.ends_with(&left), "only the folder is named: {why}");
    assert!(theirs.is_file(), "kept");
    assert!(!new.exists(), "the creation's own file is gone");
}

#[test]
fn a_table_of_contents_goes_through_the_store_once() {
    let mut s = scene();
    let request = || Message::from(TablesMsg::TableOfContentsRequested);
    let task = s.app.update(request());
    settle(&mut s.app, task);
    let file = s.dir.path().join("contents.snxsch");
    let first = std::fs::read(&file).expect("the contents sheet");
    assert_eq!(s.writes(), 1);

    let task = s.app.update(request());
    settle(&mut s.app, task);
    assert_eq!(std::fs::read(&file).expect("still there"), first);
}

#[test]
fn an_added_file_is_copied_through_the_store() {
    let mut s = scene();
    let outside = tempfile::tempdir().expect("a temp folder");
    let picked = outside.path().join("picked.snxsch");
    std::fs::copy(&s.sheet, &picked).expect("the picked file");
    let task = s
        .app
        .update(Message::Project(ProjectMsg::AddExistingFilePicked {
            project_id: s.project,
            paths: Some(vec![picked]),
        }));
    settle(&mut s.app, task);

    let copy = std::fs::read(s.dir.path().join("picked.snxsch")).expect("the copy");
    assert_eq!(copy, s.on_disk());
    assert_eq!(s.writes(), 1);
    let open = &s.app.document_state.projects[0].data;
    assert!(open.sheets.iter().any(|e| e.filename == "picked.snxsch"));
}

/// A person's New Project binds the picked location, writes through the
/// store and opens the project.
#[test]
fn a_new_project_is_written_through_the_store_and_opens() {
    let mut s = scene();
    let location = tempfile::tempdir().expect("a temp folder");
    let chosen = location.path().join("Demo.snxprj");
    let plan = Default::default();
    let task = s.app.start_new_project(chosen, plan).expect("started");
    let bind = s.app.update(Message::noop());
    settle(&mut s.app, Task::batch([task, bind]));

    let project_file = location.path().join("Demo").join("Demo.snxprj");
    assert!(listed_on_disk(&project_file, "Demo.snxsch"));
    assert!(location.path().join("Demo").join(".gitignore").is_file());
    assert_eq!(s.writes(), 3, "the sheet, the project and .gitignore");
    let projects = &s.app.document_state.projects;
    assert!(projects.iter().any(|p| p.path == project_file), "opened");
}

/// The read of a new project's first sheet is admitted under the picked
/// location, so its bind is not released before that read ended.
#[test]
fn a_new_projects_location_stays_bound_until_its_first_sheet_is_read() {
    let mut s = scene();
    let location = tempfile::tempdir().expect("a temp folder");
    let sheet = location.path().join("Demo").join("Demo.snxsch");
    let root = folder_key(location.path()).expect("a store key");
    let holds_location =
        |app: &Signex| (app.document_state.admission.loose_folders()).any(|held| *held == root);
    let chosen = location.path().join("Demo.snxprj");
    let task = s.app.start_new_project(chosen, Default::default());
    let bind = s.app.update(Message::noop());

    let mut was_reading = false;
    let mut queue = VecDeque::from([Task::batch([task.expect("started"), bind])]);
    while let Some(task) = queue.pop_front() {
        for message in collect_messages(task) {
            queue.push_back(s.app.update(message));
            if s.app.document_state.pending_opens.contains(&sheet) {
                was_reading = true;
                assert!(holds_location(&s.app), "released under a running read");
            }
        }
    }

    assert!(was_reading);
    assert!(s.app.document_state.tabs.iter().any(|t| t.path == sheet));
    assert_eq!(s.app.document_view.error_notice, None);
    assert!(!holds_location(&s.app), "released once it was read");
}

/// The first write lands and the second does not.
fn the_second_write_fails(s: &Scene) {
    let order = std::sync::atomic::Ordering::SeqCst;
    s.watch.passes.store(1, order);
    s.watch.drops.store(1, order);
}

/// New Project of `Demo` in `location`, its sheet written and its project
/// file not; nothing of it is opened.
fn a_new_project_that_fails_partway(location: &Path) {
    let mut s = scene();
    let open_before: Vec<PathBuf> = open_projects(&s);
    the_second_write_fails(&s);
    let chosen = location.join("Demo.snxprj");
    let task = s.app.start_new_project(chosen, Default::default());
    let bind = s.app.update(Message::noop());
    settle(&mut s.app, Task::batch([task.expect("started"), bind]));

    assert_eq!(s.writes(), 2, "it failed at the second write");
    assert!(s.app.document_view.error_notice.is_some(), "said");
    assert_eq!(open_projects(&s), open_before);
}

fn open_projects(s: &Scene) -> Vec<PathBuf> {
    let projects = &s.app.document_state.projects;
    projects.iter().map(|p| p.path.clone()).collect()
}

#[test]
fn a_new_project_that_fails_partway_takes_back_its_sheet_and_folder() {
    let location = tempfile::tempdir().expect("a temp folder");
    std::fs::write(location.path().join("notes.txt"), b"theirs").expect("a user's file");
    a_new_project_that_fails_partway(location.path());
    assert_eq!(names_in(location.path()), ["notes.txt"]);
}

#[test]
fn a_new_project_that_fails_partway_keeps_the_empty_folder_the_user_made() {
    let location = tempfile::tempdir().expect("a temp folder");
    let folder = location.path().join("Demo");
    std::fs::create_dir(&folder).expect("the user's folder");
    a_new_project_that_fails_partway(location.path());
    assert!(names_in(&folder).is_empty(), "only the run's sheet is gone");
}

/// The copy's sheet landed and its project file did not: the picked location
/// is as it was, the source keeps its files and its unsaved edit, and the
/// dialog stays open with the reason.
#[test]
fn a_save_project_as_that_fails_partway_leaves_the_source_and_the_location() {
    let mut s = scene();
    let project_file = saved_project(&s);
    edit(&mut s.app, &s.sheet, 1);
    let source = |s: &Scene| (s.on_disk(), std::fs::read(&project_file).expect("reads"));
    let (before, open_before) = (source(&s), open_projects(&s));
    let location = tempfile::tempdir().expect("a temp folder");
    the_second_write_fails(&s);
    let requested = SaveProjectAsMsg::Requested {
        project: Some(s.project),
    };
    let at = SaveProjectAsMsg::LocationEdited(location.path().display().to_string());
    for msg in [requested, at, SaveProjectAsMsg::SubmitRequested] {
        let task = s.app.update(Message::from(msg));
        settle(&mut s.app, task);
    }

    assert_eq!(s.writes(), 2, "it failed at the second write");
    assert!(names_in(location.path()).is_empty());
    assert_eq!(source(&s), before);
    assert!(s.is_dirty(), "the edit is still unsaved");
    assert_eq!(open_projects(&s), open_before);
    let dialog = s.app.ui_state.save_project_as.as_ref().expect("open");
    assert!(dialog.saving.is_none());
    assert!(dialog.error.is_some(), "the reason is shown");
}

/// Two picked files, the second copy failing: each file stands on its own,
/// so the first stays and is listed, and both picks are untouched.
#[test]
fn an_add_existing_that_fails_partway_keeps_and_lists_what_landed() {
    let mut s = scene();
    let outside = tempfile::tempdir().expect("a temp folder");
    let picked = ["one.snxsch", "two.snxsch"].map(|name| outside.path().join(name));
    for pick in &picked {
        std::fs::copy(&s.sheet, pick).expect("the picked file");
    }
    the_second_write_fails(&s);
    let task = s
        .app
        .update(Message::Project(ProjectMsg::AddExistingFilePicked {
            project_id: s.project,
            paths: Some(picked.to_vec()),
        }));
    settle(&mut s.app, task);

    assert!(s.dir.path().join("one.snxsch").is_file());
    assert!(!s.dir.path().join("two.snxsch").exists());
    let listed = |name: &str| {
        let open = &s.app.document_state.projects[0].data;
        open.sheets.iter().any(|e| e.filename == name)
    };
    assert!(listed("one.snxsch"));
    assert!(!listed("two.snxsch"));
    for pick in &picked {
        assert_eq!(std::fs::read(pick).expect("still there"), s.on_disk());
    }
}

/// A queued profile write that fails while New Project runs it is shown
/// (#4197), whether the project is then written or not: `lost` first writes
/// never reach the disk.
fn a_failed_profile_write_is_shown_after_new_project(lost: usize) {
    let mut s = scene();
    let location = tempfile::tempdir().expect("a temp folder");
    let name = format!("Missing {}", uuid::Uuid::now_v7());
    let edit = QueuedWrite::ProfileEdit {
        name: name.clone(),
        edit: RuleEdit::PinCell(1, 1, Severity::Off),
    };
    // The queue's own worker never runs here.
    let _worker = s.app.submit_profile_write(&name, edit);
    s.watch
        .drops
        .store(lost, std::sync::atomic::Ordering::SeqCst);

    let chosen = location.path().join("Demo.snxprj");
    let task = s.app.start_new_project(chosen, Default::default());
    let bind = s.app.update(Message::noop());
    settle(&mut s.app, Task::batch([task.expect("started"), bind]));

    let project_file = location.path().join("Demo").join("Demo.snxprj");
    assert_eq!(project_file.is_file(), lost == 0);
    assert_eq!(
        s.app.ui_state.profile_manager.failed_write,
        Some(name.to_lowercase()),
        "marked as not saved"
    );
}

#[test]
fn a_new_project_through_the_store_reports_a_failed_profile_write() {
    a_failed_profile_write_is_shown_after_new_project(0);
}

#[test]
fn a_new_project_the_store_did_not_write_still_reports_a_failed_profile_write() {
    a_failed_profile_write_is_shown_after_new_project(1);
}

/// #4268 through the document store: a failed write of the profile the new
/// project copies gives the "rules lack" line, so the copied profile comes
/// out of the store's creation.
#[test]
fn a_new_project_through_the_store_says_its_copied_rules_lack_a_failed_change() {
    let scope = crate::test_scope::TestScope::begin();
    let mut s = scene();
    assert!(s.app.effect_ports.is_some(), "setup: the store path");
    let location = tempfile::tempdir().expect("a temp folder");
    let lib = crate::rule_profiles::profiles_dir().expect("the test's config root");
    std::fs::create_dir_all(&lib).unwrap();
    crate::rule_profiles::save_named_profile(&lib, "Company", "1.0", Default::default(), false)
        .unwrap();
    s.app.set_default_rule_profile(Some("Company".into()));
    let edit = QueuedWrite::ProfileEdit {
        name: "Company".into(),
        edit: RuleEdit::PinCell(1, 1, Severity::Off),
    };
    // The queue's own worker never runs here.
    let _worker = s.app.submit_profile_write("Company", edit);
    let seq = (s.app.pending_profile_writes().last())
        .expect("setup: queued")
        .seq;
    s.app.profile_write_gate.fail_write(seq, "disk full");

    let chosen = location.path().join("Demo.snxprj");
    let task = s.app.start_new_project(chosen, Default::default());
    let bind = s.app.update(Message::noop());
    settle(&mut s.app, Task::batch([task.expect("started"), bind]));

    let project_file = location.path().join("Demo").join("Demo.snxprj");
    assert!(project_file.is_file(), "the project is written");
    let lines: Vec<String> = (scope.lines().into_iter())
        .map(|line| line.message.replace(['\u{2068}', '\u{2069}'], ""))
        .filter(|message| message.starts_with("New project rules lack a change"))
        .collect();
    assert_eq!(
        lines,
        [
            "New project rules lack a change, check them: \"Demo\" copied \"Company\" without a change that was not saved: disk full"
        ]
    );
}

/// A location the store refuses gets no project, and the reason is shown.
#[test]
fn a_new_project_in_a_refused_location_writes_nothing() {
    let mut s = scene();
    let location = tempfile::tempdir().expect("a temp folder");
    let chosen = location.path().join("Demo.snxprj");
    let plan = Default::default();
    let task = s.app.start_new_project(chosen, plan).expect("started");
    // The bind this starts is answered below, by a store that refuses it.
    let _unrun = s.app.update(Message::noop());
    let folder = folder_key(location.path()).expect("a key");
    let refused = BindCompletion::for_tests(
        BindHolder::Loose,
        folder.clone(),
        BindOutcome::Refused(BindRefusal::NoStableIdentity),
    );
    let answered = s.app.handle_loose_folder_bound(folder, Ok(refused));
    settle(&mut s.app, Task::batch([task, answered]));

    assert!(names_in(location.path()).is_empty());
    assert_eq!(s.writes(), 0);
    assert!(s.app.document_view.error_notice.is_some());
}

/// An agent's New Project outside every bound folder is the agent's own
/// request: it binds nothing and is refused.
#[test]
fn an_agents_new_project_does_not_bind_the_location() {
    let mut s = scene();
    let location = tempfile::tempdir().expect("a temp folder");
    let chosen = location.path().join("Demo.snxprj");
    let task = s.app.with_origin(Origin::agent(None), |app| {
        app.start_new_project(chosen, Default::default())
    });
    let task = task.expect("started");
    settle(&mut s.app, task);

    assert!(names_in(location.path()).is_empty());
    assert!(s.app.creations_waiting.is_empty());
    assert_eq!(s.app.document_state.admission.loose_folders().count(), 0);
}
