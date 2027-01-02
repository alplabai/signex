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
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use iced::Task;
use signex_io::{
    ChangeOutcome, DocumentStore, DocumentWrite, EffectScope, ListOutcome, Made, OperationOutcome,
    OriginClass, ReadOutcome, RemoveEntry, Reply, RetargetEntry, StoreCapabilities, StoreKey,
    WriteOutcome,
};
use signex_io_native::{
    NativeArtifactSink, NativeDocumentStore, NativeJournalReader, NativeJournalSink, NativeRoots,
    NativeVersionHistory, NativeVersionRecorder, ScopedFs,
};

use super::save_port::PortSaveMsg;
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::core::ports::effect::PortSet;
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::NoticeAction;
use crate::app::{FileMsg, Message, ProjectId, RenameDialogState, RenameMsg, Signex};
use crate::persist::{ContentHash, DiskDrift};

/// What the watched store saw, and the writes it is still to drop.
#[derive(Default)]
pub(crate) struct Watch {
    pub(super) writes: AtomicUsize,
    pub(super) reads: AtomicUsize,
    pub(super) drops: AtomicUsize,
    /// Writes that go through before `drops` counts: a run that fails
    /// part-way.
    pub(super) passes: AtomicUsize,
    /// Writes still to land on disk whose answer is then dropped.
    pub(super) lands_then_drops: AtomicUsize,
    /// While set, a write waits inside the store before it lands.
    pub(super) held: AtomicBool,
    /// Who each write's scope was stamped for.
    pub(crate) writers: Mutex<Vec<OriginClass>>,
    /// Who each take-back's scope was stamped for.
    pub(crate) takers: Mutex<Vec<OriginClass>>,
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
        let mut writers = self.watch.writers.lock().expect("the writers");
        writers.push(scope.origin().clone());
        drop(writers);
        let (passes, drops) = (&self.watch.passes, &self.watch.drops);
        if passes.load(Ordering::SeqCst) > 0 {
            passes.fetch_sub(1, Ordering::SeqCst);
        } else if drops.load(Ordering::SeqCst) > 0 {
            drops.fetch_sub(1, Ordering::SeqCst);
            return drop(reply);
        }
        let landed = &self.watch.lands_then_drops;
        if landed.load(Ordering::SeqCst) > 0 {
            landed.fetch_sub(1, Ordering::SeqCst);
            self.inner.write(scope, write, Reply::new(|_| {}));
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

    fn list(&self, scope: &EffectScope, folder: StoreKey, reply: Reply<ListOutcome>) {
        self.inner.list(scope, folder, reply);
    }

    fn make_folder(&self, scope: &EffectScope, folder: StoreKey, reply: Reply<ChangeOutcome>) {
        self.inner.make_folder(scope, folder, reply);
    }

    fn take_back(&self, scope: &EffectScope, made: Made, reply: Reply<ChangeOutcome>) {
        let mut takers = self.watch.takers.lock().expect("the takers");
        takers.push(scope.origin().clone());
        drop(takers);
        self.inner.take_back(scope, made, reply);
    }

    fn retarget_entry(
        &self,
        scope: &EffectScope,
        retarget: RetargetEntry,
        reply: Reply<OperationOutcome>,
    ) {
        self.inner.retarget_entry(scope, retarget, reply);
    }

    fn remove_entry(
        &self,
        scope: &EffectScope,
        removal: RemoveEntry,
        reply: Reply<OperationOutcome>,
    ) {
        self.inner.remove_entry(scope, removal, reply);
    }
}

/// A project in a folder of its own with its sheet `a.snxsch` open and
/// active, on native ports whose store is watched.
pub(super) struct Scene {
    pub(super) app: Signex,
    pub(super) dir: tempfile::TempDir,
    pub(super) sheet: PathBuf,
    pub(super) project: ProjectId,
    pub(super) watch: Arc<Watch>,
}

impl Drop for Scene {
    fn drop(&mut self) {
        // A failed test must not leave a held write waiting forever.
        self.watch.held.store(false, Ordering::SeqCst);
    }
}

impl Scene {
    pub(super) fn writes(&self) -> usize {
        self.watch.writes.load(Ordering::SeqCst)
    }

    pub(super) fn on_disk(&self) -> Vec<u8> {
        std::fs::read(&self.sheet).expect("the sheet file")
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.app.document_state.is_document_dirty(&self.sheet)
    }
}

/// Open `sheet` in `app` as the active document, its file (written now when
/// absent) recorded as what it was loaded as.
pub(super) fn open_sheet(app: &mut Signex, sheet: &Path) {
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

/// Give `sheet` a tab, as a sheet the user saves twice has: a clean sheet
/// with no tab is let go after its save.
pub(super) fn with_tab(app: &mut Signex, sheet: &Path) {
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "a".into(),
        path: sheet.to_path_buf(),
        project_id: None,
        kind: crate::app::TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
}

pub(crate) fn watched_ports(watch: &Arc<Watch>) -> PortSet {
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
        .with_personal_store(Box::new(signex_io_memory::MemoryPersonalStore::new()))
        .with_recovery_store(crate::configure::native::persons_recovery_store())
        .with_library_store(crate::configure::native::library_store())
        .with_version_history(Box::new(NativeVersionHistory::new(Arc::clone(&held))))
        .with_version_recorder(Box::new(NativeVersionRecorder::new(Arc::clone(&held))))
        .with_store_roots(Box::new(NativeRoots::new(held)))
}

/// The scene in `dir`, its project not bound.
pub(super) fn unbound_in(dir: tempfile::TempDir) -> Scene {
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

pub(super) fn unbound_scene() -> Scene {
    unbound_in(tempfile::tempdir().expect("a temp folder"))
}

pub(super) fn scene() -> Scene {
    let mut scene = unbound_scene();
    bound_project(&mut scene.app, scene.dir.path());
    scene
}

/// An edit to the open sheet: its engine's revision moves on.
pub(super) fn edit(app: &mut Signex, sheet: &Path, id: u128) {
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

/// The user renames `target` (a sheet, or with `project` the project file)
/// to `name` in the Rename dialog.
pub(super) fn rename(app: &mut Signex, target: &Path, name: &str, project: bool) -> Task<Message> {
    app.ui_state.rename_dialog = Some(Box::new(RenameDialogState {
        project_id: None,
        target_path: target.to_path_buf(),
        tree_path: vec![0],
        buffer: name.to_string(),
        error: None,
        is_project_rename: project,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }));
    app.update(Message::Rename(RenameMsg::Submit))
}

pub(super) fn ctrl_s(app: &mut Signex) -> Task<Message> {
    app.update(Message::File(FileMsg::Save))
}

/// What the open sheet encodes as now.
pub(super) fn encoded(app: &Signex, sheet: &Path) -> Vec<u8> {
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
    let commits = &s.app.document_state.version_queue.queued();
    assert!(!commits.is_empty(), "a commit is queued");
    assert!(commits.iter().all(|c| c.asked_by.as_ref() == Some(&person)));
}

/// An agent's `save_document` of a project sheet writes through the store
/// as the agent, and its commit carries the agent, not the window's person.
#[test]
fn an_agents_save_writes_through_the_store_as_the_agent() {
    let mut s = scene();
    s.app.document_state.projects[0].data.enable_git = true;
    edit(&mut s.app, &s.sheet, 1);
    let last = encoded(&s.app, &s.sheet);
    let sheet = s.sheet.clone();
    let agent = crate::app::agent::Origin::agent(None);
    let task = s
        .app
        .with_origin(agent.clone(), |app| app.begin_document_path_save(&sheet))
        .expect("the save starts");
    for message in crate::persist::run_task::outputs(task) {
        if let Message::File(FileMsg::PortSave(ended @ PortSaveMsg::Ended { .. })) = message {
            let _ = s.app.dispatch_port_save(ended);
        }
    }

    assert_eq!(s.writes(), 1, "the store wrote");
    assert_eq!(s.on_disk(), last);
    let asker = s.app.subject_of(&agent);
    assert_ne!(asker, s.app.window_subject());
    let commits = &s.app.document_state.version_queue.queued();
    assert!(!commits.is_empty(), "a commit is queued");
    assert!(commits.iter().all(|c| c.asked_by.as_ref() == Some(&asker)));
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

/// A save lands, then a later save lands but its answer is lost. The next
/// Ctrl+S finds the lost write's bytes on disk and saves on top of them
/// with no "changed on disk" card: the first save's bytes no longer
/// describe the file.
#[test]
fn a_save_after_a_landed_but_lost_write_lands_without_a_card() {
    let mut s = scene();
    with_tab(&mut s.app, &s.sheet);
    edit(&mut s.app, &s.sheet, 1);
    let task = ctrl_s(&mut s.app);
    settle(&mut s.app, task);
    assert!(!s.is_dirty(), "the first save landed");

    edit(&mut s.app, &s.sheet, 2);
    let carried = encoded(&s.app, &s.sheet);
    s.watch.lands_then_drops.store(1, Ordering::SeqCst);
    let task = ctrl_s(&mut s.app);
    settle(&mut s.app, task);
    assert_eq!(s.on_disk(), carried, "the lost write landed");
    assert!(s.is_dirty(), "its answer was lost");

    edit(&mut s.app, &s.sheet, 3);
    let last = encoded(&s.app, &s.sheet);
    let task = ctrl_s(&mut s.app);
    settle(&mut s.app, task);
    let saves = &s.app.document_state.document_saves;
    assert_eq!(saves.failure(&s.sheet), None, "no card");
    assert_eq!(s.on_disk(), last, "the last bytes are on disk");
    assert!(!s.is_dirty());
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

/// A file another program changed, a file deleted, or its folder gone: the
/// card of each (a gone folder's offers no Re-create, #1828), and nothing
/// written.
#[test]
fn a_changed_file_a_deleted_file_or_a_gone_folder_gets_its_card() {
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
    std::fs::remove_file(&s.sheet).expect("the file goes");
    let task = ctrl_s(&mut s.app);
    settle(&mut s.app, task);
    assert!(!s.sheet.exists(), "not re-created unasked");
    assert!(s.is_dirty());
    let failure = s.app.document_state.document_saves.failure(&s.sheet);
    let failure = failure.expect("the card's reason").to_string();
    assert!(
        failure.ends_with(DiskDrift::Missing.describe()),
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
        failure.ends_with(DiskDrift::FolderMissing.describe()),
        "{failure}"
    );

    // Save As onto the sheet's own file: the same card.
    let mut s = scene();
    with_tab(&mut s.app, &s.sheet);
    edit(&mut s.app, &s.sheet, 1);
    std::fs::remove_dir_all(s.dir.path()).expect("the folder goes");
    let task = s.app.save_active_document_as(&s.sheet, s.sheet.clone());
    settle(&mut s.app, task.expect("begun"));
    assert!(!s.dir.path().exists(), "no folder is made");
    assert!(s.is_dirty());
    let failure = s.app.document_state.document_saves.failure(&s.sheet);
    let failure = failure.expect("the card's reason").to_string();
    assert!(
        failure.ends_with(DiskDrift::FolderMissing.describe()),
        "{failure}"
    );
}

/// The project folder replaced at its path (moved away, a new one made
/// there) after it was bound: nothing is written into either folder, and
/// the reason says the edits are kept and to open the project again.
#[test]
fn a_project_folder_replaced_at_its_path_is_not_written_into() {
    let mut s = scene();
    let before = s.on_disk();
    edit(&mut s.app, &s.sheet, 1);
    let elsewhere = tempfile::tempdir().expect("a temp folder");
    let away = elsewhere.path().join("away");
    std::fs::rename(s.dir.path(), &away).expect("moved away");
    std::fs::create_dir(s.dir.path()).expect("a new folder at the path");
    std::fs::write(&s.sheet, b"the new folder's file").expect("a file there");
    let task = ctrl_s(&mut s.app);
    settle(&mut s.app, task);

    assert_eq!(s.on_disk(), b"the new folder's file");
    let moved = std::fs::read(away.join("a.snxsch")).expect("the moved file");
    assert_eq!(moved, before);
    assert!(s.is_dirty());
    let failure = s.app.document_state.document_saves.failure(&s.sheet);
    let failure = failure.expect("the reason").to_string();
    assert!(failure.contains("your edits are kept"), "{failure}");
    assert!(failure.contains("open the project again"), "{failure}");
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

/// A Save All's write of the sheet lands while a Ctrl+S waits for the file:
/// our own write is no outside change, so the Ctrl+S lands its bytes with no
/// "changed on disk" card.
#[test]
fn a_ctrl_s_behind_a_save_all_lands_without_a_card() {
    let mut s = scene();
    edit(&mut s.app, &s.sheet, 1);
    let paths = [s.sheet.clone()];
    let next = crate::app::contracts::SaveAllNext::Nothing;
    let save_all = s.app.begin_save_all("Save All", &paths, &[], next);
    edit(&mut s.app, &s.sheet, 2);
    let last = encoded(&s.app, &s.sheet);
    let behind = ctrl_s(&mut s.app);
    settle(&mut s.app, Task::batch([save_all, behind]));

    assert_eq!(s.writes(), 2, "the Ctrl+S ran after the Save All's write");
    assert_eq!(s.on_disk(), last, "the last bytes are on disk");
    assert_eq!(s.app.document_view.error_notice, None, "no card");
    assert!(!s.is_dirty());
}

/// The first save's write is on disk but its completion is still to be
/// handled when the disk check looks and the person saves again: our own
/// write is no outside change, so no card comes and the last bytes land.
#[test]
fn our_landed_write_is_no_outside_change_before_its_completion() {
    let mut s = scene();
    with_tab(&mut s.app, &s.sheet);
    edit(&mut s.app, &s.sheet, 1);
    let first = encoded(&s.app, &s.sheet);
    let landed = crate::persist::run_task::outputs(ctrl_s(&mut s.app));
    assert_eq!(s.on_disk(), first, "landed, its completion not handled");

    let poll = s.app.start_document_disk_poll();
    settle(&mut s.app, poll);
    assert_eq!(s.app.document_view.error_notice, None, "no card");
    edit(&mut s.app, &s.sheet, 2);
    let last = encoded(&s.app, &s.sheet);
    let second = ctrl_s(&mut s.app);
    for message in landed {
        let task = s.app.update(message);
        settle(&mut s.app, task);
    }
    settle(&mut s.app, second);

    assert_eq!(s.writes(), 2);
    assert_eq!(s.on_disk(), last, "the last bytes are on disk");
    assert_eq!(s.app.document_view.error_notice, None, "no card");
    assert!(!s.is_dirty());
}

/// An old sheet rename issued while a store save of the sheet holds its
/// place waits for the save: the old file is not written back (write-ledger
/// Stage C, M1).
#[test]
fn a_sheet_rename_during_a_store_save_waits_for_it() {
    let mut s = scene();
    edit(&mut s.app, &s.sheet, 1);
    s.watch.held.store(true, Ordering::SeqCst);
    let save = ctrl_s(&mut s.app);
    let saving = std::thread::spawn(move || crate::persist::run_task::outputs(save));
    let renamed = s.dir.path().join("b.snxsch");
    let rename = rename(&mut s.app, &s.sheet, "b.snxsch", false);
    settle(&mut s.app, rename);
    assert!(s.sheet.exists() && !renamed.exists(), "the rename waits");
    s.watch.held.store(false, Ordering::SeqCst);
    for message in saving.join().expect("the save") {
        let task = s.app.update(message);
        settle(&mut s.app, task);
    }

    assert!(
        !s.sheet.exists(),
        "the save did not write the old name back"
    );
    assert!(renamed.exists());
}

/// Saved, renamed, saved under the new name, renamed back, saved: the next
/// save expects the file's last save, not the first save's bytes still
/// recorded under the old name.
#[test]
fn a_save_after_renaming_away_and_back_lands_without_a_card() {
    let mut s = scene();
    with_tab(&mut s.app, &s.sheet);
    let b = s.dir.path().join("b.snxsch");
    edit(&mut s.app, &s.sheet, 1);
    let task = ctrl_s(&mut s.app);
    settle(&mut s.app, task);
    let task = rename(&mut s.app, &s.sheet, "b.snxsch", false);
    settle(&mut s.app, task);
    edit(&mut s.app, &b, 2);
    let task = ctrl_s(&mut s.app);
    settle(&mut s.app, task);
    let task = rename(&mut s.app, &b, "a.snxsch", false);
    settle(&mut s.app, task);
    edit(&mut s.app, &s.sheet, 3);
    let last = encoded(&s.app, &s.sheet);
    let task = ctrl_s(&mut s.app);
    settle(&mut s.app, task);

    let saves = &s.app.document_state.document_saves;
    assert_eq!(saves.failure(&s.sheet), None, "no card");
    assert_eq!(s.on_disk(), last, "the last bytes are on disk");
    assert!(!s.is_dirty());
}

/// Ctrl+S, an edit, Ctrl+S again, then a sheet rename, all while the first
/// write runs: the save queued before the rename keeps its place and lands
/// under the old name before the rename moves the file (write-ledger M1).
#[test]
fn a_save_queued_before_a_rename_lands_before_the_rename() {
    let mut s = scene();
    edit(&mut s.app, &s.sheet, 1);
    s.watch.held.store(true, Ordering::SeqCst);
    let first = ctrl_s(&mut s.app);
    edit(&mut s.app, &s.sheet, 2);
    let last = encoded(&s.app, &s.sheet);
    let queued = ctrl_s(&mut s.app);
    let renamed = s.dir.path().join("b.snxsch");
    let renaming = rename(&mut s.app, &s.sheet, "b.snxsch", false);
    settle(&mut s.app, renaming);
    s.watch.held.store(false, Ordering::SeqCst);
    let mut next = vec![queued];
    for message in crate::persist::run_task::outputs(first) {
        next.push(s.app.update(message));
    }
    assert!(
        !s.app.held_path_ops.is_empty(),
        "the rename waits for the queued save"
    );
    settle(&mut s.app, Task::batch(next));

    assert_eq!(s.writes(), 2, "both saves wrote");
    assert_eq!(std::fs::read(&renamed).expect("the renamed file"), last);
    assert!(!s.sheet.exists());
    let saves = &s.app.document_state.document_saves;
    assert_eq!(saves.failure(&s.sheet), None, "nothing refused");
    assert!(!s.app.document_state.is_document_dirty(&renamed));
}

/// Quit asked while a save waits behind a running write: quit's wait
/// for document saves holds until that save has landed too.
#[test]
fn quit_waits_for_a_save_queued_behind_a_running_write() {
    let mut s = scene();
    edit(&mut s.app, &s.sheet, 1);
    s.watch.held.store(true, Ordering::SeqCst);
    let first = ctrl_s(&mut s.app);
    edit(&mut s.app, &s.sheet, 2);
    let last = encoded(&s.app, &s.sheet);
    let queued = ctrl_s(&mut s.app);
    let quit = s.app.wait_for_document_saves_then(Task::none());
    let quitting = std::thread::spawn(move || crate::persist::run_task::outputs(quit));
    s.watch.held.store(false, Ordering::SeqCst);
    let mut next = vec![queued];
    for message in crate::persist::run_task::outputs(first) {
        next.push(s.app.update(message));
    }
    assert!(
        !quitting.is_finished(),
        "the quit waits for the queued save"
    );
    settle(&mut s.app, Task::batch(next));
    quitting.join().expect("the quit's wait");

    assert_eq!(s.writes(), 2);
    assert_eq!(s.on_disk(), last, "the queued save landed");
    assert!(!s.is_dirty());
}

/// A sheet discarded while a save waits behind its running write: the
/// waiting save goes with it, so no card is raised for the closed sheet
/// and nothing is left waiting.
#[test]
fn a_discarded_sheet_drops_its_waiting_save() {
    let mut s = scene();
    edit(&mut s.app, &s.sheet, 1);
    s.watch.held.store(true, Ordering::SeqCst);
    let first = ctrl_s(&mut s.app);
    edit(&mut s.app, &s.sheet, 2);
    let queued = ctrl_s(&mut s.app);
    // What discarding the sheet's edits does to its records.
    let sheet = s.sheet.clone();
    let documents = &mut s.app.document_state;
    documents.document_saves.forget_where(|path| path == sheet);
    documents.document_saves.forget_disk_records(&sheet);
    documents.remove_engine(&sheet);
    documents.clear_document_dirty(&sheet);
    s.watch.held.store(false, Ordering::SeqCst);
    settle(&mut s.app, Task::batch([first, queued]));

    assert_eq!(s.writes(), 1, "the waiting save did not run");
    assert_eq!(s.app.document_view.error_notice, None, "no card");
    let saves = &s.app.document_state.document_saves;
    assert!(!saves.is_any_saving(), "nothing is left waiting");
}

/// Ctrl+S twice, then the tab closed while the first write runs: that write
/// saves the sheet and lets it go, so the waiting save has nothing left to
/// write. It ends without a failure card.
#[test]
fn a_waiting_save_of_a_sheet_closed_and_saved_ends_without_a_card() {
    let mut s = scene();
    edit(&mut s.app, &s.sheet, 1);
    let last = encoded(&s.app, &s.sheet);
    s.watch.held.store(true, Ordering::SeqCst);
    let first = ctrl_s(&mut s.app);
    let queued = ctrl_s(&mut s.app);
    let closed = s.app.close_tab_parking_dirty(0);
    s.watch.held.store(false, Ordering::SeqCst);
    settle(&mut s.app, Task::batch([first, queued, closed]));

    assert_eq!(s.on_disk(), last, "the first write saved the sheet");
    assert!(!s.is_dirty());
    assert_eq!(s.app.document_view.error_notice, None, "no card");
    let saves = &s.app.document_state.document_saves;
    assert_eq!(saves.failure(&s.sheet), None, "no failure recorded");
    assert!(!saves.is_any_saving(), "nothing is left waiting");
}

/// Ctrl+S on a sheet of a project whose folder is being renamed is refused
/// before anything is written; the sheet stays unsaved.
#[test]
fn ctrl_s_during_a_project_folder_rename_is_refused() {
    let mut s = scene();
    edit(&mut s.app, &s.sheet, 1);
    s.app
        .document_state
        .project_folder_renames
        .insert(s.project);
    let task = ctrl_s(&mut s.app);
    settle(&mut s.app, task);

    assert_eq!(s.writes(), 0);
    assert!(s.is_dirty());
    assert!(
        s.app.document_view.error_notice.is_some(),
        "refused on the card"
    );
}

/// A scene whose project folder `Foo` is named after its project file
/// `Foo.snxprj`, as a project folder rename needs; the folder is returned.
pub(super) fn foo_scene() -> (Scene, PathBuf) {
    let root = tempfile::tempdir().expect("a temp folder");
    let folder = root.path().join("Foo");
    std::fs::create_dir(&folder).expect("the project folder");
    let mut app = app_workspace(&folder.to_string_lossy(), &["a.snxsch"]);
    let file = folder.join("Foo.snxprj");
    let project = &mut app.document_state.projects[0];
    project.path = file.clone();
    project.data.name = "Foo".to_string();
    signex_types::project::write_project(&file, &project.data).expect("the project file");
    let watch = Arc::new(Watch::default());
    app.configure_ports(watched_ports(&watch))
        .expect("every required port");
    let sheet = folder.join("a.snxsch");
    open_sheet(&mut app, &sheet);
    let (_, project) = bound_project(&mut app, &folder);
    let scene = Scene {
        app,
        dir: root,
        sheet,
        project,
        watch,
    };
    (scene, folder)
}

/// A project folder rename asked while a store save of one of its sheets
/// runs is refused with the reason; the save lands and the folder stays.
#[test]
fn a_folder_rename_during_a_store_save_is_refused() {
    let (mut s, folder) = foo_scene();
    edit(&mut s.app, &s.sheet, 1);
    s.watch.held.store(true, Ordering::SeqCst);
    let save = ctrl_s(&mut s.app);
    let saving = std::thread::spawn(move || crate::persist::run_task::outputs(save));
    let task = rename(&mut s.app, &folder.join("Foo.snxprj"), "Bar", true);
    settle(&mut s.app, task);
    let dialog = s.app.ui_state.rename_dialog.as_ref();
    let error = dialog.and_then(|dialog| dialog.error.clone());
    let error = error.expect("the reason in the dialog");
    assert!(error.contains("A save is still running"), "{error}");
    s.watch.held.store(false, Ordering::SeqCst);
    for message in saving.join().expect("the save") {
        let _ = s.app.update(message);
    }

    assert!(folder.exists(), "the folder stays");
    assert!(!s.dir.path().join("Bar").exists());
    assert!(!s.is_dirty(), "the save landed");
}

/// A project folder that is not bound renames nothing, as it saves nothing,
/// and the dialog says why (#4025).
#[test]
fn a_sheet_of_an_unbound_project_folder_is_not_renamed() {
    let mut s = unbound_scene();
    let renaming = rename(&mut s.app, &s.sheet, "b.snxsch", false);
    settle(&mut s.app, renaming);

    let dialog = s.app.ui_state.rename_dialog.as_ref();
    let said = dialog.and_then(|d| d.error.clone()).unwrap_or_default();
    assert!(said.contains("is not bound for writing"), "{said}");
    assert!(s.sheet.exists(), "nothing moved");
}

/// The project file keeps its name there too.
#[test]
fn the_project_file_of_an_unbound_project_folder_is_not_renamed() {
    let mut s = unbound_scene();
    let project_file = s.app.document_state.projects[0].path.clone();
    let renaming = rename(&mut s.app, &project_file, "other", true);
    settle(&mut s.app, renaming);

    let dialog = s.app.ui_state.rename_dialog.as_ref();
    let said = dialog.and_then(|d| d.error.clone()).unwrap_or_default();
    assert!(said.contains("is not bound for writing"), "{said}");
    assert_eq!(s.app.document_state.projects[0].path, project_file);
}

/// As a rename: nothing is deleted there, the reason is on the card, and the
/// sheet's tab stays open.
#[test]
fn a_sheet_of_an_unbound_project_folder_is_not_deleted() {
    let mut s = unbound_scene();
    with_tab(&mut s.app, &s.sheet);
    s.app.ui_state.remove_dialog = Some(crate::app::RemoveDialogState {
        target_path: s.sheet.clone(),
        tree_path: vec![0],
        project_id: Some(s.project),
        display_name: "a.snxsch".into(),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: false,
        choice: None,
    });
    let delete = crate::app::RemoveMsg::Confirm(crate::app::RemoveChoice::DeleteFile);
    let deleting = s.app.update(Message::Remove(delete));
    settle(&mut s.app, deleting);

    let notice = s.app.document_view.error_notice.as_ref().expect("the card");
    let said = signex_i18n::RenderTranslatable::render_en_us(&notice.detail);
    assert!(said.contains("is not bound for writing"), "{said}");
    assert!(s.sheet.exists(), "nothing was deleted");
    let tabs = &s.app.document_state.tabs;
    assert!(tabs.iter().any(|tab| tab.path == s.sheet), "the tab stays");
}
