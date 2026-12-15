//! #859 — synchronous disk writers wait for an in-flight document write.
//!
//! A sheet rename moves the file and a History restore rewrites it. A save
//! still running for that path must finish first, or it lands afterwards
//! and resurrects the old file. A restore clicked meanwhile is refused.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::StreamExt;
use signex_app::app::{
    LoadedProject, Message, RemoveChoice, RemoveDialogState, RemoveMsg, RenameDialogState,
    RenameMsg, Signex, TabInfo, TabKind,
};
use signex_app::dock::DockMessage;
use signex_app::panels::PanelMsg;
use signex_app::persist::{DocumentSaves, DocumentSink};
use signex_i18n::RenderTranslatable as _;
use signex_library::adapters::local_git_project::LocalGitProjectAdapter;
use signex_types::project::ProjectData;
use signex_types::schematic::SchematicSheet;
use tempfile::TempDir;

/// Writes the real file, but only after the test lets it.
struct GatedFileSink {
    entered: Mutex<mpsc::Sender<()>>,
    proceed: Mutex<mpsc::Receiver<()>>,
}

impl DocumentSink for GatedFileSink {
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.entered.lock().unwrap().send(()).unwrap();
        self.proceed.lock().unwrap().recv().unwrap();
        std::fs::write(path, bytes)
    }
}

fn sheet(paper: &str) -> SchematicSheet {
    SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: paper.to_string(),
        ..Default::default()
    }
}

fn sheet_text(paper: &str) -> String {
    signex_types::format::SnxSchematic::new(sheet(paper))
        .write_string()
        .unwrap()
}

/// App with a project at `dir` and a dirty schematic open at `path`, whose
/// saves go through a gated sink.
fn app_with_gated_sheet(dir: &Path, path: &Path) -> (Signex, mpsc::Receiver<()>, mpsc::Sender<()>) {
    let (entered_tx, entered_rx) = mpsc::channel();
    let (proceed_tx, proceed_rx) = mpsc::channel();
    let (mut app, _boot) = Signex::new();
    app.document_state.document_saves = DocumentSaves::new(Arc::new(GatedFileSink {
        entered: Mutex::new(entered_tx),
        proceed: Mutex::new(proceed_rx),
    }));
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(LoadedProject {
        id,
        path: dir.join("P.snxprj"),
        data: ProjectData {
            document_id: None,
            description: None,
            name: "P".into(),
            dir: dir.to_string_lossy().into_owned(),
            schematic_root: None,
            pcb_file: None,
            sheets: Vec::new(),
            variant_definitions: Vec::new(),
            active_variant: None,
            variant_settings: Default::default(),
            libraries: Vec::new(),
            enable_git: false,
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
        pending_libraries: Default::default(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    app.document_state.active_project = Some(id);
    let mut engine = signex_engine::Engine::new(sheet("A3")).unwrap();
    engine.set_path(Some(path.to_path_buf()));
    app.document_state
        .engines
        .insert(path.to_path_buf(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "doc".into(),
        path: path.to_path_buf(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path.to_path_buf());
    app.document_state.mark_document_dirty(path);
    (app, entered_rx, proceed_tx)
}

fn run(task: iced::Task<Message>) -> Vec<Message> {
    let Some(mut stream) = iced_runtime::task::into_stream(task) else {
        return Vec::new();
    };
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let mut out = Vec::new();
        while let Some(action) = stream.next().await {
            if let iced_runtime::Action::Output(message) = action {
                out.push(message);
            }
        }
        out
    })
}

/// Start a Save and wait until its write is inside the sink. Returns the
/// thread that drives the save task.
fn start_gated_save(
    app: &mut Signex,
    entered: &mpsc::Receiver<()>,
) -> std::thread::JoinHandle<Vec<Message>> {
    let save = app.update(Message::File(signex_app::app::FileMsg::Save));
    let driver = std::thread::spawn(move || run(save));
    entered
        .recv_timeout(Duration::from_secs(5))
        .expect("the write is inside the sink");
    driver
}

/// Release the gated write only once a caller is blocked in the save
/// barrier, so the operation under test is known to be waiting, not raced.
/// Joins to whether a caller was seen; when none comes the observer's hang
/// bound gives up and the write is released anyway, so a missing wait shows
/// as the late write landing rather than as a hang.
fn release_once_waiting(app: &Signex, proceed: mpsc::Sender<()>) -> std::thread::JoinHandle<bool> {
    let barrier = app.document_state.document_saves.barrier();
    std::thread::spawn(move || {
        let waited = std::panic::catch_unwind(|| barrier.until_waiting(1)).is_ok();
        let _ = proceed.send(());
        waited
    })
}

#[test]
fn renaming_a_sheet_waits_for_its_in_flight_save_and_does_not_resurrect_the_old_file() {
    let tmp = TempDir::new().unwrap();
    let old: PathBuf = tmp.path().join("Power.snxsch");
    let new: PathBuf = tmp.path().join("PSU.snxsch");
    std::fs::write(&old, b"on disk").unwrap();
    let (mut app, entered, proceed) = app_with_gated_sheet(tmp.path(), &old);

    let driver = start_gated_save(&mut app, &entered);
    let releaser = release_once_waiting(&app, proceed);
    app.ui_state.rename_dialog = Some(Box::new(RenameDialogState {
        project_id: None,
        target_path: old.clone(),
        tree_path: vec![0],
        buffer: "PSU.snxsch".to_string(),
        error: None,
        is_project_rename: false,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }));
    crate::settle_support::settle(&mut app, Message::Rename(RenameMsg::Submit));
    assert!(
        releaser.join().unwrap(),
        "the rename never waited for the in-flight save"
    );
    for message in driver.join().unwrap() {
        let _ = app.update(message);
    }

    assert!(!old.exists(), "the in-flight write recreated the old name");
    assert!(new.exists());
    assert!(
        !app.document_state.engines.contains_key(&old),
        "the old key must not be revived by the completion"
    );
}

#[test]
fn a_history_restore_clicked_during_an_in_flight_save_is_refused_and_lands_after_it() {
    signex_library::git_identity::test_identity::install();
    let tmp = TempDir::new().unwrap();
    let path: PathBuf = tmp.path().join("Power.snxsch");
    let restored = sheet_text("A4");
    std::fs::write(&path, &restored).unwrap();
    let adapter = LocalGitProjectAdapter::open_or_init(tmp.path().to_path_buf()).unwrap();
    let sha = adapter
        .commit_path(Path::new("Power.snxsch"), "add sheet")
        .unwrap()
        .expect("the sheet changed, so a commit is made")
        .to_string();
    let (mut app, entered, proceed) = app_with_gated_sheet(tmp.path(), &path);
    // The list is loaded, so the clicks reach the in-flight-save check
    // instead of the "history is not loaded" refusal before it.
    crate::settle_support::list_active_history(&mut app);
    let click = |app: &mut Signex| {
        app.update(Message::Dock(DockMessage::Panel(
            PanelMsg::HistoryRestoreClicked { sha: sha.clone() },
        )))
    };

    let driver = start_gated_save(&mut app, &entered);
    // A restore that is not refused blocks in the barrier: the save is then
    // released, so the restore lands and the check below fails, not hangs.
    let _guard = release_once_waiting(&app, proceed.clone());
    // A dirty sheet makes Restore a two-click confirm; click twice. The
    // second click is refused: the save's commit would otherwise record
    // the restored bytes under its own label.
    for task in [click(&mut app), click(&mut app)] {
        assert!(run(task).is_empty(), "no restore worker was started");
    }
    assert!(!app.document_state.pending_restores.contains(&path));
    let refusal = app
        .document_view
        .error_notice
        .take()
        .expect("the restore was refused with a notice")
        .detail
        .render_en_us();
    assert!(
        refusal.contains("is still saving"),
        "refused for the in-flight save, not another reason: {refusal}"
    );
    proceed.send(()).unwrap();
    for message in driver.join().unwrap() {
        let _ = app.update(message);
    }
    assert_ne!(
        std::fs::read_to_string(&path).unwrap(),
        restored,
        "the save's own bytes are on disk"
    );

    // The save is done: the restore now goes ahead and lands.
    for message in run(click(&mut app)) {
        let _ = app.update(message);
    }
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        restored,
        "the restore landed after the save"
    );
    // #2668 (Caner 2026-11-29): the restored engine is what the file now
    // holds, so the sheet reads clean, as the PCB and primitive restores do.
    assert!(
        !app.document_state.is_document_dirty(&path),
        "the restored engine matches the restored file"
    );
}

/// The restore job's own barrier wait (`RestoreJob::run`), apart from the
/// refusal above: a restore of another sheet is not refused, and its worker
/// must not write until every document write in flight has finished.
#[test]
fn a_restore_of_another_sheet_waits_in_the_barrier_for_the_write_in_flight() {
    signex_library::git_identity::test_identity::install();
    let tmp = TempDir::new().unwrap();
    let saving: PathBuf = tmp.path().join("Power.snxsch");
    let other: PathBuf = tmp.path().join("Logic.snxsch");
    std::fs::write(&saving, b"on disk").unwrap();
    let restored = sheet_text("A4");
    std::fs::write(&other, &restored).unwrap();
    let repo = LocalGitProjectAdapter::open_or_init(tmp.path().to_path_buf()).unwrap();
    let sha = repo
        .commit_path(Path::new("Logic.snxsch"), "add sheet")
        .unwrap()
        .expect("the sheet changed, so a commit is made")
        .to_string();
    let before = sheet_text("A3");
    std::fs::write(&other, &before).unwrap();
    let (mut app, entered, proceed) = app_with_gated_sheet(tmp.path(), &saving);
    let driver = start_gated_save(&mut app, &entered);

    // Show the other, clean sheet and click Restore on its listed history.
    let mut engine = signex_engine::Engine::new(sheet("A3")).unwrap();
    engine.set_path(Some(other.clone()));
    app.document_state.engines.insert(other.clone(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "other".into(),
        path: other.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 1;
    app.document_state.active_path = Some(other.clone());
    crate::settle_support::list_active_history(&mut app);
    let releaser = release_once_waiting(&app, proceed);
    let restore = app.update(Message::Dock(DockMessage::Panel(
        PanelMsg::HistoryRestoreClicked { sha },
    )));
    assert!(
        app.document_state.pending_restores.contains(&other),
        "the restore of a sheet that is not saving starts"
    );
    let restoring = std::thread::spawn(move || run(restore));

    assert!(
        releaser.join().unwrap(),
        "the restore never waited for the write in flight"
    );
    for message in driver.join().unwrap() {
        let _ = app.update(message);
    }
    for message in restoring.join().unwrap() {
        let _ = app.update(message);
    }
    assert_eq!(
        std::fs::read_to_string(&other).unwrap(),
        restored,
        "the restore landed once the write was done"
    );
}

#[test]
fn deleting_a_file_waits_for_its_in_flight_save_and_it_stays_deleted() {
    let tmp = TempDir::new().unwrap();
    let path: PathBuf = tmp.path().join("Power.snxsch");
    std::fs::write(&path, b"on disk").unwrap();
    let (mut app, entered, proceed) = app_with_gated_sheet(tmp.path(), &path);

    let driver = start_gated_save(&mut app, &entered);
    let releaser = release_once_waiting(&app, proceed);
    app.ui_state.remove_dialog = Some(RemoveDialogState {
        target_path: path.clone(),
        tree_path: vec![0],
        project_id: None,
        display_name: "Power.snxsch".to_string(),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: false,
        choice: None,
    });
    crate::settle_support::settle(
        &mut app,
        Message::Remove(RemoveMsg::Confirm(RemoveChoice::DeleteFile)),
    );
    assert!(
        releaser.join().unwrap(),
        "the delete never waited for the in-flight save"
    );
    for message in driver.join().unwrap() {
        let _ = app.update(message);
    }

    assert!(
        !path.exists(),
        "the in-flight write recreated the deleted file"
    );
    assert!(!app.document_state.engines.contains_key(&path));
}

/// Decision 1 Stage A (B9): Close Project ▸ Save All goes through the async
/// Save All, not `save_held_path`: with a gated write in flight it returns at
/// once and writes nothing on the update thread; once the gate opens the
/// newer edit lands and the project closes.
#[test]
fn close_project_save_all_with_a_gated_write_in_flight_returns_without_writing() {
    let _ = signex_app::diagnostics::init_logging();
    let tmp = TempDir::new().unwrap();
    let path: PathBuf = tmp.path().join("Power.snxsch");
    std::fs::write(&path, b"on disk").unwrap();
    let (mut app, entered, proceed) = app_with_gated_sheet(tmp.path(), &path);
    let project = app.document_state.projects[0].id;
    app.document_state.tabs[0].project_id = Some(project);
    app.document_state.projects[0].data.sheets = vec![
        serde_json::from_value(serde_json::json!({
            "name": "Power", "filename": "Power.snxsch",
            "symbols_count": 0, "wires_count": 0, "labels_count": 0,
        }))
        .unwrap(),
    ];
    let save = app.update(Message::File(signex_app::app::FileMsg::Save));
    let driver = std::thread::spawn(move || run(save));
    entered
        .recv_timeout(Duration::from_secs(5))
        .expect("the A3 write is inside the sink");
    app.document_state
        .engines
        .get_mut(&path)
        .unwrap()
        .execute(signex_engine::Command::SetPaperSize {
            paper_size: "A2".to_string(),
        })
        .unwrap();
    app.document_state.mark_document_dirty(&path);
    crate::close_support::close_first_project(&mut app);
    assert!(
        app.ui_state.project_close_confirm.is_some(),
        "the prompt is up"
    );
    let releaser = release_after_bound(proceed.clone(), Duration::from_secs(5));

    let close = app.update(Message::Project(signex_app::app::ProjectMsg::CloseConfirm(
        signex_app::app::ProjectCloseChoice::SaveAll,
    )));
    let at_return = std::fs::read(&path).unwrap();
    proceed.send(()).unwrap();
    proceed.send(()).unwrap();
    crate::settle_support::settle_task(&mut app, close);
    for message in driver.join().unwrap() {
        let follow_up = app.update(message);
        crate::settle_support::settle_task(&mut app, follow_up);
    }
    drop(releaser);

    assert_eq!(at_return, b"on disk", "Save All returned without writing");
    assert_eq!(
        paper_on_disk(&path),
        "A2",
        "the newer edit landed after the gate"
    );
    assert!(!app.document_state.is_document_dirty(&path));
    assert!(app.document_state.projects.is_empty(), "the project closed");
}

/// Release one gated write after `bound` unless dropped first. Bounded only
/// so a regression that blocks the update thread fails instead of hanging.
fn release_after_bound(proceed: mpsc::Sender<()>, bound: Duration) -> mpsc::Sender<()> {
    let (stop, stopped) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        if stopped.recv_timeout(bound) == Err(mpsc::RecvTimeoutError::Timeout) {
            let _ = proceed.send(());
        }
    });
    stop
}

fn paper_on_disk(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap();
    signex_types::format::SnxSchematic::parse(&text)
        .map(|parsed| parsed.sheet.paper_size)
        .unwrap_or_else(|_| format!("unparsable: {text}"))
}

/// Decision 1 Stage A (B9): the Exclude prompt's Save goes through the async
/// Save All since #3734; the synchronous `save_held_path` has no production
/// caller. With a gated write in flight the Save returns without writing, and
/// the sheet is excluded only once the prompt's newer write landed. The test
/// lets the gated write finish before the prompt's write starts; which of two
/// overlapping writes lands last is the save ledger's ordering, pinned by the
/// other tests in this file.
#[test]
fn the_exclude_prompt_save_returns_without_writing_and_excludes_only_once_its_write_landed() {
    let _ = signex_app::diagnostics::init_logging();
    let tmp = TempDir::new().unwrap();
    let path: PathBuf = tmp.path().join("Power.snxsch");
    std::fs::write(&path, b"on disk").unwrap();
    let (mut app, entered, proceed) = app_with_gated_sheet(tmp.path(), &path);
    list_the_sheet_in_the_project(&mut app);
    let save = app.update(Message::File(signex_app::app::FileMsg::Save));
    let driver = std::thread::spawn(move || run(save));
    entered
        .recv_timeout(Duration::from_secs(5))
        .expect("the A3 write is inside the sink");
    app.document_state
        .engines
        .get_mut(&path)
        .unwrap()
        .execute(signex_engine::Command::SetPaperSize {
            paper_size: "A2".to_string(),
        })
        .unwrap();
    app.document_state.mark_document_dirty(&path);
    app.ui_state.remove_dialog = Some(RemoveDialogState {
        target_path: path.clone(),
        tree_path: vec![0],
        project_id: None,
        display_name: "Power.snxsch".to_string(),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: false,
        choice: None,
    });
    let _prompt = app.update(Message::Remove(RemoveMsg::Confirm(
        RemoveChoice::ExcludeFromProject,
    )));
    assert!(
        app.ui_state
            .remove_dialog
            .as_ref()
            .is_some_and(|d| d.unsaved_prompt),
        "the unsaved prompt is up"
    );
    let releaser = release_after_bound(proceed.clone(), Duration::from_secs(5));

    let prompt_save = app.update(Message::Remove(RemoveMsg::ExcludeDirty(
        signex_app::app::ExcludeDirtyChoice::Save,
    )));
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"on disk",
        "returned without writing"
    );
    assert!(listed(&app), "not excluded before any write landed");

    proceed.send(()).unwrap();
    let gated = driver.join().unwrap();
    assert_eq!(paper_on_disk(&path), "A3", "the gated write landed");
    assert!(
        listed(&app),
        "not excluded before the prompt's write landed"
    );

    proceed.send(()).unwrap();
    crate::settle_support::settle_task(&mut app, prompt_save);
    assert_eq!(
        paper_on_disk(&path),
        "A2",
        "the prompt's newer write landed last"
    );
    assert!(!listed(&app), "excluded once the write landed");

    for message in gated {
        let follow_up = app.update(message);
        crate::settle_support::settle_task(&mut app, follow_up);
    }
    drop(releaser);
    assert_eq!(
        paper_on_disk(&path),
        "A2",
        "the late completion wrote nothing"
    );
    assert!(!app.document_state.is_document_dirty(&path));
    assert!(app.ui_state.remove_dialog.is_none());
}

/// List `Power.snxsch` in the gated app's project and tie its tab to it.
fn list_the_sheet_in_the_project(app: &mut Signex) {
    let project = app.document_state.projects[0].id;
    app.document_state.tabs[0].project_id = Some(project);
    app.document_state.projects[0].data.sheets = vec![
        serde_json::from_value(serde_json::json!({
            "name": "Power", "filename": "Power.snxsch",
            "symbols_count": 0, "wires_count": 0, "labels_count": 0,
        }))
        .unwrap(),
    ];
}

/// Whether the project still lists `Power.snxsch`.
fn listed(app: &Signex) -> bool {
    app.document_state.projects[0]
        .data
        .sheets
        .iter()
        .any(|s| s.filename == "Power.snxsch")
}
