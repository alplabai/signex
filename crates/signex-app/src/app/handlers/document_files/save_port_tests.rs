//! A person's Ctrl+S of a sheet of a bound project goes through the document
//! store (write-ledger.md, Stage C): what reaches disk, what stays unsaved,
//! a second Ctrl+S during the write, a lost or overdue answer, a file changed
//! under the sheet or a folder gone, a project whose folder is not bound and
//! its way out, and a save asked while the bind runs. Native adapters, with
//! a store that counts its writes and reads and can drop a reply.
//!
//! A save's task runs only when the test drives it, so what the user does
//! between pressing Ctrl+S and the store's answer is done before the drive.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use iced::Task;
use signex_io::{
    DocumentStore, DocumentWrite, EffectScope, ReadOutcome, Reply, StoreCapabilities, StoreKey,
    WriteOutcome,
};
use signex_io_native::{
    NativeArtifactSink, NativeDocumentStore, NativeJournalReader, NativeJournalSink, NativeRoots,
    ScopedFs,
};

use super::save_port::PortSaveMsg;
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::core::ports::effect::PortSet;
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::NoticeAction;
use crate::app::{FileMsg, Message, ProjectId, Signex};
use crate::persist::{ContentHash, DiskDrift};

/// What the watched store saw, and the writes it is still to drop.
#[derive(Default)]
struct Watch {
    writes: AtomicUsize,
    reads: AtomicUsize,
    drops: AtomicUsize,
    /// While set, a write waits inside the store before it lands.
    held: AtomicBool,
}

struct Watched {
    inner: NativeDocumentStore,
    watch: Arc<Watch>,
}

impl DocumentStore for Watched {
    fn capabilities(&self) -> StoreCapabilities {
        self.inner.capabilities()
    }

    fn write(&self, scope: &EffectScope, write: DocumentWrite, reply: Reply<WriteOutcome>) {
        self.watch.writes.fetch_add(1, Ordering::SeqCst);
        let drops = &self.watch.drops;
        if drops.load(Ordering::SeqCst) > 0 {
            drops.fetch_sub(1, Ordering::SeqCst);
            return drop(reply);
        }
        while self.watch.held.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        self.inner.write(scope, write, reply);
    }

    fn read(&self, scope: &EffectScope, key: StoreKey, reply: Reply<ReadOutcome>) {
        self.watch.reads.fetch_add(1, Ordering::SeqCst);
        self.inner.read(scope, key, reply);
    }
}

/// A project in a folder of its own with its sheet `a.snxsch` open and
/// active, on native ports whose store is watched.
struct Scene {
    app: Signex,
    dir: tempfile::TempDir,
    sheet: PathBuf,
    project: ProjectId,
    watch: Arc<Watch>,
}

impl Drop for Scene {
    fn drop(&mut self) {
        // A failed test must not leave a held write waiting forever.
        self.watch.held.store(false, Ordering::SeqCst);
    }
}

impl Scene {
    fn writes(&self) -> usize {
        self.watch.writes.load(Ordering::SeqCst)
    }

    fn on_disk(&self) -> Vec<u8> {
        std::fs::read(&self.sheet).expect("the sheet file")
    }

    fn is_dirty(&self) -> bool {
        self.app.document_state.is_document_dirty(&self.sheet)
    }
}

/// Open `sheet` in `app` as the active document, its file (written now when
/// absent) recorded as what it was loaded as.
fn open_sheet(app: &mut Signex, sheet: &Path) {
    let mut engine = signex_engine::Engine::new(Default::default()).expect("engine");
    engine.set_path(Some(sheet.to_path_buf()));
    if !sheet.exists() {
        let measure = crate::schematic_runtime::text_width::live_extent_measure();
        let bytes = engine.serialize_with_extents(measure).expect("encode");
        std::fs::write(sheet, bytes).expect("the sheet file");
    }
    let on_disk = std::fs::read(sheet).expect("the sheet file");
    let saves = &mut app.document_state.document_saves;
    saves.set_baseline(sheet.to_path_buf(), ContentHash::of(&on_disk));
    app.document_state
        .engines
        .insert(sheet.to_path_buf(), engine);
    app.document_state.active_path = Some(sheet.to_path_buf());
}

fn watched_ports(watch: &Arc<Watch>) -> PortSet {
    let held = Arc::new(ScopedFs::default());
    let store = Watched {
        inner: NativeDocumentStore::new(Arc::clone(&held)),
        watch: Arc::clone(watch),
    };
    PortSet::default()
        .with_document_store(Box::new(store))
        .with_artifact_sink(Box::new(NativeArtifactSink::new(Arc::clone(&held))))
        .with_journal_sink(Box::new(NativeJournalSink::new(Arc::clone(&held))))
        .with_journal_reader(Box::new(NativeJournalReader::new(Arc::clone(&held))))
        .with_store_roots(Box::new(NativeRoots::new(held)))
}

/// The scene in `dir`, its project not bound.
fn unbound_in(dir: tempfile::TempDir) -> Scene {
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    let watch = Arc::new(Watch::default());
    app.configure_ports(watched_ports(&watch))
        .expect("every required port");
    let sheet = dir.path().join("a.snxsch");
    open_sheet(&mut app, &sheet);
    let project = app.document_state.projects[0].id;
    Scene {
        app,
        dir,
        sheet,
        project,
        watch,
    }
}

fn unbound_scene() -> Scene {
    unbound_in(tempfile::tempdir().expect("a temp folder"))
}

fn scene() -> Scene {
    let mut scene = unbound_scene();
    bound_project(&mut scene.app, scene.dir.path());
    scene
}

/// An edit to the open sheet: its engine's revision moves on.
fn edit(app: &mut Signex, sheet: &Path, id: u128) {
    let wire = signex_types::schematic::Wire {
        uuid: uuid::Uuid::from_u128(id),
        ..Default::default()
    };
    let engine = app.document_state.engines.get_mut(sheet).expect("engine");
    engine
        .execute(signex_engine::Command::PlaceWireSegment { wire })
        .expect("an edit");
    app.document_state.mark_document_dirty(sheet);
}

fn ctrl_s(app: &mut Signex) -> Task<Message> {
    app.update(Message::File(FileMsg::Save))
}

/// What the open sheet encodes as now.
fn encoded(app: &Signex, sheet: &Path) -> Vec<u8> {
    let measure = crate::schematic_runtime::text_width::live_extent_measure();
    (app.document_state.engines[sheet])
        .serialize_with_extents(measure)
        .expect("encode")
        .into_bytes()
}

/// The user saves revision 20 and edits 21 before the store answers: the
/// file holds 20, written by the store; the records hold 20; the sheet stays
/// unsaved with 21; the commit is queued for the person who saved.
#[test]
fn ctrl_s_writes_through_the_store_and_an_edit_during_the_write_stays_unsaved() {
    let mut s = scene();
    s.app.document_state.projects[0].data.enable_git = true;
    edit(&mut s.app, &s.sheet, 20);
    let saved = encoded(&s.app, &s.sheet);
    let task = ctrl_s(&mut s.app);
    edit(&mut s.app, &s.sheet, 21);
    settle(&mut s.app, task);

    assert_eq!(s.writes(), 1, "the store wrote it");
    assert_eq!(s.on_disk(), saved, "revision 20 on disk");
    assert!(s.is_dirty(), "21 stays unsaved");
    let saves = &s.app.document_state.document_saves;
    assert!(!saves.is_saving(&s.sheet));
    assert_eq!(saves.baseline(&s.sheet), Some(ContentHash::of(&saved)));
}

/// The save's commit reads the edit journal's summary as the subject that
/// asked for the save.
#[test]
fn a_saves_commit_carries_the_subject_that_asked() {
    let mut s = scene();
    s.app.document_state.projects[0].data.enable_git = true;
    edit(&mut s.app, &s.sheet, 1);
    let task = ctrl_s(&mut s.app);
    // Only the save: its commit stays queued to be looked at.
    let saved = crate::persist::run_task::outputs(task);
    // Handled without the update's tail, which would start the commit.
    for message in saved {
        if let Message::File(FileMsg::PortSave(ended @ PortSaveMsg::Ended { .. })) = message {
            let _ = s.app.dispatch_port_save(ended);
        }
    }
    let person = s.app.window_subject();
    let commits = &s.app.document_state.pending_git_commits;
    assert!(!commits.is_empty(), "a commit is queued");
    assert!(commits.iter().all(|c| c.asked_by.as_ref() == Some(&person)));
}

/// A second and a third Ctrl+S before the store answers the first wait for
/// it and run once after it, on the sheet as it is then.
#[test]
fn a_second_ctrl_s_during_the_write_runs_after_it() {
    let mut s = scene();
    edit(&mut s.app, &s.sheet, 1);
    let first = ctrl_s(&mut s.app);
    edit(&mut s.app, &s.sheet, 2);
    let second = ctrl_s(&mut s.app);
    let third = ctrl_s(&mut s.app);
    assert_eq!(s.writes(), 0, "nothing ran yet");
    // A clean sheet with no tab drops its engine once saved.
    let last = encoded(&s.app, &s.sheet);
    settle(&mut s.app, Task::batch([first, second, third]));

    assert_eq!(s.writes(), 2, "the queued save ran once, after the first");
    assert_eq!(s.on_disk(), last);
    assert!(!s.is_dirty());
    assert!(!s.app.document_state.document_saves.is_saving(&s.sheet));
}

/// A lost answer: the sheet stays unsaved, the save queued behind it is
/// refused, and the next Ctrl+S reads the file once before it writes.
#[test]
fn after_a_lost_write_the_next_save_reads_the_file_first() {
    let mut s = scene();
    edit(&mut s.app, &s.sheet, 1);
    s.watch.drops.store(1, Ordering::SeqCst);
    let first = ctrl_s(&mut s.app);
    let queued = ctrl_s(&mut s.app);
    settle(&mut s.app, Task::batch([first, queued]));
    assert_eq!(s.writes(), 1, "the queued save was refused");
    assert!(s.is_dirty(), "not saved");
    assert!(!s.app.document_state.document_saves.is_saving(&s.sheet));

    let task = ctrl_s(&mut s.app);
    settle(&mut s.app, task);
    assert_eq!(s.watch.reads.load(Ordering::SeqCst), 1, "one read first");
    assert_eq!(s.writes(), 2);
    assert!(!s.is_dirty(), "then saved");
}

/// Overdue: the save keeps its place and lands when the store answers; the
/// save queued behind it and a further Ctrl+S are refused, not queued.
#[test]
fn an_overdue_save_refuses_the_saves_behind_it() {
    let mut s = scene();
    edit(&mut s.app, &s.sheet, 1);
    let first = ctrl_s(&mut s.app);
    let queued = ctrl_s(&mut s.app);
    let overdue = PortSaveMsg::Overdue {
        path: s.sheet.clone(),
    };
    let _ = s.app.update(overdue.into());
    assert!(
        s.app.document_state.document_saves.is_saving(&s.sheet),
        "the overdue save still holds its place"
    );
    let _ = ctrl_s(&mut s.app);
    assert!(
        s.app.document_view.error_notice.is_some(),
        "refused on the card"
    );
    settle(&mut s.app, Task::batch([first, queued]));
    assert_eq!(s.writes(), 1, "only the first wrote");
    assert!(!s.is_dirty(), "the first landed");
    assert!(!s.app.document_state.document_saves.is_saving(&s.sheet));
}

/// A file another program changed, or a folder gone: today's cards, and
/// nothing written.
#[test]
fn a_changed_file_or_a_missing_folder_gets_todays_card() {
    let mut s = scene();
    edit(&mut s.app, &s.sheet, 1);
    std::fs::write(&s.sheet, b"changed elsewhere").expect("an outside change");
    let task = ctrl_s(&mut s.app);
    settle(&mut s.app, task);
    assert_eq!(s.on_disk(), b"changed elsewhere");
    assert!(s.is_dirty());
    let failure = s.app.document_state.document_saves.failure(&s.sheet);
    let failure = failure.expect("the card's reason").to_string();
    assert!(
        failure.ends_with(DiskDrift::Changed.describe()),
        "{failure}"
    );

    let mut s = scene();
    edit(&mut s.app, &s.sheet, 1);
    std::fs::remove_dir_all(s.dir.path()).expect("the folder goes");
    let task = ctrl_s(&mut s.app);
    settle(&mut s.app, task);
    assert!(!s.dir.path().exists(), "no folder is made");
    assert!(s.is_dirty());
    let failure = s.app.document_state.document_saves.failure(&s.sheet);
    let failure = failure.expect("the card's reason").to_string();
    assert!(
        failure.ends_with(DiskDrift::Missing.describe()),
        "{failure}"
    );
}

/// A project whose folder is not bound: the save is refused with Save
/// Project As on the card, nothing written, the edits kept. The way out
/// works: the copy, opened in a local folder, saves.
#[test]
fn an_unbound_project_is_refused_and_its_copy_saves() {
    let mut s = unbound_scene();
    edit(&mut s.app, &s.sheet, 1);
    let before = s.on_disk();
    let task = ctrl_s(&mut s.app);
    settle(&mut s.app, task);

    assert_eq!(s.on_disk(), before);
    assert!(s.is_dirty(), "edits kept");
    assert_eq!(s.writes(), 0);
    let card = s.app.document_view.error_notice.as_ref().expect("a card");
    assert_eq!(
        card.action,
        Some(NoticeAction::SaveProjectAs { project: s.project })
    );

    // The copy Save Project As writes: the sheet as it is in memory.
    let local = tempfile::tempdir().expect("a local folder");
    std::fs::write(local.path().join("a.snxsch"), encoded(&s.app, &s.sheet)).expect("the copy");
    let mut there = unbound_in(local);
    bound_project(&mut there.app, there.dir.path());
    edit(&mut there.app, &there.sheet, 2);
    let task = ctrl_s(&mut there.app);
    let edited = encoded(&there.app, &there.sheet);
    settle(&mut there.app, task);
    assert_eq!(there.writes(), 1);
    assert!(!there.is_dirty());
    assert_eq!(there.on_disk(), edited);
}

/// A Ctrl+S asked while the project's bind runs waits for the bind, then
/// writes through the store; nothing is written another way meanwhile.
#[test]
fn a_save_asked_while_the_bind_runs_waits_for_it() {
    let mut s = unbound_scene();
    edit(&mut s.app, &s.sheet, 1);
    let before = s.on_disk();
    let bind = s.app.bind_project_root(s.project, s.dir.path());
    let task = ctrl_s(&mut s.app);
    assert_eq!(s.on_disk(), before, "nothing yet");
    assert!(s.app.document_view.error_notice.is_none(), "not refused");
    settle(&mut s.app, Task::batch([bind, task]));
    assert_eq!(s.writes(), 1);
    assert!(!s.is_dirty());
}

/// A sink save of the sheet (Save All, an agent's save) lands while a
/// Ctrl+S waits for the file: our own write is no outside change, so the
/// Ctrl+S lands its bytes with no "changed on disk" card.
#[test]
fn a_ctrl_s_behind_our_own_sink_save_lands_without_a_card() {
    let mut s = scene();
    edit(&mut s.app, &s.sheet, 1);
    let sink = (s.app.begin_schematic_save(s.sheet.clone(), None)).expect("a sink save");
    edit(&mut s.app, &s.sheet, 2);
    let last = encoded(&s.app, &s.sheet);
    let store = ctrl_s(&mut s.app);
    // The sink write lands first; its completion is handled after.
    let sink_done = crate::persist::run_task::outputs(sink);
    settle(&mut s.app, store);
    for message in sink_done {
        let _ = s.app.update(message);
    }

    assert_eq!(s.writes(), 1, "the store wrote");
    assert_eq!(s.on_disk(), last, "the last bytes are on disk");
    let saves = &s.app.document_state.document_saves;
    assert_eq!(saves.failure(&s.sheet), None, "no card");
    assert!(!s.is_dirty());
}

/// An old sheet rename issued while a store save of the sheet holds its
/// place waits for the save: the old file is not written back (write-ledger
/// Stage C, M1).
#[test]
fn a_sheet_rename_during_a_store_save_waits_for_it() {
    use crate::app::{RenameDialogState, RenameMsg};

    let mut s = scene();
    edit(&mut s.app, &s.sheet, 1);
    s.watch.held.store(true, Ordering::SeqCst);
    let save = ctrl_s(&mut s.app);
    let saving = std::thread::spawn(move || crate::persist::run_task::outputs(save));
    let barrier = s.app.document_state.document_saves.barrier();
    let watch = Arc::clone(&s.watch);
    let releaser = std::thread::spawn(move || {
        let waited = std::panic::catch_unwind(|| barrier.until_waiting(1)).is_ok();
        watch.held.store(false, Ordering::SeqCst);
        waited
    });
    let renamed = s.dir.path().join("b.snxsch");
    s.app.ui_state.rename_dialog = Some(Box::new(RenameDialogState {
        project_id: None,
        target_path: s.sheet.clone(),
        tree_path: vec![0],
        buffer: "b.snxsch".to_string(),
        error: None,
        is_project_rename: false,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }));
    let rename = s.app.update(Message::Rename(RenameMsg::Submit));
    settle(&mut s.app, rename);
    assert!(releaser.join().expect("the releaser"), "the rename waited");
    for message in saving.join().expect("the save") {
        let _ = s.app.update(message);
    }

    assert!(
        !s.sheet.exists(),
        "the save did not write the old name back"
    );
    assert!(renamed.exists());
}
