// Standalone binary: reads the process-wide, 200-entry diagnostics ring and installs the logger, which would turn every other test's logging into ring traffic.
//! #739 — renaming a project library's `.snxlib` from the project tree
//! must leave nothing pointing at the old path.
//!
//! Real libraries on disk (`generate_library`), a real project file, and
//! the same `RenameMsg` dispatcher the dialog uses. The file move runs on a
//! worker and its completion re-points (#859); `send` drives both.

// Test scaffolding discards the `iced::Task` that `update` returns and the
// already-installed error from `init_logging`; `[lints]` is package-scoped,
// so each integration-test crate root carries its own allow.
#![expect(
    clippy::let_underscore_must_use,
    reason = "integration tests discard Results/Tasks with `let _ = ...`; test scaffolding, not production"
)]

#[expect(
    dead_code,
    reason = "this target includes the shared support module but uses only part of it"
)]
#[path = "integration/support/mod.rs"]
mod support;

use std::fs;
use std::path::{Path, PathBuf};

use signex_app::app::{
    FileMsg, LoadedProject, Message, ProjectId, RenameDialogState, RenameMsg, Signex, TabInfo,
    TabKind,
};
use signex_app::diagnostics;
use signex_app::library::messages::{LibraryMessage, PrimitiveEdit};
use signex_app::library::mount::{MountIntent, prepare_mount};
use signex_app::library::refresh::{RefreshFollowUp, refresh_task};
use signex_commands::admission::Subject;
use signex_io::ActorId;
use signex_types::project::{
    LibraryEntry, LibraryEntryKind, ProjectData, parse_project, write_project,
};
use tempfile::TempDir;

use support::{Scale, generate_library};

/// The diagnostics ring is process-wide and every fixture's library is called
/// `alpha.snxlib`, so a rollback record from one test is indistinguishable
/// from one in another. Tests that cause or assert on a "renamed back" record
/// hold this for their whole body.
static ROLLBACK_RECORDS: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn rollback_records_lock() -> std::sync::MutexGuard<'static, ()> {
    ROLLBACK_RECORDS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Send `msg` and run every task it produces to completion: the file move
/// runs on a worker and its completion message does the re-point (#859).
fn send(app: &mut Signex, msg: Message) {
    let task = app.update(msg);
    settle_task(app, task);
}

/// Send `msg`, run the task it returns (an off-thread write) and hand each
/// completion to `update`, the way the iced runtime would.
fn send_and_complete(app: &mut Signex, msg: Message) {
    use futures::StreamExt as _;
    let task = app.update(msg);
    let Some(mut stream) = iced_runtime::task::into_stream(task) else {
        return;
    };
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let completions = runtime.block_on(async {
        let mut out = Vec::new();
        while let Some(action) = stream.next().await {
            if let iced_runtime::Action::Output(message) = action {
                out.push(message);
            }
        }
        out
    });
    for message in completions {
        let _ = app.update(message);
    }
}

struct Fixture {
    app: Signex,
    _tmp: TempDir,
    project_id: ProjectId,
    prj: PathBuf,
    alpha: PathBuf,
    beta: PathBuf,
}

/// Built by deserialising only the fields the tests care about, so a field
/// added to `LibraryEntry` later takes its serde default and breaks nothing.
fn entry(rel: &str) -> LibraryEntry {
    serde_json::from_value(serde_json::json!({ "path": rel, "kind": "project_local" }))
        .expect("library entry")
}

/// Two project-local libraries (`alpha`, `beta`) mounted in a loaded project.
fn fixture() -> Fixture {
    let tmp = TempDir::new().expect("tempdir");
    let dir = tmp.path().to_path_buf();
    let alpha = generate_library(&dir, "alpha", &Scale::new("alpha", 2, 2)).expect("alpha");
    let beta = generate_library(&dir, "beta", &Scale::new("beta", 2, 2)).expect("beta");
    let prj = dir.join("proj.snxprj");
    let mut data: ProjectData = serde_json::from_value(serde_json::json!({
        "name": "proj",
        "dir": dir.to_string_lossy(),
        "schematic_root": null,
        "pcb_file": null,
    }))
    .expect("project data");
    data.libraries = vec![entry("alpha/alpha.snxlib"), entry("beta/beta.snxlib")];
    // The user's last save: the project exists on disk.
    write_project(&prj, &data).expect("write prj");

    let (mut app, _task) = Signex::new();
    let project_id = app.document_state.mint_project_id();
    app.document_state.projects.push(LoadedProject {
        id: project_id,
        path: prj.clone(),
        data,
        pending_libraries: Default::default(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    app.document_state.active_project = Some(project_id);
    app.library
        .open_library(alpha.clone())
        .expect("mount alpha");
    app.library.open_library(beta.clone()).expect("mount beta");
    signex_app::test_adapter::saves_to_disk(&mut app);
    Fixture {
        app,
        _tmp: tmp,
        project_id,
        prj,
        alpha,
        beta,
    }
}

/// A project that was never saved: loaded in memory, no `.snxprj` on disk.
fn unsaved_fixture() -> Fixture {
    let mut f = fixture();
    fs::remove_file(&f.prj).expect("remove prj");
    (f.app.document_state.document_saves).forget_disk_records(&f.prj);
    f
}

fn submit_rename(app: &mut Signex, target: &Path, new_name: &str) {
    let task = submit_rename_task(app, target, new_name);
    settle_task(app, task);
}

/// The messages `task` produces when run on a runtime, without feeding them
/// back.
fn run_task_messages(task: iced::Task<Message>) -> Vec<Message> {
    use futures::StreamExt as _;
    let Some(mut stream) = iced_runtime::task::into_stream(task) else {
        return Vec::new();
    };
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    runtime.block_on(async {
        let mut out = Vec::new();
        while let Some(action) = stream.next().await {
            if let iced_runtime::Action::Output(next) = action {
                out.push(next);
            }
        }
        out
    })
}

fn settle_task(app: &mut Signex, task: iced::Task<Message>) {
    let mut pending = vec![task];
    while let Some(task) = pending.pop() {
        pending.extend(
            run_task_messages(task)
                .into_iter()
                .map(|message| app.update(message)),
        );
    }
}

fn submit_rename_task(app: &mut Signex, target: &Path, new_name: &str) -> iced::Task<Message> {
    app.ui_state.rename_dialog = Some(Box::new(RenameDialogState {
        project_id: None,
        target_path: target.to_path_buf(),
        tree_path: vec![0, 0],
        buffer: new_name.to_string(),
        error: None,
        is_project_rename: false,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }));
    app.update(Message::Rename(RenameMsg::Submit))
}

fn entry_paths(app: &Signex) -> Vec<PathBuf> {
    app.document_state.projects[0]
        .data
        .libraries
        .iter()
        .map(|e| e.path.clone())
        .collect()
}

#[test]
fn rename_repoints_the_entry_marks_it_unsaved_and_keeps_the_library_mounted() {
    let _ = diagnostics::init_logging();
    let mut f = unsaved_fixture();
    let renamed = f.alpha.with_file_name("alpha2.snxlib");

    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");
    assert!(
        f.app.ui_state.rename_dialog.is_none(),
        "a project library must be renameable; dialog error: {:?}",
        f.app
            .ui_state
            .rename_dialog
            .as_ref()
            .and_then(|d| d.error.clone())
    );

    // The project entry follows the file; the other entry is untouched.
    assert_eq!(
        entry_paths(&f.app),
        vec![
            PathBuf::from("alpha/alpha2.snxlib"),
            PathBuf::from("beta/beta.snxlib")
        ]
    );
    // A never-saved project has no file to patch: none is created, and the
    // project is marked dirty so Save / Close / quit see it.
    assert!(!f.prj.exists(), "the rename must not save the project");
    assert!(f.app.document_state.is_document_dirty(&f.prj));
    assert!(
        f.app
            .document_view
            .panel_ctx
            .diagnostics
            .iter()
            .any(|d| d.message.contains("Save the project to keep the new path")),
        "the Messages panel must say the project needs saving"
    );
    // The mounted library moved with it — nothing keyed by the old path.
    assert!(f.app.library.library_at(&renamed).is_some());
    assert!(f.app.library.library_at(&f.alpha).is_none());
    assert!(f.app.library.is_mounted_at(&renamed));
    assert!(!f.app.library.is_mounted_at(&f.alpha));
    assert!(f.app.library.library_at(&f.beta).is_some());

    // After the explicit save, reopening resolves and mounts both entries.
    send(&mut f.app, Message::File(FileMsg::Save));
    let saved = parse_project(&f.prj).expect("project reparses");
    assert_eq!(
        saved
            .libraries
            .iter()
            .map(|e| e.path.clone())
            .collect::<Vec<_>>(),
        entry_paths(&f.app)
    );
    for e in &saved.libraries {
        let resolved = saved.resolve_library_path(e);
        prepare_mount(&resolved)
            .unwrap_or_else(|err| panic!("{} must mount: {err}", resolved.display()));
    }
}

#[test]
fn library_writes_after_a_rename_land_in_the_renamed_file() {
    let mut f = fixture();
    let renamed = f.alpha.with_file_name("alpha2.snxlib");
    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    let id = f
        .app
        .library
        .library_at(&renamed)
        .expect("mounted")
        .library_id;
    f.app
        .library
        .stored(id)
        .expect("adapter")
        .create_empty_table("fresh", "add table")
        .expect("table write");

    assert!(
        !f.alpha.exists(),
        "a stale adapter would resurrect the old .snxlib"
    );
    let text = fs::read_to_string(&renamed).expect("renamed file");
    assert!(
        text.contains("fresh"),
        "the new table must be in the renamed file"
    );
}

/// #1939, option C: a symbol edit made while its library is renamed is not
/// refused, and the dirty draft is rekeyed to the new path with the edit in it.
#[test]
fn a_symbol_edit_during_a_library_rename_survives_the_rename() {
    use signex_app::app::SymbolDocument;
    use signex_app::library::messages::SymbolEditorMsg;

    let mut f = fixture();
    let renamed = f.alpha.with_file_name("alpha2.snxlib");
    let sym = f.alpha.join("symbols").join("draft.snxsym");
    let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("S"));
    f.app
        .document_state
        .symbol_editors
        .insert(sym.clone(), SymbolDocument::new(sym.clone(), file));
    f.app.document_state.tabs.push(TabInfo {
        title: "draft".into(),
        path: sym.clone(),
        project_id: Some(f.project_id),
        kind: TabKind::SymbolEditor(sym.clone()),
    });
    f.app.document_state.active_tab = 0;

    // The rename is in flight: its completion has not run yet.
    let task = submit_rename_task(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");
    let _ = f
        .app
        .update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
            path: sym.clone(),
            msg: PrimitiveEdit::Symbol(SymbolEditorMsg::AddPin { x: 1.0, y: 2.0 }),
        }));
    assert!(
        f.app.document_state.symbol_editors[&sym].is_dirty(),
        "the edit lands during a rename"
    );
    settle_task(&mut f.app, task);

    let moved = renamed.join("symbols").join("draft.snxsym");
    assert!(
        !f.app.document_state.symbol_editors.contains_key(&sym),
        "the draft left the old path"
    );
    let editor = &f.app.document_state.symbol_editors[&moved];
    assert!(
        editor.is_dirty(),
        "the draft is still dirty at the new path"
    );
    assert_eq!(
        editor.draft.file.symbols[0].pins.len(),
        1,
        "the edit survived the rename"
    );
}

#[test]
fn an_open_footprint_editor_saves_and_commits_through_the_renamed_library() {
    use signex_app::app::FootprintDocument;
    use signex_library::FootprintFile;

    let mut f = fixture();
    let renamed = f.alpha.with_file_name("alpha2.snxlib");
    let fpt = fs::read_dir(f.alpha.parent().unwrap().join("footprints"))
        .expect("footprints dir")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "snxfpt"))
        .expect("a footprint file");
    let file =
        FootprintFile::from_toml_str(&fs::read_to_string(&fpt).expect("read")).expect("parse");
    let mut editor = FootprintDocument::new(fpt.clone(), file);
    // Trunk's saves write nothing for an unchanged footprint (#902), so make
    // a real edit for the save to commit.
    editor.draft.file.footprints[0].name.push_str(" edited");
    editor.mark_dirty();
    f.app
        .document_state
        .footprint_editors
        .insert(fpt.clone(), editor);
    f.app.document_state.tabs.push(TabInfo {
        title: "fp".into(),
        path: fpt.clone(),
        project_id: Some(f.project_id),
        kind: TabKind::FootprintEditor(fpt.clone()),
    });
    f.app.document_state.active_tab = 0;

    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    assert!(
        f.app.document_state.footprint_editors.contains_key(&fpt),
        "the editor must survive the rename"
    );
    assert!(
        f.app.library.is_mounted_at(&renamed),
        "the adapter that commits the editor's save must follow the renamed library"
    );
    send_and_complete(
        &mut f.app,
        Message::Library(LibraryMessage::PrimitiveEditorEvent {
            path: fpt.clone(),
            msg: PrimitiveEdit::Save,
        }),
    );

    assert!(
        !f.app.document_state.footprint_editors[&fpt].is_dirty(),
        "the save must succeed"
    );
    assert!(
        !f.alpha.exists(),
        "the save must not resurrect the old .snxlib"
    );
    let repo = git2::Repository::open(f.alpha.parent().unwrap()).expect("repo");
    // The version cascade may commit row bumps on top of the save, so look
    // past those for the save itself.
    let mut commit = repo.head().unwrap().peel_to_commit().unwrap();
    while commit.message().unwrap_or("").starts_with("cascade:") {
        commit = commit.parent(0).expect("a commit below the cascade");
    }
    assert!(
        commit.message().unwrap_or("").starts_with("save footprint"),
        "the save must commit through the relocated adapter, got {:?}",
        commit.message()
    );
}

/// A dirty symbol draft at `<library>/symbols/d.snxsym`, behind its tab.
fn open_dirty_draft_in(f: &mut Fixture, library: &Path) -> PathBuf {
    use signex_app::app::SymbolDocument;
    use signex_library::{Symbol, SymbolFile};

    let path = library.join("symbols").join("d.snxsym");
    let mut editor = SymbolDocument::new(path.clone(), SymbolFile::from_symbol(Symbol::empty("D")));
    editor.mark_dirty();
    f.app
        .document_state
        .symbol_editors
        .insert(path.clone(), editor);
    f.app.document_state.tabs.push(TabInfo {
        title: "d".into(),
        path: path.clone(),
        project_id: Some(f.project_id),
        kind: TabKind::SymbolEditor(path.clone()),
    });
    f.app.document_state.active_tab = f.app.document_state.tabs.len() - 1;
    path
}

#[test]
fn renaming_a_library_keeps_a_dirty_draft_inside_it_dirty_at_the_new_path() {
    let mut f = fixture();
    let renamed = f.alpha.with_file_name("alpha2.snxlib");
    let alpha = f.alpha.clone();
    let old = open_dirty_draft_in(&mut f, &alpha);
    let new = renamed.join("symbols").join("d.snxsym");

    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    let d = &f.app.document_state;
    assert!(d.symbol_editors.contains_key(&new), "the editor moved");
    assert!(!d.symbol_editors.contains_key(&old));
    assert!(d.is_document_dirty(&new), "the draft is still unsaved");
    assert!(!d.is_document_dirty(&old));
    assert_eq!(d.dirty_document_count(), 1);
    let tab = d.tabs.iter().find(|t| t.path == new).expect("tab moved");
    assert!(
        matches!(&tab.kind, TabKind::SymbolEditor(p) if *p == new),
        "the tab's kind follows the editor, or Save All writes the old folder"
    );
    assert!(d.is_document_dirty(&tab.path), "the tab dot stays on");
}

#[test]
fn a_library_rename_waits_for_a_draft_inside_it_that_is_being_saved() {
    let _ = diagnostics::init_logging();
    let mut f = fixture();
    let alpha = f.alpha.clone();
    let old = open_dirty_draft_in(&mut f, &alpha);
    // A write of the draft is in flight; the guard keeps it so.
    let _in_flight = f.app.document_state.document_saves.begin_work(old.clone());
    assert!(f.app.document_state.document_saves.is_saving(&old));

    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    assert!(f.alpha.exists(), "nothing moved");
    assert!(
        f.app.ui_state.rename_dialog.is_some(),
        "the dialog stays open"
    );
    assert!(
        f.app.document_state.symbol_editors.contains_key(&old),
        "the draft stays where its write will land"
    );
    assert!(f.app.document_state.is_document_dirty(&old));
}

/// A stock copy or "Commit now" writes into the library on a worker through
/// its old path, so the rename waits and nothing moves (#859).
#[test]
fn a_library_rename_waits_for_a_library_copy_in_flight() {
    let _ = diagnostics::init_logging();
    let mut f = fixture();
    let copy = f.alpha.join("symbols/r.snxsym");
    let asked_by = Subject::person(ActorId::opaque("person").expect("an id"));
    let in_flight = &mut f.app.library.stock_copies_in_flight;
    in_flight.insert(copy, asked_by);

    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    assert_refused(&f, "a library copy is running");
    let error = f
        .app
        .ui_state
        .rename_dialog
        .as_ref()
        .and_then(|d| d.error.clone())
        .unwrap_or_default();
    assert!(
        error.contains("commit or copy is still running"),
        "got: {error}"
    );
}

/// Remount `alpha` the way Skip for now on Git Repository Missing does:
/// read-only, without its Git history (mockup row 138).
fn open_alpha_without_history(f: &mut Fixture) {
    f.app.library.close_library(&f.alpha);
    let prepared = signex_app::library::mount::prepare_mount_without_history(&f.alpha)
        .expect("prepare without history");
    f.app.library.mount_prepared(prepared).expect("mount");
    assert!(f.app.library.is_history_missing(&f.alpha));
}

/// Every file under `dir`, sorted.
fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).expect("read_dir") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            out.extend(files_under(&path));
        } else {
            out.push(path);
        }
    }
    out.sort();
    out
}

/// A library open read-only for want of its Git history takes no writes,
/// and moving its files is one: the rename is refused with why.
#[test]
fn a_library_open_without_its_history_is_not_renamed() {
    let mut f = fixture();
    open_alpha_without_history(&mut f);
    f.app.document_view.error_notice = None;

    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    assert_refused(&f, "its Git history is missing");
    assert_eq!(
        f.app
            .document_view
            .error_notice
            .as_ref()
            .map(|n| signex_i18n::RenderTranslatable::render_en_us(&n.title)),
        Some("Library Is Read-Only".to_string()),
        "the refusal raises the history-missing notice too"
    );
    let error = f
        .app
        .ui_state
        .rename_dialog
        .as_ref()
        .and_then(|d| d.error.clone())
        .unwrap_or_default()
        .replace(['\u{2068}', '\u{2069}'], "");
    assert!(
        error.contains("is open read-only because its Git history is missing"),
        "got: {error}"
    );
}

/// Delete File on a library open read-only for want of its Git history is
/// refused with why, and none of its files go.
#[test]
fn a_library_open_without_its_history_is_not_deleted() {
    use signex_app::app::{RemoveChoice, RemoveDialogState, RemoveMsg};
    use signex_i18n::RenderTranslatable;

    let mut f = fixture();
    open_alpha_without_history(&mut f);
    let folder = f.alpha.parent().expect("library folder").to_path_buf();
    let before = files_under(&folder);
    f.app.document_view.error_notice = None;

    f.app.ui_state.remove_dialog = Some(RemoveDialogState {
        project_id: Some(f.project_id),
        target_path: f.alpha.clone(),
        tree_path: vec![0],
        display_name: "alpha.snxlib".to_string(),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: false,
        choice: None,
    });
    send(
        &mut f.app,
        Message::Remove(RemoveMsg::Confirm(RemoveChoice::DeleteFile)),
    );

    let notice = f
        .app
        .document_view
        .error_notice
        .as_ref()
        .expect("the refusal says why");
    let strip = |s: String| s.replace(['\u{2068}', '\u{2069}'], "");
    assert_eq!(strip(notice.title.render_en_us()), "Library Is Read-Only");
    assert!(
        strip(notice.detail.render_en_us())
            .contains("\"alpha\" is open read-only because its Git history is missing"),
        "got: {}",
        strip(notice.detail.render_en_us())
    );
    assert_eq!(before, files_under(&folder), "no file of the library goes");
    assert_eq!(entry_paths(&f.app)[0], PathBuf::from("alpha/alpha.snxlib"));
}

/// The project's volume folds case, so `ALPHA.snxlib` is the library.
fn fold_case(f: &mut Fixture) {
    f.app.document_state.projects[0].case_fold = signex_app::app::CaseFold {
        fold_case: true,
        backslash_is_separator: false,
        normalize_unicode: false,
    };
}

#[test]
fn a_draft_under_a_case_variant_of_the_library_is_rekeyed_too() {
    let mut f = fixture();
    fold_case(&mut f);
    let variant = f.alpha.with_file_name("ALPHA.snxlib");
    let old = open_dirty_draft_in(&mut f, &variant);
    let new = f
        .alpha
        .with_file_name("alpha2.snxlib")
        .join("symbols")
        .join("d.snxsym");

    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    let d = &f.app.document_state;
    assert!(d.symbol_editors.contains_key(&new), "the editor moved");
    assert!(!d.symbol_editors.contains_key(&old));
    assert!(d.is_document_dirty(&new));
    assert_eq!(d.dirty_document_count(), 1);
}

#[test]
fn a_library_rename_waits_for_a_draft_under_a_case_variant_being_saved() {
    let mut f = fixture();
    fold_case(&mut f);
    let variant = f.alpha.with_file_name("ALPHA.snxlib");
    let old = open_dirty_draft_in(&mut f, &variant);
    let _in_flight = f.app.document_state.document_saves.begin_work(old.clone());

    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    assert!(f.alpha.exists(), "nothing moved");
    assert!(f.app.document_state.symbol_editors.contains_key(&old));
}

#[test]
fn a_recorded_save_failure_follows_its_draft_through_a_library_rename() {
    let mut f = fixture();
    let alpha = f.alpha.clone();
    let old = open_dirty_draft_in(&mut f, &alpha);
    f.app
        .document_state
        .document_saves
        .record_failure(old.clone(), "disk full".into());
    let new = f
        .alpha
        .with_file_name("alpha2.snxlib")
        .join("symbols")
        .join("d.snxsym");

    submit_rename(&mut f.app, &alpha, "alpha2.snxlib");

    let saves = &f.app.document_state.document_saves;
    assert_eq!(saves.failure(&new), Some("disk full"));
    assert!(saves.failure(&old).is_none());
}

#[test]
fn a_failed_file_rename_changes_nothing_and_is_logged() {
    let _ = diagnostics::init_logging();
    let mut f = fixture();
    // The source vanished behind the app's back, so `fs::rename` fails.
    fs::remove_file(&f.alpha).expect("remove source");

    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    assert_eq!(
        entry_paths(&f.app),
        vec![
            PathBuf::from("alpha/alpha.snxlib"),
            PathBuf::from("beta/beta.snxlib")
        ]
    );
    assert!(
        f.app.library.library_at(&f.alpha).is_some(),
        "mount stays on the old path"
    );
    assert!(
        !f.app
            .library
            .is_mounted_at(&f.alpha.with_file_name("alpha2.snxlib"))
    );
    assert!(!f.app.document_state.is_document_dirty(&f.prj));
    assert!(
        f.app
            .ui_state
            .rename_dialog
            .as_ref()
            .and_then(|d| d.error.as_deref())
            .is_some_and(|e| e.contains("Rename failed")),
        "the dialog stays open with the error"
    );
    assert!(
        f.app
            .document_view
            .panel_ctx
            .diagnostics
            .iter()
            .any(|d| d.message.contains("could not be renamed")),
        "the failure must reach the Messages panel"
    );
}

#[test]
fn a_destination_that_appeared_is_never_overwritten() {
    let mut f = fixture();
    let taken = f.alpha.with_file_name("taken.snxlib");
    fs::write(&taken, b"precious").expect("write destination");

    submit_rename(&mut f.app, &f.alpha.clone(), "taken.snxlib");

    assert_eq!(fs::read(&taken).unwrap(), b"precious");
    assert!(f.alpha.exists());
    assert!(f.app.library.library_at(&f.alpha).is_some());
    assert_eq!(entry_paths(&f.app)[0], PathBuf::from("alpha/alpha.snxlib"));
}

/// A Project tab save hands the `.snxprj` write to a task that runs only
/// after `update` returns. A library rename then must be refused before the
/// folder moves: it rewrites that file directly, and the late write would
/// put the old path back (#1202).
#[test]
fn a_library_rename_while_the_project_file_is_being_written_is_refused_before_moving() {
    use signex_app::app::{ContextMenuMsg, ProjectTreeAction};
    let _ = diagnostics::init_logging();
    let _records = rollback_records_lock();
    let mut f = fixture();
    f.app.document_state.mark_document_dirty(&f.prj);
    let root = vec![f.app.document_state.projects[0].id.to_string()];
    send(
        &mut f.app,
        Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
            ProjectTreeAction::OpenProjectOptions(root),
        )),
    );
    let _write_in_flight = f.app.update(Message::File(FileMsg::Save));
    // Records older than this belong to earlier tests.
    let before = diagnostics::newest_entry_id();

    submit_rename(&mut f.app, &f.alpha.clone(), "gamma.snxlib");

    let dialog = f
        .app
        .ui_state
        .rename_dialog
        .as_ref()
        .expect("the dialog stays open with the reason");
    assert!(
        dialog
            .error
            .as_deref()
            .is_some_and(|e| e.contains("still being saved")),
        "{:?}",
        dialog.error
    );
    assert!(f.alpha.exists());
    assert!(!f.alpha.with_file_name("gamma.snxlib").exists());
    assert!(
        !f.app
            .document_view
            .panel_ctx
            .diagnostics
            .iter()
            .filter(|d| before.is_none_or(|id| d.id > id))
            .any(|d| d.message.contains("renamed back")),
        "nothing was moved, so nothing was moved back"
    );
}

/// Choose Close Project. It resolves the sheet references off-thread (#756):
/// the task body runs here and its result goes back as the completion.
fn close_project(app: &mut Signex) {
    use signex_app::app::{ContextMenuMsg, ProjectMsg, ProjectTreeAction};

    let project_id = app.document_state.projects[0].id;
    let root = vec![project_id.to_string()];
    send(
        app,
        Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
            ProjectTreeAction::CloseProject(root),
        )),
    );
    if app.document_state.projects.is_empty() {
        return;
    }
    let result = app.resolve_sheet_refs_blocking();
    send(
        app,
        Message::Project(ProjectMsg::CloseRefsResolved { project_id, result }),
    );
}

#[test]
fn closing_the_project_after_a_library_rename_prompts_for_the_unsaved_path() {
    let mut f = unsaved_fixture();
    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    close_project(&mut f.app);

    let modal = f
        .app
        .ui_state
        .project_close_confirm
        .as_ref()
        .expect("an unsaved library path must prompt on close");
    assert!(modal.dirty_paths.contains(&f.prj));
}

#[test]
fn shared_libraries_are_still_not_renameable_from_the_tree() {
    let mut f = fixture();
    f.app.document_state.projects[0].data.libraries[0].kind = LibraryEntryKind::Shared;
    f.app.document_state.projects[0].data.libraries[0].path = f.alpha.clone();

    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    let dialog = f
        .app
        .ui_state
        .rename_dialog
        .as_ref()
        .expect("dialog stays open");
    assert!(
        dialog.error.is_some(),
        "Shared/Global semantics are untouched (#657)"
    );
}

/// Asserts a refused rename: dialog open with an error, file unmoved, entry
/// and saved `.snxprj` untouched.
fn assert_refused(f: &Fixture, why: &str) {
    let dialog = f
        .app
        .ui_state
        .rename_dialog
        .as_ref()
        .unwrap_or_else(|| panic!("dialog must stay open: {why}"));
    assert!(dialog.error.is_some(), "no error shown: {why}");
    assert!(
        f.alpha.exists() && !f.alpha.with_file_name("alpha2.snxlib").exists(),
        "file moved: {why}"
    );
    assert_eq!(entry_paths(&f.app)[0], PathBuf::from("alpha/alpha.snxlib"));
    assert_eq!(
        disk_library_paths(&f.prj)[0],
        PathBuf::from("alpha/alpha.snxlib"),
        "saved project changed: {why}"
    );
}

#[test]
fn a_library_listed_by_another_open_project_is_refused() {
    let mut f = fixture();
    let mut other = f.app.document_state.projects[0].data.clone();
    other.name = "other".to_string();
    let other_id = f.app.document_state.mint_project_id();
    f.app.document_state.projects.push(LoadedProject {
        id: other_id,
        path: f.prj.with_file_name("other.snxprj"),
        data: other,
        pending_libraries: Default::default(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });

    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    assert_refused(&f, "another open project lists it");
}

#[test]
fn a_globally_registered_library_is_refused() {
    let mut f = fixture();
    f.app.library.installed_libraries.push(f.alpha.clone());

    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    assert_refused(&f, "registered globally");
}

#[test]
fn a_library_still_mounting_is_refused() {
    let mut f = fixture();
    f.app
        .library
        .pending_mounts
        .insert(f.alpha.clone(), MountIntent::Silent);

    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    assert_refused(&f, "still mounting");
}

/// #1728 E: the refusal while a library edit is still being written reaches
/// the Messages panel, not only the dialog's error line.
#[test]
fn a_library_rename_while_its_writes_are_pending_is_refused_in_messages_too() {
    let _ = diagnostics::init_logging();
    let mut f = fixture();
    let in_flight = f.app.library.writes.turn(&f.alpha);

    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    assert_refused(&f, "a library edit is being written");
    assert!(
        diagnostics::recent_entries().iter().any(|e| e
            .message
            .contains("refused: A library edit is still being written")),
        "the refusal reaches the Messages panel"
    );
    drop(in_flight);
}

#[test]
fn an_open_browser_tab_and_its_state_follow_the_rename() {
    use signex_app::library::LibraryBrowserState;

    let mut f = fixture();
    let renamed = f.alpha.with_file_name("alpha2.snxlib");
    f.app
        .library
        .library_browsers
        .insert(f.alpha.clone(), LibraryBrowserState::new(f.alpha.clone()));
    f.app.document_state.tabs.push(TabInfo {
        title: "alpha".into(),
        path: f.alpha.clone(),
        project_id: Some(f.project_id),
        kind: TabKind::LibraryBrowser(f.alpha.clone()),
    });

    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    let tab = &f.app.document_state.tabs[0];
    assert_eq!(tab.path, renamed);
    assert_eq!(tab.title, "alpha2");
    assert!(matches!(&tab.kind, TabKind::LibraryBrowser(p) if *p == renamed));
    let browsers = &f.app.library.library_browsers;
    assert!(!browsers.contains_key(&f.alpha));
    assert_eq!(browsers[&renamed].library_path, renamed);
}

fn adapter_write(app: &Signex, lib: &Path, table: &str) {
    let id = app.library.library_at(lib).expect("mounted").library_id;
    app.library
        .stored(id)
        .expect("adapter")
        .create_empty_table(table, "regression write")
        .expect("table write");
}

/// No message can run between the file move and the mount following it, so
/// an edit made right after the submit lands in the renamed file and never
/// recreates the old one.
#[test]
fn an_edit_right_after_the_rename_lands_in_the_renamed_file() {
    let mut f = fixture();
    let renamed = f.alpha.with_file_name("alpha2.snxlib");
    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    assert!(f.app.library.library_at(&f.alpha).is_none());
    adapter_write(&f.app, &renamed, "in_window");

    assert!(!f.alpha.exists(), "old .snxlib resurrected by a write");
    let text = fs::read_to_string(&renamed).unwrap();
    assert!(
        text.contains("in_window"),
        "edit missing from the renamed file"
    );
}

/// The library's own repository records the rename: the old `.snxlib` is no
/// longer tracked and the new name is, so a checkout cannot resurrect it.
#[test]
fn the_library_repository_records_the_rename() {
    let mut f = fixture();
    let renamed = f.alpha.with_file_name("alpha2.snxlib");
    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    let repo = git2::Repository::open(f.alpha.parent().unwrap()).expect("repo");
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    let tree = head.tree().unwrap();
    assert!(
        tree.get_name("alpha.snxlib").is_none(),
        "HEAD still tracks the old name"
    );
    assert!(
        tree.get_name("alpha2.snxlib").is_some(),
        "HEAD does not track the new name"
    );
    assert!(
        head.message()
            .unwrap_or("")
            .starts_with("rename alpha.snxlib")
    );

    adapter_write(&f.app, &renamed, "after");
    let tree = repo.head().unwrap().peel_to_tree().unwrap();
    assert!(tree.get_name("alpha.snxlib").is_none());
}

#[test]
fn the_primitive_picker_target_follows_the_rename() {
    use signex_app::library::state::EditorAddress;
    use signex_app::library::{PrimitivePickerState, PrimitivePickerTarget};
    let mut f = fixture();
    let renamed = f.alpha.with_file_name("alpha2.snxlib");
    f.app.library.primitive_picker = Some(PrimitivePickerState {
        kind: signex_library::PrimitiveKind::Footprint,
        target: PrimitivePickerTarget::BrowserRow(EditorAddress::new(
            f.alpha.clone(),
            "t".into(),
            signex_library::RowId::new(),
        )),
        filter: String::new(),
        error: None,
        scroll_y: 0.0,
        loose: Vec::new(),
        copy_confirm: None,
        copying: false,
        opening_library: None,
        selection: Default::default(),
    });
    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    let p = f.app.library.primitive_picker.as_ref().unwrap();
    let PrimitivePickerTarget::BrowserRow(a) = &p.target else {
        panic!("target kind changed")
    };
    assert_eq!(
        a.library_path, renamed,
        "picker still addresses the old path"
    );
}

#[test]
fn the_library_updates_modal_follows_the_rename() {
    use signex_app::library::updates_dialog::{BumpKind, LibraryUpdateEntry, LibraryUpdatesState};
    let mut f = fixture();
    let renamed = f.alpha.with_file_name("alpha2.snxlib");
    f.app.library.library_updates = Some(LibraryUpdatesState::new(
        f.prj.clone(),
        vec![LibraryUpdateEntry {
            symbol_uuid: uuid::Uuid::now_v7(),
            ref_des: "R1".into(),
            internal_pn: String::new(),
            lib_id: "L:S".into(),
            library_id: uuid::Uuid::now_v7(),
            library_name: "alpha".into(),
            row_id: signex_library::RowId::new(),
            library_path: f.alpha.clone(),
            current_version: "1.0".into(),
            latest_version: "1.1".into(),
            bump_kind: BumpKind::Minor,
            selected: false,
            conflicts: Vec::new(),
        }],
    ));
    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    let updates = f.app.library.library_updates.as_ref().unwrap();
    assert_eq!(updates.entries[0].library_path, renamed);
}

/// A pending New Library and other unsaved project edits stay unsaved: the
/// rename writes nothing but the file move and its library's own history.
#[test]
fn rename_does_not_flush_unsaved_project_state() {
    use signex_app::library::commands::PendingLibrarySpec;
    let mut f = fixture();
    let pending = f._tmp.path().join("gamma").join("gamma.snxlib");
    f.app.document_state.projects[0].pending_libraries.insert(
        uuid::Uuid::now_v7(),
        PendingLibrarySpec {
            lib_path: pending.clone(),
            enable_git: false,
            use_lfs: false,
            display_name: "gamma".into(),
        },
    );
    f.app.document_state.mark_document_dirty(&f.prj);
    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    assert!(
        !pending.exists(),
        "unsaved New Library written to disk by a rename"
    );
    assert_eq!(
        disk_library_paths(&f.prj).len(),
        2,
        "the pending library must not reach the saved project"
    );
    assert!(f.app.document_state.is_document_dirty(&f.prj));
    assert_eq!(f.app.document_state.projects[0].pending_libraries.len(), 1);
}

// ───────────── the saved project follows the rename ─────────────

fn disk_library_paths(prj: &Path) -> Vec<PathBuf> {
    parse_project(prj)
        .expect("project parses")
        .libraries
        .iter()
        .map(|e| e.path.clone())
        .collect()
}

/// After a rename, Discard / Quit / a crash leave only the disk behind. The
/// saved project must already list the renamed library, relative, and mount.
#[test]
fn a_saved_project_lists_the_renamed_library_so_reopening_mounts_it() {
    let mut f = fixture();
    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    let on_disk = parse_project(&f.prj).unwrap();
    assert_eq!(
        disk_library_paths(&f.prj),
        vec![
            PathBuf::from("alpha/alpha2.snxlib"),
            PathBuf::from("beta/beta.snxlib")
        ]
    );
    let resolved = on_disk.resolve_library_path(&on_disk.libraries[0]);
    assert!(
        prepare_mount(&resolved).is_ok(),
        "reopen after Discard cannot mount the renamed library"
    );
    assert!(
        !f.app.document_state.is_document_dirty(&f.prj),
        "memory and disk agree, so the project is not left dirty"
    );
}

/// The patch touches one entry. Other unsaved edits stay in memory, on disk
/// nothing of them appears, and the project stays dirty for them.
#[test]
fn the_project_patch_does_not_flush_other_unsaved_edits() {
    let mut f = fixture();
    f.app.document_state.projects[0]
        .data
        .variant_definitions
        .push("Unsaved".into());
    f.app.document_state.mark_document_dirty(&f.prj);
    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    let on_disk = parse_project(&f.prj).unwrap();
    assert!(
        on_disk.variant_definitions.is_empty(),
        "an unsaved edit was written by the rename"
    );
    assert_eq!(
        disk_library_paths(&f.prj)[0],
        PathBuf::from("alpha/alpha2.snxlib")
    );
    assert!(f.app.document_state.is_document_dirty(&f.prj));
    assert_eq!(
        f.app.document_state.projects[0].data.variant_definitions,
        vec!["Unsaved".to_string()]
    );
}

/// No `.snxprj` on disk yet: nothing to patch, so none is created; the
/// project stays dirty and the Messages panel says it needs saving.
#[test]
fn a_never_saved_project_is_not_created_by_the_rename() {
    let _ = diagnostics::init_logging();
    let mut f = unsaved_fixture();
    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    assert!(!f.prj.exists(), "the rename created the project file");
    assert!(f.app.document_state.is_document_dirty(&f.prj));
    assert!(
        f.app
            .document_view
            .panel_ctx
            .diagnostics
            .iter()
            .any(|d| d.message.contains("Save the project to keep the new path"))
    );
}

/// The project file cannot be written (read-only folder): the file is moved
/// back and every key stays on the old path.
#[cfg(unix)]
#[test]
fn a_failed_project_patch_rolls_the_rename_back() {
    use std::os::unix::fs::PermissionsExt;
    let _ = diagnostics::init_logging();
    let _records = rollback_records_lock();
    let mut f = fixture();
    let dir = f.prj.parent().unwrap().to_path_buf();
    let renamed = f.alpha.with_file_name("alpha2.snxlib");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();

    assert!(f.alpha.exists() && !renamed.exists(), "file not moved back");
    assert_eq!(entry_paths(&f.app)[0], PathBuf::from("alpha/alpha.snxlib"));
    assert_eq!(
        disk_library_paths(&f.prj)[0],
        PathBuf::from("alpha/alpha.snxlib")
    );
    assert!(f.app.library.library_at(&f.alpha).is_some());
    assert!(!f.app.library.is_mounted_at(&renamed));
    assert!(f.app.document_view.error_notice.is_some());
}

/// With project-scoped git on, the patched `.snxprj` is queued for a
/// follow-up commit named for the rename.
#[test]
fn a_git_enabled_project_queues_a_commit_of_the_patched_project_file() {
    let mut f = fixture();
    f.app.document_state.projects[0].data.enable_git = true;
    // One round only: running the follow-up commit task too would drain the
    // in-flight marker this test looks for.
    let task = submit_rename_task(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");
    for message in run_task_messages(task) {
        let _follow_up_commit = f.app.update(message);
    }

    let folder = f.prj.parent().unwrap();
    let mut committing = f.app.document_state.version_queue.files();
    assert!(
        committing.any(|file| file.root == folder && file.path == Path::new("proj.snxprj")),
        "the patched project file was not queued for commit"
    );
}

#[test]
fn a_project_without_git_queues_no_commit() {
    let mut f = fixture();
    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");
    assert!(f.app.document_state.version_queue.files().next().is_none());
}

/// Duplicate entries for one library all follow, in memory and on disk.
#[test]
fn duplicate_entries_for_the_library_are_all_repointed() {
    let mut f = fixture();
    let dup = entry("alpha/alpha.snxlib");
    f.app.document_state.projects[0].data.libraries.push(dup);
    write_project(&f.prj, &f.app.document_state.projects[0].data).unwrap();
    // It is what the app last saved.
    (f.app.document_state.document_saves).forget_disk_records(&f.prj);
    signex_app::test_adapter::saves_to_disk(&mut f.app);
    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    let renamed = PathBuf::from("alpha/alpha2.snxlib");
    assert_eq!(entry_paths(&f.app)[0], renamed);
    assert_eq!(entry_paths(&f.app)[2], renamed);
    assert_eq!(disk_library_paths(&f.prj)[0], renamed);
    assert_eq!(disk_library_paths(&f.prj)[2], renamed);
}

/// Disk lists the library as Shared while memory has ProjectLocal: the disk
/// file is left alone, the project is dirty, and the warning says what
/// Discard and Save will do.
#[test]
fn a_shared_disk_entry_gets_an_explicit_warning_and_a_dirty_project() {
    let _ = diagnostics::init_logging();
    let mut f = fixture();
    let mut on_disk = parse_project(&f.prj).unwrap();
    on_disk.libraries[0].kind = LibraryEntryKind::Shared;
    on_disk.libraries[0].path = f.alpha.clone();
    write_project(&f.prj, &on_disk).unwrap();
    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    assert_eq!(disk_library_paths(&f.prj)[0], f.alpha);
    assert!(f.app.document_state.is_document_dirty(&f.prj));
    assert!(
        f.app
            .document_view
            .panel_ctx
            .diagnostics
            .iter()
            .any(|d| d.message.contains("Discard keeps the old name"))
    );
}

fn lock_branch(dir: &Path) -> PathBuf {
    let repo = git2::Repository::open(dir).unwrap();
    let head = repo.head().unwrap();
    let lock = dir
        .join(".git")
        .join(format!("{}.lock", head.name().unwrap()));
    fs::write(&lock, b"").unwrap();
    lock
}

/// A commit that fails (locked branch ref) leaves HEAD and the index exactly
/// as before. The rename itself stands (#858: the file is already moved, and
/// undoing it would be a second way to lose work): the library follows it, the
/// rename is listed as uncommitted, and the next commit carries it.
#[test]
fn a_failed_rename_commit_leaves_the_index_and_head_untouched() {
    let _ = diagnostics::init_logging();
    let _records = rollback_records_lock();
    let mut f = fixture();
    let dir = f.alpha.parent().unwrap().to_path_buf();
    let renamed = f.alpha.with_file_name("alpha2.snxlib");
    let repo = git2::Repository::open(&dir).unwrap();
    let head_before = repo.head().unwrap().peel_to_commit().unwrap().id();
    let lock = lock_branch(&dir);

    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    assert!(renamed.exists() && !f.alpha.exists(), "the rename stands");
    assert!(f.app.library.library_at(&renamed).is_some());
    assert!(f.app.library.library_at(&f.alpha).is_none());
    assert_eq!(
        disk_library_paths(&f.prj)[0],
        PathBuf::from("alpha/alpha2.snxlib"),
        "the project follows the rename"
    );
    fs::remove_file(lock).unwrap();
    f.app.library.sync_uncommitted();
    let pending = f
        .app
        .library
        .uncommitted_in(&renamed)
        .expect("the rename is listed as uncommitted");
    // The generated library's Re-init commit already carries the managed
    // ignore block (#1741), so only the rename itself is pending.
    assert_eq!(pending.paths, vec!["alpha.snxlib", "alpha2.snxlib"]);
    // The failed commit touched neither HEAD nor the index.
    let idx = repo.index().unwrap();
    assert!(idx.get_path(Path::new("alpha2.snxlib"), 0).is_none());
    assert!(idx.get_path(Path::new("alpha.snxlib"), 0).is_some());
    assert_eq!(
        repo.head().unwrap().peel_to_commit().unwrap().id(),
        head_before
    );

    adapter_write(&f.app, &renamed, "after_fail");
    let tree = repo.head().unwrap().peel_to_tree().unwrap();
    assert!(
        tree.get_name("alpha.snxlib").is_none(),
        "the old name is committed as removed"
    );
    assert!(tree.get_name("alpha2.snxlib").is_some());
    assert!(
        tree.get_name(".gitignore").is_some(),
        "the ignore block is still committed"
    );
    let task = refresh_task(&mut f.app, &renamed, RefreshFollowUp::Nothing);
    settle_task(&mut f.app, task);
    assert!(f.app.library.uncommitted_in(&renamed).is_none());
}

/// A library without a repository renames cleanly.
#[test]
fn a_library_without_a_repository_renames_cleanly() {
    let mut f = fixture();
    fs::remove_dir_all(f.alpha.parent().unwrap().join(".git")).unwrap();
    let renamed = f.alpha.with_file_name("alpha2.snxlib");
    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");
    assert!(renamed.exists() && !f.alpha.exists());
    assert!(f.app.library.library_at(&renamed).is_some());
    adapter_write(&f.app, &renamed, "ng");
    assert!(!f.alpha.exists());
}

// ---- #859: the move runs on a worker; the window around it is guarded ------

/// The project file's library paths and the library's location, which is all
/// a rollback has to restore.
fn assert_rolled_back(f: &Fixture, renamed: &Path) {
    assert!(f.alpha.exists() && !renamed.exists(), "file not moved back");
    assert_eq!(entry_paths(&f.app)[0], PathBuf::from("alpha/alpha.snxlib"));
    assert_eq!(
        disk_library_paths(&f.prj)[0],
        PathBuf::from("alpha/alpha.snxlib"),
        "the saved project must list the old name again"
    );
    assert!(f.app.library.library_at(&f.alpha).is_some());
    assert!(!f.app.library.is_mounted_at(renamed));
    assert!(
        !f.app
            .document_state
            .pending_path_ops
            .library_rename_running(),
        "the registration is released once the rollback finishes"
    );
}

/// The mount cannot follow (a mount of the library started after the rename
/// did): a second worker undoes the project patch and the move, off-thread.
#[test]
fn a_mount_that_cannot_follow_rolls_the_file_and_project_back() {
    let _ = diagnostics::init_logging();
    let _records = rollback_records_lock();
    let mut f = fixture();
    let renamed = f.alpha.with_file_name("alpha2.snxlib");
    let task = submit_rename_task(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");
    f.app
        .library
        .pending_mounts
        .insert(f.alpha.clone(), MountIntent::Silent);
    settle_task(&mut f.app, task);

    assert_rolled_back(&f, &renamed);
    assert!(
        diagnostics::recent_entries().iter().any(|e| e
            .message
            .contains("the mounted library could not follow the rename")),
        "the rollback reaches the Messages panel"
    );
}

/// The project closes while the worker runs: the library is moved back
/// rather than left at a name no open project lists.
#[test]
fn a_project_closed_during_the_rename_moves_the_library_back() {
    let _ = diagnostics::init_logging();
    let _records = rollback_records_lock();
    let mut f = fixture();
    let renamed = f.alpha.with_file_name("alpha2.snxlib");
    let task = submit_rename_task(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");
    close_project(&mut f.app);
    assert!(f.app.document_state.projects.is_empty(), "it closed");
    settle_task(&mut f.app, task);

    assert!(f.alpha.exists() && !renamed.exists());
    assert_eq!(
        disk_library_paths(&f.prj)[0],
        PathBuf::from("alpha/alpha.snxlib")
    );
    assert!(
        diagnostics::recent_entries()
            .iter()
            .any(|e| e.message.contains("Library rename cancelled")),
        "a cancelled rename that changed disk warns"
    );
}

/// Until the worker reports back the mount still names the old path, so a
/// library edit that writes through the adapter is refused with a reason.
#[test]
fn a_library_write_while_the_rename_runs_is_refused() {
    let _ = diagnostics::init_logging();
    let mut f = fixture();
    let task = submit_rename_task(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    let _refused = f.app.update(Message::Library(LibraryMessage::NewComponent));
    assert!(
        diagnostics::recent_entries().iter().any(|e| e
            .message
            .starts_with("A library rename or delete is still running")),
        "the refusal leads with its cause"
    );

    settle_task(&mut f.app, task);
    assert_eq!(
        entry_paths(&f.app)[0],
        PathBuf::from("alpha/alpha2.snxlib"),
        "the rename itself still lands"
    );
}

/// A second rename of the same library while one runs never starts a worker.
#[test]
fn a_second_library_rename_while_one_runs_is_refused() {
    let mut f = fixture();
    let first = submit_rename_task(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    let second = submit_rename_task(&mut f.app, &f.alpha.clone(), "alpha3.snxlib");
    assert!(run_task_messages(second).is_empty());
    let error = f
        .app
        .ui_state
        .rename_dialog
        .as_ref()
        .and_then(|d| d.error.clone());
    assert!(
        error.is_some_and(|e| e.starts_with("A rename of alpha.snxlib is still running")),
        "the dialog says why"
    );

    settle_task(&mut f.app, first);
    assert!(f.alpha.with_file_name("alpha2.snxlib").exists());
    assert!(!f.alpha.with_file_name("alpha3.snxlib").exists());
}

/// The worker rewrites the saved `.snxprj`, so a project save in the window
/// is refused: it would write the old library name back (or be overwritten by
/// the worker's older copy) without the project ever being dirtied.
#[test]
fn saving_the_project_while_a_library_rename_runs_is_refused() {
    let _ = diagnostics::init_logging();
    let mut f = fixture();
    f.app.document_state.mark_document_dirty(&f.prj);
    let task = submit_rename_task(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    let save = f.app.update(Message::File(FileMsg::Save));
    let _ = run_task_messages(save);
    assert_eq!(
        disk_library_paths(&f.prj)[0],
        PathBuf::from("alpha/alpha.snxlib"),
        "the refused save wrote nothing"
    );
    assert!(
        diagnostics::recent_entries()
            .iter()
            .any(|e| e.message.contains(
                "proj.snxprj cannot be saved while the rename of alpha.snxlib updates the project's files"
            )),
        "the refusal names its cause"
    );

    settle_task(&mut f.app, task);
    assert_eq!(
        disk_library_paths(&f.prj)[0],
        PathBuf::from("alpha/alpha2.snxlib")
    );
}

/// A project rename overlapping a library rename of the same project is
/// refused: both rewrite the `.snxprj`.
#[test]
fn a_project_rename_during_a_library_rename_is_refused() {
    let mut f = fixture();
    let task = submit_rename_task(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    f.app.ui_state.rename_dialog = Some(Box::new(RenameDialogState {
        project_id: None,
        target_path: f.prj.clone(),
        tree_path: vec![0],
        buffer: "other".to_string(),
        error: None,
        is_project_rename: true,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }));
    let second = f.app.update(Message::Rename(RenameMsg::Submit));
    assert!(run_task_messages(second).is_empty());
    let error = f
        .app
        .ui_state
        .rename_dialog
        .as_ref()
        .and_then(|d| d.error.clone());
    assert!(error.is_some_and(|e| {
        e.starts_with("proj.snxprj cannot be renamed while the rename of alpha.snxlib")
    }));

    settle_task(&mut f.app, task);
    assert!(f.prj.exists(), "the project file kept its name");
}

/// Reopening the project during its library rename would mount the new path
/// under a rename that can still roll back.
#[test]
fn reopening_the_project_during_a_library_rename_is_refused() {
    let _ = diagnostics::init_logging();
    let mut f = fixture();
    let task = submit_rename_task(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    let reopen = f
        .app
        .update(Message::File(FileMsg::Opened(Some(f.prj.clone()))));
    settle_task(&mut f.app, reopen);
    assert!(
        diagnostics::recent_entries().iter().any(|e| e
            .message
            .contains("proj.snxprj cannot be opened while the rename of alpha.snxlib updates the project's files")),
        "the refusal names its cause"
    );

    settle_task(&mut f.app, task);
}

/// Quitting between the move and its completion would leave the project
/// naming the old file with no prompt, so the quit is held.
#[test]
fn quit_is_held_while_a_rename_runs() {
    let _ = diagnostics::init_logging();
    let mut f = fixture();
    let task = submit_rename_task(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    let quit = f
        .app
        .update(Message::Window(signex_app::app::WindowMsg::CloseMainWindow));
    assert!(run_task_messages(quit).is_empty(), "no close was started");
    assert!(
        f.app.document_view.error_notice.is_some(),
        "the user sees why the quit did nothing, not only the Messages panel"
    );
    assert!(diagnostics::recent_entries().iter().any(|e| {
        e.message
            .starts_with("A rename or delete is still running, so the app was not closed")
    }),);
    settle_task(&mut f.app, task);
}

/// A quit prompt that was already open when a move started must not exit
/// mid-move: confirming it is held, the prompt stays up, and the reason is
/// logged.
#[test]
fn confirming_an_open_quit_prompt_is_held_while_a_rename_runs() {
    let _ = diagnostics::init_logging();
    let mut f = fixture();
    f.app.document_state.mark_document_dirty(&f.prj);
    let _prompt = f
        .app
        .update(Message::Window(signex_app::app::WindowMsg::CloseMainWindow));
    assert!(f.app.ui_state.app_quit_confirm.is_some(), "prompt is up");
    let task = submit_rename_task(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    let confirm = f.app.update(Message::Project(
        signex_app::app::ProjectMsg::AppQuitConfirm(
            signex_app::app::ProjectCloseChoice::DiscardAll,
        ),
    ));
    assert!(run_task_messages(confirm).is_empty(), "no exit was started");
    assert!(f.app.ui_state.app_quit_confirm.is_some(), "prompt stays up");
    assert!(diagnostics::recent_entries().iter().any(|e| {
        e.message
            .starts_with("A rename or delete is still running, so the app was not closed")
    }),);
    settle_task(&mut f.app, task);
}

/// A sheet whose companion project is being rewritten opens without it and
/// the Messages panel names the real cause, not a parse failure.
#[test]
fn opening_a_sheet_with_a_busy_companion_project_says_why() {
    let _ = diagnostics::init_logging();
    let mut f = fixture();
    let sheet = f.prj.with_file_name("proj.snxsch");
    fs::write(&sheet, b"x").unwrap();
    let task = submit_rename_task(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    let _open = f
        .app
        .update(Message::File(FileMsg::Opened(Some(sheet.clone()))));
    assert!(
        diagnostics::recent_entries().iter().any(|e| e
            .message
            .contains("proj.snxprj cannot be opened while the rename of alpha.snxlib")
            && e.message.contains("opens without its project")),
        "the busy companion is named"
    );
    assert!(
        !diagnostics::recent_entries()
            .iter()
            .any(|e| e.message.contains("Failed to parse companion project")),
    );
    settle_task(&mut f.app, task);
}

/// A `LibraryRenamed` completion handled twice must not start a rollback: it
/// would move the `.snxlib` back while memory already names the new path.
#[test]
fn a_duplicate_library_completion_is_ignored() {
    let _ = diagnostics::init_logging();
    let mut f = fixture();
    let renamed = f.alpha.with_file_name("alpha2.snxlib");
    let task = submit_rename_task(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");
    let messages = run_task_messages(task);
    let mut twice = messages.clone();
    twice.extend(messages);

    let mut pending = Vec::new();
    for message in twice {
        pending.push(f.app.update(message));
    }
    for task in pending {
        settle_task(&mut f.app, task);
    }

    assert!(renamed.exists(), "the library stays at its new name");
    assert!(!f.alpha.exists(), "no rollback moved it back");
    assert_eq!(
        entry_paths(&f.app)[0],
        PathBuf::from("alpha/alpha2.snxlib"),
        "memory and disk agree"
    );
}

// ---- decision 1 Stage A: characterization ----------------------------------

/// B2: the move and the project patch landed, the mount cannot follow, and the
/// rollback task is held. In that window a project save is refused while the
/// rename's slot is held. The rollback then puts the file and the project
/// back.
#[test]
fn before_a_library_rollback_a_project_save_is_refused() {
    let _ = diagnostics::init_logging();
    let _records = rollback_records_lock();
    let mut f = fixture();
    let renamed = f.alpha.with_file_name("alpha2.snxlib");
    f.app.document_state.projects[0].data.description = Some("unsaved".to_string());
    f.app.document_state.mark_document_dirty(&f.prj);
    let task = submit_rename_task(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");
    f.app
        .library
        .pending_mounts
        .insert(f.alpha.clone(), MountIntent::Silent);
    let rollbacks: Vec<iced::Task<Message>> = run_task_messages(task)
        .into_iter()
        .map(|message| f.app.update(message))
        .collect();
    assert!(
        renamed.exists() && !f.alpha.exists(),
        "rollback not run yet"
    );
    assert!(
        f.app
            .document_state
            .pending_path_ops
            .library_rename_running()
    );
    let patched = fs::read(&f.prj).unwrap();

    let save = f.app.update(Message::File(FileMsg::Save));
    let _ = run_task_messages(save);
    assert_eq!(
        fs::read(&f.prj).unwrap(),
        patched,
        "the project save wrote nothing"
    );
    let refusal = "proj.snxprj cannot be saved while the rename of alpha.snxlib";
    assert!(
        diagnostics::recent_entries()
            .iter()
            .any(|e| e.message.contains(refusal))
    );

    for rollback in rollbacks {
        settle_task(&mut f.app, rollback);
    }

    assert_rolled_back(&f, &renamed);
    assert_eq!(parse_project(&f.prj).unwrap().description, None);
    assert!(f.app.document_state.is_document_dirty(&f.prj));
}

/// B2, the drafts' half: a footprint of the library is not written either in
/// that window; its edits stay open and unsaved.
#[test]
fn before_a_library_rollback_a_draft_save_is_refused() {
    let _ = diagnostics::init_logging();
    let _records = rollback_records_lock();
    let mut f = fixture();
    let task = submit_rename_task(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");
    f.app
        .library
        .pending_mounts
        .insert(f.alpha.clone(), MountIntent::Silent);
    let rollbacks: Vec<iced::Task<Message>> = run_task_messages(task)
        .into_iter()
        .map(|message| f.app.update(message))
        .collect();
    let (draft, draft_bytes) = open_dirty_footprint_in_alpha(&mut f);

    let draft_save = f
        .app
        .update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
            path: draft.clone(),
            msg: PrimitiveEdit::Save,
        }));
    for message in run_task_messages(draft_save) {
        let _ = f.app.update(message);
    }
    let written = fs::read(&draft).unwrap() != draft_bytes;
    for rollback in rollbacks {
        settle_task(&mut f.app, rollback);
    }

    assert!(
        !written,
        "the draft save wrote during the rename's rollback window"
    );
    assert!(f.app.document_state.is_document_dirty(&draft));
}

/// An existing footprint of `alpha`, open with an unsaved edit behind its
/// tab; returns its path and the bytes on disk.
fn open_dirty_footprint_in_alpha(f: &mut Fixture) -> (PathBuf, Vec<u8>) {
    use signex_app::app::FootprintDocument;
    use signex_library::FootprintFile;

    let fpt = fs::read_dir(f.alpha.parent().unwrap().join("footprints"))
        .expect("footprints dir")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "snxfpt"))
        .expect("a footprint file");
    let bytes = fs::read(&fpt).expect("read");
    let file = FootprintFile::from_toml_str(&String::from_utf8_lossy(&bytes)).expect("parse");
    let mut editor = FootprintDocument::new(fpt.clone(), file);
    editor.draft.file.footprints[0].name.push_str(" edited");
    editor.mark_dirty();
    f.app
        .document_state
        .footprint_editors
        .insert(fpt.clone(), editor);
    f.app.document_state.mark_document_dirty(&fpt);
    f.app.document_state.tabs.push(TabInfo {
        title: "fp".into(),
        path: fpt.clone(),
        project_id: Some(f.project_id),
        kind: TabKind::FootprintEditor(fpt.clone()),
    });
    f.app.document_state.active_tab = f.app.document_state.tabs.len() - 1;
    (fpt, bytes)
}

/// An unreadable `.snxprj` does not stop a library rename, as it does not a
/// sheet's: the damaged file is left as it is, and the project waits for a
/// save that lists the new name (write-ledger.md, E3).
#[test]
fn a_library_rename_with_an_unreadable_project_file_leaves_the_project_to_save() {
    let _ = diagnostics::init_logging();
    let _records = rollback_records_lock();
    let mut f = fixture();
    let renamed = f.alpha.with_file_name("alpha2.snxlib");
    fs::write(&f.prj, b"{ broken").unwrap();

    submit_rename(&mut f.app, &f.alpha.clone(), "alpha2.snxlib");

    assert!(!f.alpha.exists() && renamed.exists(), "renamed");
    assert_eq!(fs::read(&f.prj).unwrap(), b"{ broken", "not overwritten");
    assert_eq!(entry_paths(&f.app)[0], PathBuf::from("alpha/alpha2.snxlib"));
    assert!(f.app.library.library_at(&renamed).is_some());
    assert!(f.app.document_state.is_document_dirty(&f.prj));
    assert!(
        diagnostics::recent_entries()
            .iter()
            .any(|e| e.message.contains("Save the project to keep the new path"))
    );
}
