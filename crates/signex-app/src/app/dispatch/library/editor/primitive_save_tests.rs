//! #859 — symbol / footprint container saves run off the UI thread.

use signex_i18n::RenderTranslatable;
use std::path::{Path, PathBuf};

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, Signex, SymbolDocument, TabInfo, TabKind};
use crate::persist::run_task::outputs;
use crate::test_scope::OwnLines;

/// An app with a dirty symbol editor (and its tab) keyed at `dir/Lib.snxsym`
/// whose project has git on.
fn app_with_dirty_symbol(dir: &Path) -> (Signex, PathBuf) {
    app_with_symbol_named(dir, "Lib")
}

fn app_with_symbol_named(dir: &Path, stem: &str) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.document_state.projects[0].data.enable_git = true;
    let path = dir.join(format!("{stem}.snxsym"));
    let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("Sym1"));
    let mut editor = SymbolDocument::new(path.clone(), file);
    editor.mark_dirty();
    app.document_state
        .symbol_editors
        .insert(path.clone(), editor);
    app.document_state.mark_document_dirty(&path);
    app.document_state.tabs.push(TabInfo {
        title: "Lib".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::SymbolEditor(path.clone()),
    });
    crate::test_adapter::saves_to_disk(&mut app);
    (app, path)
}

fn land(app: &mut Signex, task: iced::Task<Message>) {
    for message in outputs(task) {
        let _ = app.update(message);
    }
}

#[test]
fn the_write_happens_when_the_task_runs_not_in_update() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_dirty_symbol(dir.path());

    let task = app.save_primitive_tab_at(&path).expect("save starts");
    assert!(!path.exists(), "update itself wrote nothing");
    assert!(
        app.document_state.is_document_dirty(&path),
        "nothing is clean before the write completes"
    );

    land(&mut app, task);
    assert!(path.exists(), "the task wrote the container");
    assert!(!app.document_state.is_document_dirty(&path));
    assert!(
        !app.document_state
            .is_document_dirty(&app.document_state.tabs[0].path)
    );
    assert!(!app.document_state.symbol_editors[&path].is_dirty());
}

#[test]
fn a_saved_primitive_still_commits_to_the_project_git_repo() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_dirty_symbol(dir.path());
    let task = app.save_primitive_tab_at(&path).expect("save starts");
    assert!(app.document_state.version_queue.files().next().is_none());
    land(&mut app, task);
    assert_eq!(
        app.document_state.version_queue.files_committing(|_| true),
        1
    );
}

#[test]
fn a_failed_write_reaches_the_messages_panel_and_keeps_the_draft_dirty() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _) = app_with_dirty_symbol(dir.path());
    // A file where the container's directory belongs makes the write fail.
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, b"x").expect("blocker");
    let path = blocker.join("Lib.snxsym");
    let editor = app
        .document_state
        .symbol_editors
        .remove(&dir.path().join("Lib.snxsym"))
        .expect("editor");
    app.document_state
        .symbol_editors
        .insert(path.clone(), editor);
    app.document_state.mark_document_dirty(&path);

    let task = app.save_primitive_tab_at(&path).expect("save starts");
    land(&mut app, task);

    assert!(app.document_state.symbol_editors[&path].is_dirty());
    assert!(app.document_state.is_document_dirty(&path));
    assert!(app.document_view.error_notice.is_some());
    assert!(app.document_state.version_queue.files().next().is_none());
    let path_text = path.display().to_string();
    assert!(
        app.document_view
            .panel_ctx
            .diagnostics
            .iter()
            .any(|entry| entry.message.contains(&path_text)),
        "the failure must reach the Messages panel"
    );
}

fn rename(app: &mut Signex, path: &Path, name: &str) {
    app.document_state
        .symbol_editors
        .get_mut(path)
        .expect("editor")
        .record_edit(None, |e| {
            e.primitive_mut().name = name.into();
            e.mark_dirty();
            true
        });
}

/// #1854: the save point a snapshot sets names content that never reached
/// disk when the write fails; Undo back to it must not read clean.
#[test]
fn a_failed_write_never_leaves_undo_reading_clean() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _) = app_with_dirty_symbol(dir.path());
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, b"x").expect("blocker");
    let path = blocker.join("Lib.snxsym");
    let editor = app
        .document_state
        .symbol_editors
        .remove(&dir.path().join("Lib.snxsym"))
        .expect("editor");
    app.document_state
        .symbol_editors
        .insert(path.clone(), editor);

    rename(&mut app, &path, "A");
    let task = app.save_primitive_tab_at(&path).expect("save starts");
    rename(&mut app, &path, "B");
    land(&mut app, task);

    let editor = app
        .document_state
        .symbol_editors
        .get_mut(&path)
        .expect("editor");
    assert!(editor.undo());
    assert!(editor.is_dirty(), "disk still lacks edit A");
}

#[test]
fn an_edit_during_the_write_keeps_the_draft_dirty() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_dirty_symbol(dir.path());
    let task = app.save_primitive_tab_at(&path).expect("save starts");
    // Every canvas edit sets this flag.
    app.document_state
        .symbol_editors
        .get_mut(&path)
        .expect("editor")
        .set_dirty(true);

    land(&mut app, task);

    assert!(path.exists(), "the snapshot was written");
    assert!(app.document_state.symbol_editors[&path].is_dirty());
    assert!(app.document_state.is_document_dirty(&path));
    assert!(
        app.document_state
            .is_document_dirty(&app.document_state.tabs[0].path)
    );
}

/// Fails a barrier that never opens; never decides a pass.
const BARRIER_OPENS: std::time::Duration = std::time::Duration::from_secs(5);

#[test]
fn quit_waits_for_a_running_container_write() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_dirty_symbol(dir.path());
    let task = app.save_primitive_tab_at(&path).expect("save starts");
    let barrier = app.document_state.document_saves.quit_drain();
    let observer = barrier.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let waiter = std::thread::spawn(move || {
        barrier.wait();
        tx.send(()).expect("send");
    });
    observer.until_waiting(1);
    assert!(
        rx.try_recv().is_err(),
        "the barrier holds while the write has not run"
    );
    let _ = outputs(task);
    rx.recv_timeout(BARRIER_OPENS)
        .expect("the barrier opens once the write finished");
    waiter.join().expect("waiter");
    assert!(path.exists());
}

/// Rename the editor's symbol, the way a canvas edit changes it.
fn edit_symbol(app: &mut Signex, path: &Path, name: &str) {
    let editor = app
        .document_state
        .symbol_editors
        .get_mut(path)
        .expect("editor");
    editor.primitive_mut().name = name.to_string();
    editor.mark_dirty();
}

/// The completion a container save task emits.
fn completion(task: iced::Task<Message>) -> crate::persist::PrimitiveSaveDone {
    match outputs(task).pop() {
        Some(Message::File(crate::app::FileMsg::PrimitiveSaved(done))) => *done,
        other => panic!("expected a container save completion, got {other:?}"),
    }
}

fn names_on_disk(path: &Path) -> Vec<String> {
    let bytes = std::fs::read(path).expect("read container");
    signex_library::SymbolFile::from_bytes(&bytes)
        .expect("parse container")
        .symbols
        .iter()
        .map(|symbol| symbol.name.clone())
        .collect()
}

#[test]
fn a_second_save_of_a_path_still_writing_queues_one_follow_up() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_dirty_symbol(dir.path());
    let running = app.save_primitive_tab_at(&path).expect("save starts");
    edit_symbol(&mut app, &path, "Edited");

    let queued = app
        .save_primitive_tab_at(&path)
        .expect("queued, not refused");
    let repeated = app.save_primitive_tab_at(&path).expect("coalesced");
    assert_eq!(queued.units() + repeated.units(), 0, "nothing starts yet");
    assert!(
        app.document_view.error_notice.is_none(),
        "a queued save is not a failure"
    );

    let follow_up = app.handle_primitive_saved(completion(running));
    assert_eq!(follow_up.units(), 1, "one follow-up save starts");
    assert!(app.document_state.document_saves.is_saving(&path));
    let done = completion(follow_up);
    assert_eq!(
        app.handle_primitive_saved(done).units(),
        0,
        "repeats were coalesced into that one"
    );

    assert_eq!(names_on_disk(&path), vec!["Edited".to_string()]);
    assert!(!app.document_state.is_document_dirty(&path));
    assert!(!app.document_state.symbol_editors[&path].is_dirty());
}

/// Replace the editor at `path` with a fresh one holding `name`, as a reopen
/// does, with its own dirty marker set.
fn replace_editor(app: &mut Signex, path: &Path, name: &str) {
    let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty(name));
    app.document_state.symbol_editors.insert(
        path.to_path_buf(),
        SymbolDocument::new(path.to_path_buf(), file),
    );
    app.document_state.mark_document_dirty(path);
}

fn assert_replaced_editor_untouched(app: &Signex, path: &Path, name: &str) {
    let editor = &app.document_state.symbol_editors[path];
    assert_eq!(
        editor.draft.baseline.symbols[0].name, name,
        "baseline untouched"
    );
    assert!(
        app.document_state.is_document_dirty(path),
        "its dirty marker stays"
    );
    assert!(
        app.document_state.is_document_dirty(path),
        "its tab stays dirty"
    );
}

#[test]
fn a_late_completion_leaves_a_discarded_and_reopened_draft_alone() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_dirty_symbol(dir.path());
    let task = app.save_primitive_tab_at(&path).expect("save starts");
    // Discard: close the tab dropping the draft, then reopen the file.
    let _ = app.close_tab_now(0);
    assert!(!app.document_state.symbol_editors.contains_key(&path));
    app.document_state.tabs.push(TabInfo {
        title: "Lib".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::SymbolEditor(path.clone()),
    });
    replace_editor(&mut app, &path, "Reopened");

    land(&mut app, task);

    assert_replaced_editor_untouched(&app, &path, "Reopened");
}

#[test]
fn a_late_completion_leaves_a_reopened_draft_dirty() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_dirty_symbol(dir.path());
    let task = app.save_primitive_tab_at(&path).expect("save starts");
    replace_editor(&mut app, &path, "Restored");

    land(&mut app, task);

    assert_replaced_editor_untouched(&app, &path, "Restored");
}

#[test]
fn a_failed_save_as_keeps_the_draft_when_the_original_was_reopened() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, from) = app_with_dirty_symbol(dir.path());
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, b"x").expect("blocker");
    let to = blocker.join("Other.snxsym");
    let task = app.handle_save_primitive_as(&from, &to).expect("starts");
    // The user reopens and edits the original file while the write runs.
    app.document_state.tabs.push(TabInfo {
        title: "Lib".into(),
        path: from.clone(),
        project_id: None,
        kind: TabKind::SymbolEditor(from.clone()),
    });
    replace_editor(&mut app, &from, "Reopened");
    app.document_state
        .symbol_editors
        .get_mut(&from)
        .expect("reopened")
        .set_dirty(true);

    land(&mut app, task);

    let draft = &app.document_state.symbol_editors[&to];
    assert_eq!(draft.primitive().name, "Sym1", "the Save As draft survives");
    assert!(draft.is_dirty());
    assert!(app.document_state.is_document_dirty(&to));
    assert_eq!(
        app.document_state.symbol_editors[&from].primitive().name,
        "Reopened",
        "the reopened editor is not overwritten"
    );
    assert!(app.document_state.is_document_dirty(&from));
    for path in [&from, &to] {
        let tabs = app.document_state.tabs.iter().filter(|t| t.path == *path);
        assert_eq!(tabs.count(), 1, "one tab on {}", path.display());
    }
    let notice = app.document_view.error_notice.as_ref().expect("notice");
    // The sentence names the operation; the reason is the error chain, shown
    // in the card's system block (mockup row 11).
    assert_eq!(notice.detail.render_en_us(), "Save As failed");
    assert!(
        notice
            .system
            .as_ref()
            .is_some_and(|system| system.as_str().contains("stays unsaved")),
        "{notice:?}"
    );
    assert!(app.document_state.document_saves.failure(&to).is_some());
}

#[test]
fn discarding_a_draft_forgets_its_save_failure() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_dirty_symbol(dir.path());
    app.document_state
        .document_saves
        .record_failure(path.clone(), "disk full".into());

    let _ = app.close_tab_now(0);

    assert!(app.document_state.document_saves.failure(&path).is_none());
}

#[test]
fn a_failed_save_as_puts_the_tab_back_where_it_was() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, from) = app_with_dirty_symbol(dir.path());
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, b"x").expect("blocker");
    let to = blocker.join("Other.snxsym");

    let task = app.handle_save_primitive_as(&from, &to).expect("starts");
    assert_eq!(
        app.document_state.tabs[0].path, to,
        "re-keyed while writing"
    );
    land(&mut app, task);

    assert_eq!(app.document_state.tabs[0].path, from);
    assert!(app.document_state.symbol_editors.contains_key(&from));
    assert!(app.document_state.symbol_editors[&from].is_dirty());
    assert!(app.document_state.is_document_dirty(&from));
    assert!(app.document_view.error_notice.is_some());
}

#[test]
fn a_follow_up_queued_by_a_replaced_editor_is_dropped() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_dirty_symbol(dir.path());
    let running = app.save_primitive_tab_at(&path).expect("save starts");
    let queued = app.save_primitive_tab_at(&path).expect("queued");
    assert_eq!(queued.units(), 0);
    replace_editor(&mut app, &path, "Restored");
    app.document_state
        .symbol_editors
        .get_mut(&path)
        .expect("restored")
        .set_dirty(true);

    let follow_up = app.handle_primitive_saved(completion(running));

    assert_eq!(follow_up.units(), 0, "no save of a draft nobody asked for");
    assert!(!app.document_state.document_saves.is_saving(&path));
}

#[test]
fn a_late_completion_still_commits_the_landed_bytes_to_project_git() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_dirty_symbol(dir.path());
    let task = app.save_primitive_tab_at(&path).expect("save starts");
    replace_editor(&mut app, &path, "Restored");

    land(&mut app, task);

    assert_eq!(
        app.document_state.version_queue.files_committing(|_| true),
        1
    );
    assert_replaced_editor_untouched(&app, &path, "Restored");
}

#[test]
fn a_late_completion_keeps_a_pending_restore_commit_message() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_dirty_symbol(dir.path());
    let task = app.save_primitive_tab_at(&path).expect("save starts");
    // A History restore of this file is queued behind another commit that
    // holds the project root.
    let other = dir.path().join("Other.snxsym");
    app.commit_save_to_project_git(&other, "Save Other.snxsym");
    let _runs = app.drain_pending_git_commits();
    app.commit_save_to_project_git(&path, "Restore Lib.snxsym");
    replace_editor(&mut app, &path, "Restored");

    land(&mut app, task);

    let pending = app.document_state.version_queue.queued();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].message, "Restore Lib.snxsym");
}

/// Save As into a `.snxlib` path whose editor was replaced while the write
/// ran still reaches the library attach step. (A real manifest is a file,
/// not an ancestor directory of the primitive, so the attach reports that it
/// could not open the library; reaching that report is what is observed.)
#[test]
fn a_late_save_as_completion_still_attempts_the_library_attach() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, from) = app_with_dirty_symbol(dir.path());
    let lib = dir.path().join("Fresh.snxlib");
    let to = lib.join("symbols").join("Moved.snxsym");
    std::fs::create_dir_all(to.parent().expect("dir")).expect("symbols dir");

    let task = app.handle_save_primitive_as(&from, &to).expect("starts");
    replace_editor(&mut app, &to, "Reopened");

    land(&mut app, task);

    assert!(to.exists(), "the bytes landed");
    let lib_text = lib.display().to_string();
    assert!(
        app.document_view
            .panel_ctx
            .diagnostics
            .iter()
            .any(|entry| entry.message.contains("could not open library")
                && entry.message.contains(&lib_text)),
        "the attach step ran for the mounted-library path"
    );
    assert_replaced_editor_untouched(&app, &to, "Reopened");
}

/// A drag tick owes a solve; a save started before it lands must finish it
/// first, or the container is written with the previous solve's pads (#1047).
#[test]
fn a_footprint_save_settles_the_drag_solve_it_owes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let path = dir.path().join("Lib.snxfpt");
    let (fp, point) = crate::app::footprint_fixture_tests::one_point_footprint("Fp1");
    let mut editor = crate::app::FootprintDocument::new(
        path.clone(),
        signex_library::FootprintFile::from_footprint(fp),
    );
    crate::library::editor::footprint::updates::apply_footprint_primitive_edit(
        &mut editor,
        crate::library::messages::FootprintEditorMsg::SketchMovePoint {
            id: point,
            dx: 1.0,
            dy: 0.0,
        },
    );
    assert!(
        editor.draft.content.sketch_solve.is_solve_owed(),
        "the tick owes a solve"
    );
    app.document_state
        .footprint_editors
        .insert(path.clone(), editor);

    let _task = app.save_primitive_tab_at(&path).expect("save starts");
    assert!(
        !app.document_state.footprint_editors[&path]
            .draft
            .content
            .sketch_solve
            .is_solve_owed(),
        "the save finished the owed solve before snapshotting"
    );
}

#[test]
fn a_blocking_save_settles_the_draft_without_a_task() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_dirty_symbol(dir.path());

    app.save_primitive_tab_blocking(&path).expect("save");

    assert!(path.exists());
    assert!(!app.document_state.is_document_dirty(&path));
    assert!(
        !app.document_state
            .is_document_dirty(&app.document_state.tabs[0].path)
    );
    assert!(!app.document_state.document_saves.is_saving(&path));
}

#[test]
fn a_blocking_save_writes_once_the_barrier_has_drained_a_started_save() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_dirty_symbol(dir.path());
    // An async save was started and its write has ended (the barrier is
    // clear), but its completion message is not handled yet, so the path
    // still reads as saving. Project-close Save All lands here.
    let running = app.document_state.document_saves.begin_work(path.clone());
    drop(running);
    assert!(app.document_state.document_saves.is_saving(&path));

    app.save_primitive_tab_blocking(&path).expect("save");

    assert!(path.exists(), "the blocking save writes last, not refused");
}

/// The flows that save blocking (Exclude prompt, project-close Save All)
/// chain `autosave_sweep` afterwards; the blocking save must leave the path
/// visible to that sweep so the recovery copy is removed.
#[test]
fn a_blocking_save_leaves_its_recovery_copy_to_the_sweep() {
    use crate::autosave::{DocStamp, sidecar};

    let dir = tempfile::tempdir().expect("tempdir");
    let recovery = tempfile::tempdir().expect("recovery dir");
    let (mut app, path) = app_with_dirty_symbol(dir.path());
    app.document_state
        .autosave
        .set_dir(Some(recovery.path().to_path_buf()));
    sidecar::write(recovery.path(), &path, b"stale").expect("write sidecar");
    let stamp = DocStamp { revision: 1 };
    app.document_state.autosave.begin(&path);
    app.document_state.autosave.finish(&path, stamp, true);
    let copy = sidecar::sidecar_path(recovery.path(), &path);
    assert!(copy.exists());

    app.save_primitive_tab_blocking(&path).expect("save");
    let sweep = app.autosave_sweep();
    land(&mut app, sweep);

    assert!(!copy.exists(), "the sweep removes the saved file's sidecar");
}

/// The `no discarded tasks` CI gate bans `drop(<Task>)`; the blocking save
/// must settle through the Task-free helper, not by dropping the
/// completion handler's follow-up.
#[test]
fn the_blocking_save_does_not_discard_a_task() {
    let source = include_str!("primitive_save.rs");
    assert!(
        !source.contains("drop(self.handle_primitive_saved"),
        "settle through settle_primitive_save instead of dropping a Task"
    );
}

fn app_with_dirty_footprint(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("Lib.snxfpt");
    let file = signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("F"));
    let mut editor = crate::app::FootprintDocument::new(path.clone(), file);
    editor.mark_dirty();
    app.document_state
        .footprint_editors
        .insert(path.clone(), editor);
    app.document_state.tabs.push(TabInfo {
        title: "Lib".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::FootprintEditor(path.clone()),
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    (app, path)
}

/// Every reader that asks "is anything unsaved?" says so for exactly `path`.
fn assert_unsaved_in_every_reader(app: &Signex, path: &Path) {
    let d = &app.document_state;
    assert!(d.is_document_dirty(path));
    assert!(d.has_dirty_documents());
    assert_eq!(d.dirty_document_count(), 1);
    assert!(d.dirty_document_paths().contains(path));
}

fn assert_clean_in_every_reader(app: &Signex) {
    let d = &app.document_state;
    assert!(!d.has_dirty_documents());
    assert_eq!(d.dirty_document_count(), 0);
}

#[test]
fn a_failed_footprint_write_leaves_the_draft_unsaved_in_every_reader() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_dirty_footprint(dir.path());
    // A directory where the file belongs: Save does not divert to Save As,
    // and the atomic write into it fails.
    std::fs::create_dir(&path).expect("blocker");

    let task = app.save_primitive_tab_at(&path).expect("save starts");
    assert_unsaved_in_every_reader(&app, &path);
    land(&mut app, task);

    assert_unsaved_in_every_reader(&app, &path);
    assert!(app.document_state.footprint_editors[&path].is_dirty());
    assert!(app.document_state.document_saves.failure(&path).is_some());
}

#[test]
fn a_tab_parked_while_its_write_is_in_flight_is_dropped_once_the_write_lands() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_dirty_symbol(dir.path());
    let task = app.save_primitive_tab_at(&path).expect("save starts");

    let _ = app.close_tab_parking_dirty(0);
    assert!(
        app.document_state.symbol_editors.contains_key(&path),
        "a draft still being written stays parked"
    );
    assert_unsaved_in_every_reader(&app, &path);

    land(&mut app, task);
    assert!(path.exists());
    assert_clean_in_every_reader(&app);
    assert!(
        !app.document_state.symbol_editors.contains_key(&path),
        "nothing holds the clean draft open"
    );
}

#[test]
fn a_tab_discarded_while_its_write_is_in_flight_leaves_no_mark_behind() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_dirty_symbol(dir.path());
    let task = app.save_primitive_tab_at(&path).expect("save starts");

    let _ = app.close_tab_now(0);
    assert!(!app.document_state.symbol_editors.contains_key(&path));
    assert_clean_in_every_reader(&app);

    land(&mut app, task);
    assert_clean_in_every_reader(&app);
    assert!(!app.document_state.symbol_editors.contains_key(&path));
}

/// Save, a drag starts and ticks, the write lands for the older snapshot,
/// then the drag is rejected and gives the flag back as it was before.
#[test]
fn a_rejection_after_a_mid_edit_completion_leaves_the_draft_clean() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_dirty_footprint(dir.path());
    let task = app.save_primitive_tab_at(&path).expect("save starts");
    // The drag's first tick: the pre-edit flag was false (the snapshot reset
    // it), the tick sets it.
    let editor = app.document_state.footprint_editors.get_mut(&path).unwrap();
    let dirty_before = editor.is_dirty();
    editor.mark_dirty();

    land(&mut app, task);
    assert_unsaved_in_every_reader(&app, &path);

    app.document_state
        .footprint_editors
        .get_mut(&path)
        .unwrap()
        .set_dirty(dirty_before);
    assert_clean_in_every_reader(&app);
}

/// An editor that still owes rows after a failed cascade.
fn owing(dir: &Path, stem: &str) -> (Signex, PathBuf) {
    let _ = crate::diagnostics::init_logging();
    let (mut app, path) = app_with_symbol_named(dir, stem);
    app.document_state
        .symbol_editors
        .get_mut(&path)
        .unwrap()
        .draft
        .cascade_owed = vec![uuid::Uuid::now_v7()];
    (app, path)
}

fn warned(caught: &OwnLines, stem: &str) -> Option<String> {
    caught.messages().into_iter().find(|m| {
        m.contains(&format!(
            "{stem} was restored from history, so its pending row updates are void"
        ))
    })
}

#[test]
fn dont_save_on_an_editor_that_owes_rows_says_the_rows_are_kept_for_the_next_save() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = owing(dir.path(), "OwedDontSave");
    let caught = OwnLines::begin();
    let _ = app.close_tab_now(0);
    assert!(!app.document_state.symbol_editors.contains_key(&path));
    assert_eq!(app.library.owed_cascades.of(&path).len(), 1);
    let line = caught
        .messages()
        .into_iter()
        .find(|m| m.contains("Rows that use OwedDontSave still await"))
        .expect("the kept debt is reported");
    assert!(line.len() <= 157, "{line}");
}

#[test]
fn a_history_restore_over_an_editor_that_owes_rows_says_so() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _path) = owing(dir.path(), "OwedRestore");
    let caught = OwnLines::begin();
    let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("Back"));
    let task = app.apply_reloaded(
        0,
        Ok(crate::app::restore_job::RestoreJobDocument::Symbol(
            Box::new(file),
        )),
        None,
    );
    crate::app::path_ops::settle_task(&mut app, task);
    assert!(warned(&caught, "OwedRestore").is_some());
}

#[test]
fn a_failed_reload_after_a_restore_says_so_too() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _path) = owing(dir.path(), "OwedReloadFail");
    let caught = OwnLines::begin();
    let task = app.apply_reloaded(
        0,
        Err(crate::app::restore_job::RestoreFailure::NotReloaded {
            why: "unreadable".into(),
            unreadable: true,
        }),
        None,
    );
    crate::app::path_ops::settle_task(&mut app, task);
    assert!(warned(&caught, "OwedReloadFail").is_some());
}

#[test]
fn an_editor_that_owes_nothing_is_dropped_without_a_warning() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _path) = app_with_symbol_named(dir.path(), "OwedNothing");
    let caught = OwnLines::begin();
    let _ = app.close_tab_now(0);
    assert!(warned(&caught, "OwedNothing").is_none());
}
