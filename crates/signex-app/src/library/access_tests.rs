//! What the store holds open follows what the app holds open, each library
//! is asked by the key it was opened under, and a slow store blocks nothing.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use signex_library::picture_asset::PictureFile;
use signex_library::{Footprint, FootprintFile, LibraryAdapter, SimKind, SymbolFile};
use signex_types::project::{LibraryEntry, LibraryEntryKind};

use super::*;
use crate::app::root_binding::folder_key;
use crate::app::{CaseFold, Message, app_workspace};
use crate::library::LibraryMessage;
use crate::library::commands::{PendingLibrarySpec, create_pending_library, open_library};
use crate::library::mount::{MountIntent, MountRequest, new_entry, spawn_pending_mounts};
use crate::library::refresh::{RefreshFollowUp, refresh_task};
use crate::library::test_adapters::FailingListingAdapter;
use crate::persist::run_task::outputs;
use crate::test_adapter::library::bytes_under;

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
fn a_dot_dot_in_a_library_path_leads_to_the_folder_it_names() {
    let dir = tempfile::tempdir().unwrap();
    let board = dir.path().join("Board");
    let (mut app, _task) = Signex::new();
    open_project_in(&mut app, &board);
    let key_of = |path: PathBuf| {
        let access = (app.library.mounts).access_to_open(&path, &asker_of(&app));
        Some(access.expect("a key").key)
    };

    let inside = board.join("libs").join("..").join("parts.snxlib");
    assert_eq!(key_of(inside), folder_key(&board.join("parts.snxlib")));
    let outside = board.join("..").join("other").join("parts.snxlib");
    let beside = dir.path().join("other").join("parts.snxlib");
    assert_eq!(key_of(outside), folder_key(&beside));
}

/// A library opened by hand under one spelling of its path, then opened under
/// another by `open`, for the project that lists it so: a row is written and
/// read.
fn opened_again_by_its_project(open: fn(&mut Signex, &Path)) {
    let dir = tempfile::tempdir().unwrap();
    let id = Uuid::now_v7();
    let file = library_in(dir.path(), "", id);
    std::fs::create_dir(dir.path().join("libs")).expect("a folder");
    let by_hand = dir.path().join("libs").join("..").join("parts.snxlib");
    let (mut app, _task) = Signex::new();
    open_library(&mut app.library, by_hand.clone()).expect("open");
    open_project_in(&mut app, dir.path());
    let listed = LibraryEntry {
        path: "parts.snxlib".into(),
        kind: LibraryEntryKind::ProjectLocal,
        library_id: Some(id),
        unknown: Default::default(),
    };
    let project = app.document_state.projects.last_mut().expect("the project");
    project.data.libraries.push(listed);

    open(&mut app, &file);

    assert!(app.library.library_at(&by_hand).is_none(), "replaced");
    assert!(app.library.library_at(&file).is_some());
    let library = (app.library.mounts).access_to_write(id, &asker_of(&app), None);
    let library = library.expect("open");
    let row = crate::library::component_preview::test_row();
    let row_id = RowId::from_uuid(row.row_id);
    library.create_empty_table("R", "a table").expect("a table");
    library.insert_row("R", row, "a row").expect("written");
    assert!(library.read_row("R", row_id).is_ok(), "and read");
}

#[test]
fn a_library_mounted_for_its_project_under_another_spelling_stays_open() {
    opened_again_by_its_project(|app, file| {
        let landed = prepare(app, file);
        land(app, landed);
    });
}

#[test]
fn a_library_opened_at_once_for_its_project_under_another_spelling_stays_open() {
    opened_again_by_its_project(|app, file| {
        let (state, drafts, asker) = library_parts(app);
        let listed = [file.to_path_buf()];
        state
            .open_library_among_with_drafts(file.to_path_buf(), &listed, drafts, &asker)
            .expect("opened");
    });
}

/// A relative entry of the shared or global list opens from the working
/// directory.
#[cfg(unix)]
#[test]
fn a_relative_library_path_opens_from_the_working_directory() {
    let dir = tempfile::tempdir().unwrap();
    let id = Uuid::now_v7();
    let file = library_in(dir.path(), "lib", id);
    let here = std::env::current_dir().expect("a working directory");
    let up: PathBuf = here.components().skip(1).map(|_| "..").collect();
    let relative = up.join(file.strip_prefix("/").expect("absolute"));
    assert!(relative.is_relative());
    let mut state = LibraryState::default();

    open_library(&mut state, relative.clone()).expect("open");

    let library = state.stored(id).expect("open");
    assert_eq!(library.library_classes(), Vec::new());
    assert!(state.is_mounted_at(&relative));
}

#[test]
fn no_write_reaches_a_read_only_library() {
    let dir = tempfile::tempdir().unwrap();
    let id = Uuid::now_v7();
    let file = library_in(dir.path(), "lib", id);
    let mut state = LibraryState::default();
    // As the bundled stock library: open for writing in the store.
    state.open_library_read_only(file.clone()).expect("open");
    let before = bytes_under(dir.path());
    let row = crate::library::component_preview::test_row();
    let (symbol, footprint) = (Symbol::empty("S"), Footprint::empty("F"));
    let picture: PictureFile = ("assets/images/a.png".into(), Arc::from(&b"png"[..]));

    let library = crate::test_adapter::library::as_person(|person| {
        state.mounts.access_to_write(id, person, None)
    })
    .expect("open");
    let row_id = RowId::from_uuid(row.row_id);
    let refused = [
        library.insert_row("R", row.clone(), "m"),
        library
            .update_row_with_assets("R", row.clone(), "m", &[])
            .map(drop),
        library.delete_row("R", row_id, None, "m"),
        library.insert_part(
            "R",
            row,
            SymbolFile::from_symbol(symbol.clone()),
            FootprintFile::from_footprint(footprint),
            "m",
        ),
        library.create_empty_table("T", "m"),
        library.rename_table("R", "T", "m"),
        library.delete_empty_table("R", "m"),
        library.save_symbol(symbol, "m"),
        library.save_sim(SimModel::empty("M", SimKind::Ngspice), "m"),
        library.store_pictures(vec![picture], "m").map(drop),
        library.commit_pending("m").map(drop),
    ];
    drop(library);
    let renamed = state.relocate_library(&file, &file.with_file_name("renamed.snxlib"));

    for (index, refused) in refused.into_iter().chain([renamed]).enumerate() {
        assert!(
            matches!(refused, Err(LibraryError::ReadOnly { .. })),
            "write {index}: {refused:?}"
        );
    }
    assert_eq!(bytes_under(dir.path()), before);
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
