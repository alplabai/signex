//! What the store holds open follows what the app holds open, each library
//! is asked by the key it was opened under, and a slow store blocks nothing.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use signex_library::LibraryAdapter;

use super::*;
use crate::app::root_binding::folder_key;
use crate::app::{CaseFold, Message, app_workspace};
use crate::library::LibraryMessage;
use crate::library::commands::{PendingLibrarySpec, create_pending_library, open_library};
use crate::library::mount::{MountIntent, MountRequest, new_entry, spawn_pending_mounts};
use crate::library::refresh::{RefreshFollowUp, refresh_task};
use crate::library::test_adapters::FailingListingAdapter;
use crate::persist::run_task::outputs;

const PATIENCE: Duration = Duration::from_secs(30);

/// A library file `<dir>/<folder>/parts.snxlib` with the id `library_id`.
fn library_in(dir: &Path, folder: &str, library_id: Uuid) -> PathBuf {
    let folder = dir.join(folder);
    std::fs::create_dir_all(&folder).expect("the library's folder");
    let spec = PendingLibrarySpec {
        lib_path: folder.join("parts.snxlib"),
        enable_git: false,
        use_lfs: false,
        display_name: "parts".into(),
    };
    let defaults = &LibraryState::default().new_library_defaults;
    create_pending_library(library_id, &spec, defaults).expect("the library file");
    spec.lib_path
}

/// Ask for a mount of `path`; the messages its preparation lands as.
fn prepare(app: &mut Signex, path: &Path) -> Vec<Message> {
    assert_eq!(
        app.library.request_mount(path, MountIntent::Silent),
        MountRequest::Spawn
    );
    outputs(spawn_pending_mounts(app, vec![path.to_path_buf()]))
}

fn land(app: &mut Signex, messages: Vec<Message>) {
    for message in messages {
        let _ = app.update(message);
    }
}

#[test]
fn a_mount_the_app_refuses_is_released() {
    let dir = tempfile::tempdir().unwrap();
    let id = Uuid::now_v7();
    let first = library_in(dir.path(), "first", id);
    let copy = library_in(dir.path(), "copy", id);
    let (mut app, _task) = Signex::new();
    let landed = prepare(&mut app, &first);
    land(&mut app, landed);

    let landed = prepare(&mut app, &copy);
    assert!(app.library.is_mounted_at(&copy), "the store opened it");
    land(&mut app, landed);

    assert!(app.library.library_at(&copy).is_none(), "refused: same id");
    assert!(!app.library.is_mounted_at(&copy));
    assert!(app.library.is_mounted_at(&first));
}

#[test]
fn a_second_preparation_of_an_open_library_does_not_close_it() {
    let dir = tempfile::tempdir().unwrap();
    let file = library_in(dir.path(), "lib", Uuid::now_v7());
    let (mut app, _task) = Signex::new();
    let landed = prepare(&mut app, &file);
    // Opened on the spot while the preparation was on its way.
    open_library(&mut app.library, file.clone()).expect("open");

    land(&mut app, landed);

    assert!(app.library.library_at(&file).is_some());
    assert!(app.library.is_mounted_at(&file));
}

#[test]
fn a_dropped_preparation_leaves_the_library_to_one_still_on_its_way() {
    let dir = tempfile::tempdir().unwrap();
    let file = library_in(dir.path(), "lib", Uuid::now_v7());
    let (mut app, _task) = Signex::new();
    let first = prepare(&mut app, &file);
    app.library.close_library(&file);
    let second = prepare(&mut app, &file);
    // The first one's landing would take the second one's intent.
    let intent = app.library.take_mount_intent(&file).expect("requested");

    land(&mut app, first);
    assert!(app.library.library_at(&file).is_none(), "dropped");
    assert!(app.library.is_mounted_at(&file), "the second one holds it");

    assert_eq!(
        app.library.request_mount(&file, intent),
        MountRequest::Spawn
    );
    land(&mut app, second);
    assert!(app.library.library_at(&file).is_some());
    assert!(app.library.is_mounted_at(&file));
}

#[test]
fn a_library_closed_while_it_was_prepared_is_released() {
    let dir = tempfile::tempdir().unwrap();
    let file = library_in(dir.path(), "lib", Uuid::now_v7());
    let (mut app, _task) = Signex::new();
    let landed = prepare(&mut app, &file);
    app.library.close_library(&file);
    assert!(app.library.is_mounted_at(&file), "still on its way");

    land(&mut app, landed);

    assert!(app.library.library_at(&file).is_none());
    assert!(!app.library.is_mounted_at(&file));
}

/// Open in `app` a project in `dir` whose volume ignores case.
fn open_project_in(app: &mut Signex, dir: &Path) {
    let mut other = app_workspace(&dir.to_string_lossy(), &[]);
    other.document_state.projects[0].case_fold = CaseFold::from_probe(true);
    let opened = std::mem::take(&mut other.document_state.projects);
    app.document_state.projects.extend(opened);
}

#[test]
fn a_library_opened_before_its_project_keeps_its_key() {
    let dir = tempfile::tempdir().unwrap();
    let id = Uuid::now_v7();
    let file = library_in(dir.path(), "board", id);
    let (mut app, _task) = Signex::new();
    let landed = prepare(&mut app, &file);
    land(&mut app, landed);
    let key = folder_key(&file).expect("a key");

    // The project's folder is spelled another way than the library's path.
    open_project_in(&mut app, &dir.path().join("Board"));

    let library = (app.library.mounts)
        .access(id, &asker_of(&app))
        .expect("open");
    assert_eq!(library.key, key);
    assert_eq!(library.list_tables().expect("read"), Vec::<String>::new());
    drop(library);
    let (state, drafts, asker) = library_parts(&mut app);
    state.close_library_with_drafts(&file, drafts, &asker);
    assert!(!app.library.is_mounted_at(&file), "released by its own key");
}

#[test]
fn a_library_spelled_unlike_its_project_is_opened_under_the_projects_folder() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _task) = Signex::new();
    open_project_in(&mut app, &dir.path().join("Board"));
    let file = dir.path().join("board").join("parts.snxlib");

    let library = (app.library.mounts)
        .access_to_open(&file, &asker_of(&app))
        .expect("a key");

    let in_project = dir.path().join("Board").join("parts.snxlib");
    assert_eq!(Some(library.key), folder_key(&in_project));
}

#[test]
fn a_rename_waits_for_a_read_still_running() {
    let dir = tempfile::tempdir().unwrap();
    let id = Uuid::now_v7();
    let file = library_in(dir.path(), "lib", id);
    let mut state = LibraryState::default();
    open_library(&mut state, file.clone()).expect("open");
    let reading = crate::test_adapter::library::as_person(|person| state.mounts.access(id, person));

    let renamed = file.with_file_name("renamed.snxlib");
    let refused = state.relocate_library(&file, &renamed);

    assert!(matches!(refused, Err(LibraryError::Conflict(_))));
    assert!(state.library_at(&file).is_some(), "under its old name");
    drop(reading);
    assert!(state.is_mounted_at(&file));
}

/// A library whose table listing says it was asked, then waits.
struct SlowLibrary {
    inner: FailingListingAdapter,
    asked: Mutex<Sender<()>>,
    answer: Mutex<Receiver<()>>,
}

impl LibraryAdapter for SlowLibrary {
    fn manifest(&self) -> &Manifest {
        self.inner.manifest()
    }

    fn list_tables(&self) -> Result<Vec<String>, LibraryError> {
        let asked = self.asked.lock().expect("asked").send(());
        asked.map_err(|e| LibraryError::Backend(e.to_string()))?;
        let answer = self.answer.lock().expect("answer").recv_timeout(PATIENCE);
        answer.map_err(|e| LibraryError::Backend(e.to_string()))?;
        Ok(Vec::new())
    }
}

#[test]
fn a_slow_store_blocks_no_update_and_its_late_answer_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("slow.snxlib");
    let id = Uuid::now_v7();
    let (asked, was_asked) = channel();
    let (go_on, answer) = channel();
    let slow = SlowLibrary {
        inner: FailingListingAdapter::new(id),
        asked: Mutex::new(asked),
        answer: Mutex::new(answer),
    };
    let (mut app, _task) = Signex::new();
    app.library
        .mount_stub(&file, Box::new(slow))
        .expect("mount");
    let entry = new_entry(&file, &app.library.mounts.get(id).expect("open").library);
    app.library.open_libraries.push(entry);

    let task = refresh_task(&mut app, &file, RefreshFollowUp::Nothing);
    let reading = std::thread::spawn(move || outputs(task));
    was_asked.recv_timeout(PATIENCE).expect("asked");
    let _ = app.update(Message::Library(LibraryMessage::CloseLibrary(file.clone())));

    assert!(!reading.is_finished(), "the answer is still awaited");
    assert!(app.library.library_at(&file).is_none(), "closed meanwhile");
    go_on.send(()).expect("the store still waits");
    let late = reading.join().expect("the read ends");
    assert_eq!(late.len(), 1);
    land(&mut app, late);
    assert!(app.library.library_at(&file).is_none(), "not resurrected");
    assert!(app.library.mounts.get(id).is_none());
}
