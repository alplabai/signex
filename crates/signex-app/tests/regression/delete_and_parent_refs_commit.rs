//! #1849 — deleting a project file and renaming a sheet change files on disk
//! at once, so everything that names them on disk has to change with them:
//! the saved `.snxprj` entry (Delete) and the sheet-symbol filename in every
//! parent sheet (Rename). Discard All, a quit without saving or a crash must
//! never leave a `(missing)` row or a parent that points at the old filename,
//! and the commit must not write other unsaved edits the user may discard.
//!
//! Every assertion reads the files back from disk, as a reopen would.

use signex_app::app::{
    CaseProbeOutcome, ContextMenuMsg, FileMsg, LoadedProject, Message, ProjectId, RemoveChoice,
    RemoveDialogState, RemoveMsg, RenameDialogState, RenameMsg, Signex, TabContextAction,
};
use signex_app::library::LibraryMessage;
use signex_app::persist::ContentHash;
use signex_i18n::RenderTranslatable;
use signex_types::format::SnxSchematic;
use signex_types::project::{ProjectData, SheetEntry, parse_project, write_project};
use signex_types::schematic::{ChildSheet, FillType, Point, SchematicSheet};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

struct Fixture {
    app: Signex,
    _tmp: TempDir,
    dir: PathBuf,
    prj: PathBuf,
    project: ProjectId,
}

fn sheet(paper: &str, children: &[&str]) -> SchematicSheet {
    SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: paper.to_string(),
        child_sheets: children
            .iter()
            .map(|f| ChildSheet {
                uuid: uuid::Uuid::now_v7(),
                name: (*f).to_string(),
                filename: (*f).to_string(),
                position: Point::new(0.0, 0.0),
                size: (10.0, 10.0),
                stroke_width: 0.0,
                fill: FillType::None,
                stroke_color: None,
                fill_color: None,
                fields_autoplaced: false,
                pins: Vec::new(),
                instances: Vec::new(),
                library_sheet: None,
                name_font: Default::default(),
                filename_font: Default::default(),
            })
            .collect(),
        ..Default::default()
    }
}

fn write_sheet(path: &Path, s: SchematicSheet) {
    let text = SnxSchematic::new(s).write_string().expect("serialise");
    std::fs::write(path, text).expect("write sheet");
}

fn entry(filename: &str) -> SheetEntry {
    SheetEntry {
        name: filename.to_string(),
        filename: filename.to_string(),
        symbols_count: 0,
        wires_count: 0,
        labels_count: 0,
        unknown: Default::default(),
    }
}

/// `Root.snxsch` places `Child.snxsch`; `Other.snxsch` is a plain page. All
/// three are listed in the saved `Proj.snxprj`, which is loaded and clean.
fn fixture() -> Fixture {
    let _ = signex_app::diagnostics::init_logging();
    let tmp = TempDir::new().expect("tempdir");
    let dir = tmp.path().to_path_buf();
    let prj = dir.join("Proj.snxprj");
    write_sheet(&dir.join("Root.snxsch"), sheet("A4", &["Child.snxsch"]));
    write_sheet(&dir.join("Child.snxsch"), sheet("A4", &[]));
    write_sheet(&dir.join("Other.snxsch"), sheet("A4", &[]));
    let data = ProjectData {
        document_id: None,
        description: None,
        name: "Proj".to_string(),
        dir: dir.to_string_lossy().into_owned(),
        schematic_root: Some("Root.snxsch".to_string()),
        pcb_file: None,
        sheets: vec![
            entry("Root.snxsch"),
            entry("Child.snxsch"),
            entry("Other.snxsch"),
        ],
        variant_definitions: Vec::new(),
        active_variant: None,
        variant_settings: Default::default(),
        libraries: Vec::new(),
        enable_git: false,
        rules: Default::default(),
        net_classes: Default::default(),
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
    };
    write_project(&prj, &data).expect("write project");
    let (mut app, _task) = Signex::new();
    let project = app.document_state.mint_project_id();
    app.document_state.projects.push(LoadedProject {
        id: project,
        path: prj.clone(),
        data,
        pending_libraries: HashMap::new(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    app.document_state.active_project = Some(project);
    Fixture {
        app,
        _tmp: tmp,
        dir,
        prj,
        project,
    }
}

fn delete(f: &mut Fixture, name: &str) {
    f.app.ui_state.remove_dialog = Some(RemoveDialogState {
        target_path: f.dir.join(name),
        tree_path: vec![0],
        project_id: Some(f.project),
        display_name: name.to_string(),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: false,
        choice: None,
    });
    crate::settle_support::settle(
        &mut f.app,
        Message::Remove(RemoveMsg::Confirm(RemoveChoice::DeleteFile)),
    );
}

fn rename(f: &mut Fixture, name: &str, buffer: &str) {
    f.app.ui_state.rename_dialog = Some(Box::new(RenameDialogState {
        project_id: None,
        target_path: f.dir.join(name),
        tree_path: vec![0],
        buffer: buffer.to_string(),
        error: None,
        is_project_rename: false,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }));
    crate::settle_support::settle(&mut f.app, Message::Rename(RenameMsg::Submit));
}

/// The project as a reopen would read it.
fn reopened(f: &Fixture) -> ProjectData {
    parse_project(&f.prj).expect("the saved project parses")
}

fn names(data: &ProjectData) -> Vec<String> {
    data.sheets.iter().map(|s| s.filename.clone()).collect()
}

/// Every page the reopened project lists must exist on disk: no `(missing)`.
fn assert_no_missing_rows(f: &Fixture) {
    for page in names(&reopened(f)) {
        assert!(f.dir.join(&page).exists(), "{page} is listed but missing");
    }
}

/// The sheet file as a reopen would read it.
fn sheet_on_disk(path: &Path) -> SchematicSheet {
    let text = std::fs::read_to_string(path).expect("read sheet");
    SnxSchematic::parse(&text).expect("parse sheet").sheet
}

fn child_files(path: &Path) -> Vec<String> {
    sheet_on_disk(path)
        .child_sheets
        .iter()
        .map(|c| c.filename.clone())
        .collect()
}

/// Open `Root.snxsch` in an engine whose in-memory sheet is `memory`.
fn open_root(f: &mut Fixture, memory: SchematicSheet) {
    let root = f.dir.join("Root.snxsch");
    let engine = signex_engine::Engine::new_with_path(memory, Some(root.clone())).expect("engine");
    f.app.document_state.engines.insert(root, engine);
}

// ---- delete ---------------------------------------------------------------

#[test]
fn delete_then_discard_all_reopens_without_a_missing_row() {
    let mut f = fixture();
    delete(&mut f, "Other.snxsch");

    assert!(!f.dir.join("Other.snxsch").exists());
    assert_eq!(
        names(&reopened(&f)),
        ["Root.snxsch", "Child.snxsch"],
        "the saved project no longer lists the deleted sheet"
    );
    assert_no_missing_rows(&f);
    assert!(
        !f.app.document_state.is_document_dirty(&f.prj),
        "the entry was committed with the delete, so nothing is left unsaved"
    );
    assert_eq!(
        names(&f.app.document_state.projects[0].data),
        ["Root.snxsch", "Child.snxsch"]
    );
}

#[test]
fn delete_does_not_write_other_unsaved_project_edits() {
    let mut f = fixture();
    f.app.document_state.projects[0].data.description = Some("unsaved note".to_string());
    f.app.document_state.mark_document_dirty(&f.prj);

    delete(&mut f, "Other.snxsch");

    let saved = reopened(&f);
    assert_eq!(names(&saved), ["Root.snxsch", "Child.snxsch"]);
    assert_eq!(saved.description, None, "the unsaved note stays unsaved");
    assert_eq!(
        f.app.document_state.projects[0].data.description.as_deref(),
        Some("unsaved note"),
        "the edit is still held in memory"
    );
    assert!(f.app.document_state.is_document_dirty(&f.prj));
}

/// The saved project cannot be written: nothing is deleted, so disk stays
/// consistent (the file and the entry both stay).
#[cfg(unix)]
#[test]
fn delete_keeps_the_file_when_the_saved_project_cannot_be_written() {
    use std::os::unix::fs::PermissionsExt;
    let mut f = fixture();
    let before = std::fs::read(&f.prj).expect("read project");
    std::fs::set_permissions(&f.prj, std::fs::Permissions::from_mode(0o444)).expect("chmod");

    delete(&mut f, "Other.snxsch");

    assert!(f.dir.join("Other.snxsch").exists(), "the file is kept");
    assert_eq!(std::fs::read(&f.prj).unwrap(), before, "project unchanged");
    assert_eq!(
        names(&f.app.document_state.projects[0].data),
        ["Root.snxsch", "Child.snxsch", "Other.snxsch"],
        "memory still lists it"
    );
    assert!(
        f.app.document_view.error_notice.is_some(),
        "the user is told"
    );
    assert!(f.app.document_state.pending_path_ops.is_empty());
}

#[test]
fn delete_with_an_unreadable_saved_project_falls_back_to_an_unsaved_removal() {
    let mut f = fixture();
    std::fs::write(&f.prj, b"{ broken").expect("damage the project");

    delete(&mut f, "Other.snxsch");

    assert!(!f.dir.join("Other.snxsch").exists());
    assert_eq!(
        std::fs::read(&f.prj).unwrap(),
        b"{ broken",
        "not overwritten"
    );
    assert_eq!(
        names(&f.app.document_state.projects[0].data),
        ["Root.snxsch", "Child.snxsch"]
    );
    assert!(
        f.app.document_state.is_document_dirty(&f.prj),
        "the removal waits for a save of the in-memory project"
    );
}

#[test]
fn deleting_an_orphan_row_drops_it_from_the_saved_project_too() {
    let mut f = fixture();
    std::fs::remove_file(f.dir.join("Other.snxsch")).expect("remove outside Signex");

    delete(&mut f, "Other.snxsch");

    assert_eq!(names(&reopened(&f)), ["Root.snxsch", "Child.snxsch"]);
    assert!(!f.app.document_state.is_document_dirty(&f.prj));
}

#[test]
fn the_project_file_is_released_when_the_delete_lands() {
    let mut f = fixture();
    delete(&mut f, "Other.snxsch");
    assert!(f.app.document_state.pending_path_ops.is_empty());
}

// ---- rename: parent references ------------------------------------------

#[test]
fn rename_child_then_discard_all_reopens_with_the_parent_on_the_new_file() {
    let mut f = fixture();

    rename(&mut f, "Child.snxsch", "Kid.snxsch");

    assert!(f.dir.join("Kid.snxsch").exists());
    assert_eq!(
        child_files(&f.dir.join("Root.snxsch")),
        ["Kid.snxsch"],
        "the saved parent names the new file: no MissingChild on reopen"
    );
    assert!(names(&reopened(&f)).contains(&"Kid.snxsch".to_string()));
    assert_no_missing_rows(&f);
    assert!(
        f.dir
            .join(&child_files(&f.dir.join("Root.snxsch"))[0])
            .exists(),
        "the reference resolves to a file"
    );
}

#[test]
fn an_open_clean_parent_follows_the_rename_without_being_left_dirty() {
    let mut f = fixture();
    open_root(&mut f, sheet("A4", &["Child.snxsch"]));

    rename(&mut f, "Child.snxsch", "Kid.snxsch");

    let root = f.dir.join("Root.snxsch");
    assert_eq!(child_files(&root), ["Kid.snxsch"]);
    let in_memory = f.app.document_state.engines[&root].document().child_sheets[0]
        .filename
        .clone();
    assert_eq!(in_memory, "Kid.snxsch");
    assert!(
        !f.app.document_state.is_document_dirty(&root),
        "memory equals disk, so there is nothing to save"
    );
}

#[test]
fn rename_does_not_write_a_parents_other_unsaved_edits() {
    let mut f = fixture();
    // The open parent differs from its file by an unrelated edit (paper size).
    open_root(&mut f, sheet("A3", &["Child.snxsch"]));
    let root = f.dir.join("Root.snxsch");
    f.app.document_state.mark_document_dirty(&root);

    rename(&mut f, "Child.snxsch", "Kid.snxsch");

    let on_disk = sheet_on_disk(&root);
    assert_eq!(on_disk.child_sheets[0].filename, "Kid.snxsch");
    assert_eq!(on_disk.paper_size, "A4", "the unsaved A3 is not written");
    let engine = &f.app.document_state.engines[&root];
    assert_eq!(engine.document().paper_size, "A3", "still held in memory");
    assert_eq!(engine.document().child_sheets[0].filename, "Kid.snxsch");
    assert!(f.app.document_state.is_document_dirty(&root));
}

#[test]
fn a_read_only_parent_refuses_the_rename_and_nothing_is_written() {
    let mut f = fixture();
    let root = f.dir.join("Root.snxsch");
    // A parent from a newer Signex cannot be re-pointed; the rename is refused
    // before anything moves (#1402), so nothing on disk changes.
    let mut newer = sheet("A4", &["Child.snxsch"]);
    newer.unknown.newer_minor_source = Some("snxsch/1.99".into());
    open_root(&mut f, newer);
    let before = std::fs::read(&root).expect("read root");

    rename(&mut f, "Child.snxsch", "Kid.snxsch");

    assert!(f.dir.join("Child.snxsch").exists(), "nothing moved");
    assert_eq!(std::fs::read(&root).unwrap(), before);
}

// ---- review follow-ups ------------------------------------------------------

/// A reference the open parent no longer holds in memory (its symbol was
/// deleted, unsaved) still names the file in the saved parent: it is
/// re-pointed on disk too, so Discard All cannot strand it.
#[test]
fn rename_re_points_a_saved_reference_the_open_parent_no_longer_holds() {
    let mut f = fixture();
    open_root(&mut f, sheet("A4", &[]));
    let root = f.dir.join("Root.snxsch");
    // The engine matches its file except for the deleted symbol, and sits at
    // its save point: only the external mark can keep it dirty.
    f.app
        .document_state
        .engines
        .get_mut(&root)
        .unwrap()
        .mark_saved();
    f.app.document_state.mark_document_clean(&root);

    rename(&mut f, "Child.snxsch", "Kid.snxsch");

    assert_eq!(child_files(&root), ["Kid.snxsch"]);
    assert!(
        f.app.document_state.engines[&root]
            .document()
            .child_sheets
            .is_empty(),
        "the open engine still holds its own state"
    );
    // Undoing back to the save point must not read clean: memory and disk differ.
    f.app.document_state.sync_history_dirty(&root);
    assert!(f.app.document_state.is_document_dirty(&root));
}

/// An open of the parent that started before the rename read the old bytes and
/// would install them as a clean engine: the parent follows in memory instead
/// and the stale open is reported.
#[test]
fn a_parent_whose_open_is_in_flight_is_not_patched_behind_it() {
    for spelling in ["Root.snxsch", "root.snxsch"] {
        in_flight_open_is_not_patched_behind(spelling);
    }
}

fn in_flight_open_is_not_patched_behind(spelling: &str) {
    let mut f = fixture();
    let root = f.dir.join("Root.snxsch");
    let before = std::fs::read(&root).expect("read root");
    // The open may be spelled differently in case on a case-insensitive volume.
    f.app
        .document_state
        .pending_opens
        .insert(f.dir.join(spelling));

    rename(&mut f, "Child.snxsch", "Kid.snxsch");

    assert_eq!(
        std::fs::read(&root).unwrap(),
        before,
        "the saved parent is not rewritten under an open that already read it"
    );
    assert!(
        f.app.document_view.error_notice.is_some(),
        "the user is told"
    );
    assert!(!f.app.document_state.engines.contains_key(&root));
}

/// The owning project closes while the rename worker runs. An engine another
/// project still holds must follow the saved parent, or a later save of it
/// would write the old name back.
#[test]
fn a_project_closed_during_the_rename_leaves_open_parents_matching_disk() {
    use crate::settle_support::settle_task;
    let mut f = fixture();
    open_root(&mut f, sheet("A4", &["Child.snxsch"]));
    let root = f.dir.join("Root.snxsch");
    f.app.ui_state.rename_dialog = Some(Box::new(RenameDialogState {
        project_id: None,
        target_path: f.dir.join("Child.snxsch"),
        tree_path: vec![0],
        buffer: "Kid.snxsch".to_string(),
        error: None,
        is_project_rename: false,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }));
    signex_app::test_adapter::saves_to_disk(&mut f.app);
    let task = f.app.update(Message::Rename(RenameMsg::Submit));
    f.app.document_state.projects.clear();
    settle_task(&mut f.app, task);

    assert_eq!(child_files(&root), ["Kid.snxsch"]);
    let held = &f.app.document_state.engines[&root].document().child_sheets[0].filename;
    assert_eq!(held, "Kid.snxsch", "memory equals disk");
    assert!(!f.app.document_state.is_document_dirty(&root));
}

/// The file cannot be deleted after the project entry was removed: the entry
/// is put back, so the saved project is byte for byte what it was.
#[cfg(unix)]
#[test]
fn a_failed_delete_restores_the_saved_project_entry() {
    use std::os::unix::fs::PermissionsExt;
    let mut f = fixture();
    let sub = f.dir.join("sub");
    std::fs::create_dir(&sub).expect("mkdir");
    write_sheet(&sub.join("Deep.snxsch"), sheet("A4", &[]));
    f.app.document_state.projects[0]
        .data
        .sheets
        .push(entry("sub/Deep.snxsch"));
    write_project(&f.prj, &f.app.document_state.projects[0].data).expect("write project");
    let before = std::fs::read(&f.prj).expect("read project");
    std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o555)).expect("chmod");
    let writable_anyway = std::fs::File::create(sub.join("probe")).is_ok();

    delete(&mut f, "sub/Deep.snxsch");

    std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o755)).expect("chmod back");
    if writable_anyway {
        return; // running as a user the permission bits do not bind
    }
    assert!(sub.join("Deep.snxsch").exists(), "the file is kept");
    assert_eq!(std::fs::read(&f.prj).unwrap(), before, "entry restored");
    assert!(names(&f.app.document_state.projects[0].data).contains(&"sub/Deep.snxsch".to_string()));
    assert!(!f.app.document_state.is_document_dirty(&f.prj));
    assert!(f.app.document_view.error_notice.is_some());
}

// ---- decision 1 Stage A: characterization -----------------------------------

/// The rename's worker task, not yet run.
fn rename_task(f: &mut Fixture, name: &str, buffer: &str) -> iced::Task<Message> {
    f.app.ui_state.rename_dialog = Some(Box::new(RenameDialogState {
        project_id: None,
        target_path: f.dir.join(name),
        tree_path: vec![0],
        buffer: buffer.to_string(),
        error: None,
        is_project_rename: false,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }));
    signex_app::test_adapter::saves_to_disk(&mut f.app);
    f.app.update(Message::Rename(RenameMsg::Submit))
}

/// The delete's worker task, not yet run.
fn delete_task(f: &mut Fixture, name: &str) -> iced::Task<Message> {
    f.app.ui_state.remove_dialog = Some(RemoveDialogState {
        target_path: f.dir.join(name),
        tree_path: vec![0],
        project_id: Some(f.project),
        display_name: name.to_string(),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: false,
        choice: None,
    });
    f.app.update(Message::Remove(RemoveMsg::Confirm(
        RemoveChoice::DeleteFile,
    )))
}

/// Run `task` (the worker does its disk work) and return its messages
/// without handing them to `update`.
fn run_messages(task: iced::Task<Message>) -> Vec<Message> {
    use futures::StreamExt as _;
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

/// Hand a worker's messages to `update` and settle what they start.
fn deliver(app: &mut Signex, messages: Vec<Message>) {
    for message in messages {
        let follow_up = app.update(message);
        crate::settle_support::settle_task(app, follow_up);
    }
}

/// Open `name` from disk as a tab, so its saves and the poll compare with
/// what the read took.
fn open_sheet(f: &mut Fixture, name: &str) -> PathBuf {
    let path = f.dir.join(name);
    let _ = f.app.update(Message::File(FileMsg::DirCaseProbed {
        dir: f.dir.clone(),
        answer: CaseProbeOutcome::Decided(false),
    }));
    crate::settle_support::settle(
        &mut f.app,
        Message::File(FileMsg::Opened(Some(path.clone()))),
    );
    assert!(
        f.app
            .document_state
            .document_saves
            .baseline(&path)
            .is_some(),
        "the open recorded what it read"
    );
    path
}

fn poll(app: &mut Signex) {
    crate::settle_support::settle(
        app,
        Message::Library(LibraryMessage::ExternalEditsPollTicked),
    );
}

fn poll_card(app: &Signex) -> Option<String> {
    let notice = app.document_view.error_notice.as_ref()?;
    notice.action.is_some().then(|| notice.title.render_en_us())
}

fn set_paper(app: &mut Signex, path: &Path, paper: &str) {
    app.document_state
        .engines
        .get_mut(path)
        .expect("engine")
        .execute(signex_engine::Command::SetPaperSize {
            paper_size: paper.to_string(),
        })
        .expect("edit");
    app.document_state.mark_document_dirty(path);
}

/// B3: a poll after the worker moved the file but before its completion
/// re-keys the document raises no card for the old path (E4 10).
#[test]
fn a_poll_between_a_rename_move_and_its_completion_raises_no_card() {
    let mut f = fixture();
    let old = open_sheet(&mut f, "Other.snxsch");
    let moved = run_messages(rename_task(&mut f, "Other.snxsch", "Else.snxsch"));
    assert!(!old.exists() && f.dir.join("Else.snxsch").exists());

    poll(&mut f.app);
    let during = poll_card(&f.app);
    deliver(&mut f.app, moved);

    assert_eq!(during, None, "a card for a file the app itself moved");
    assert_eq!(poll_card(&f.app), None);
}

/// B3: a poll started before the rename that reads after the move, and is
/// delivered before the completion, finds the file gone and raises no card.
#[test]
fn a_poll_started_before_a_rename_that_reads_after_the_move_raises_no_card() {
    let mut f = fixture();
    let old = open_sheet(&mut f, "Other.snxsch");
    let tick = Message::Library(LibraryMessage::ExternalEditsPollTicked);
    let read = f.app.update(tick);
    let moved = run_messages(rename_task(&mut f, "Other.snxsch", "Else.snxsch"));
    let polled = run_messages(read);
    let read_gone = polled.iter().any(|m| {
        matches!(m, Message::File(FileMsg::DocumentDiskPolled(seen))
            if seen.iter().any(|(p, seen, _)| *p == old && seen.is_err()))
    });
    assert!(read_gone, "the poll read the old path after the move");

    deliver(&mut f.app, polled);
    let during = poll_card(&f.app);
    deliver(&mut f.app, moved);

    assert_eq!(during, None, "a card for a file the app itself moved");
    assert_eq!(poll_card(&f.app), None);
}

/// B3, other order: a poll read taken before the move and delivered after the
/// re-key finds the old path no longer open and says nothing.
#[test]
fn a_poll_read_before_a_rename_and_delivered_after_it_raises_no_card() {
    let mut f = fixture();
    let old = open_sheet(&mut f, "Other.snxsch");
    let polled = read_poll_now(&mut f.app, &old);
    let rename = rename_task(&mut f, "Other.snxsch", "Else.snxsch");
    crate::settle_support::settle_task(&mut f.app, rename);
    assert!(f.dir.join("Else.snxsch").exists());

    deliver(&mut f.app, polled);

    assert_eq!(poll_card(&f.app), None);
}

/// Run a poll tick's read to completion now and hold its messages unapplied;
/// the read must have found `path` present.
fn read_poll_now(app: &mut Signex, path: &Path) -> Vec<Message> {
    let polled =
        run_messages(app.update(Message::Library(LibraryMessage::ExternalEditsPollTicked)));
    let read_present = polled.iter().any(|m| {
        matches!(m, Message::File(FileMsg::DocumentDiskPolled(seen))
            if seen.iter().any(|(p, seen, _)| p == path && seen.is_ok()))
    });
    assert!(read_present, "the poll read the file before the operation");
    polled
}

/// B3 for a delete: a poll after the worker binned the file but before its
/// completion drops the document raises no card.
#[test]
fn a_poll_between_a_delete_and_its_completion_raises_no_card() {
    let mut f = fixture();
    let path = open_sheet(&mut f, "Other.snxsch");
    let binned = run_messages(delete_task(&mut f, "Other.snxsch"));
    assert!(!path.exists());

    poll(&mut f.app);
    let during = f.app.document_view.error_notice.is_some();
    deliver(&mut f.app, binned);

    assert!(!during, "no notice while the completion is pending");
    assert!(!f.app.document_state.engines.contains_key(&path));
    assert!(f.app.document_view.error_notice.is_none());
}

/// B3 for a delete, other order: a poll read taken before the delete and
/// delivered after its completion finds the path no longer open.
#[test]
fn a_poll_read_before_a_delete_and_delivered_after_it_raises_no_card() {
    let mut f = fixture();
    let path = open_sheet(&mut f, "Other.snxsch");
    let polled = read_poll_now(&mut f.app, &path);
    let delete = delete_task(&mut f, "Other.snxsch");
    crate::settle_support::settle_task(&mut f.app, delete);
    assert!(!path.exists());

    deliver(&mut f.app, polled);

    assert_eq!(poll_card(&f.app), None);
}

/// Open `Other.snxsch`, save an edit (an own write), then park a further
/// edit by closing its tab: a tabless dirty engine. Returns the path, the
/// saved bytes and the file's real path.
fn park_saved_sheet(f: &mut Fixture) -> (PathBuf, Vec<u8>, PathBuf) {
    let path = open_sheet(f, "Other.snxsch");
    set_paper(&mut f.app, &path, "A3");
    crate::settle_support::settle(&mut f.app, Message::File(FileMsg::Save));
    let saved = std::fs::read(&path).unwrap();
    assert_eq!(sheet_on_disk(&path).paper_size, "A3", "the save landed");
    set_paper(&mut f.app, &path, "A2");
    let tab = f
        .app
        .document_state
        .tabs
        .iter()
        .position(|t| t.path == path)
        .expect("tab");
    let close = f.app.update(Message::ContextMenu(ContextMenuMsg::TabAction(
        TabContextAction::Close(tab),
    )));
    crate::settle_support::settle_task(&mut f.app, close);
    assert!(f.app.document_state.engines.contains_key(&path), "parked");
    assert!(!f.app.document_state.tabs.iter().any(|t| t.path == path));
    let real = std::fs::canonicalize(&path).unwrap();
    (path, saved, real)
}

/// B4: deleting a parked sheet drops its engine but leaves its baseline and
/// real path; a recreated file reopened later starts from its own read.
#[test]
fn deleting_a_parked_sheet_leaves_its_disk_records_until_a_reopen_reads_the_new_file() {
    let mut f = fixture();
    let (path, saved, real) = park_saved_sheet(&mut f);

    delete(&mut f, "Other.snxsch");

    assert!(!path.exists());
    assert!(!f.app.document_state.engines.contains_key(&path));
    let saves = &f.app.document_state.document_saves;
    assert_eq!(
        saves.baseline(&path),
        Some(ContentHash::of(&saved)),
        "the baseline is left behind"
    );
    assert_eq!(
        saves.alias_of(Path::new("elsewhere"), &real, |_| true),
        Some(path.clone()),
        "the real path is left behind"
    );

    write_sheet(&path, sheet("A1", &[]));
    let recreated = std::fs::read(&path).unwrap();
    open_sheet(&mut f, "Other.snxsch");
    let saves = &f.app.document_state.document_saves;
    assert_eq!(saves.baseline(&path), Some(ContentHash::of(&recreated)));
    assert!(
        !saves.knows(&path, ContentHash::of(&saved)),
        "the old own write is not accepted after the read"
    );
    set_paper(&mut f.app, &path, "A0");
    crate::settle_support::settle(&mut f.app, Message::File(FileMsg::Save));

    assert_eq!(sheet_on_disk(&path).paper_size, "A0", "the save landed");
    assert!(f.app.document_view.error_notice.is_none());
}

#[test]
#[ignore = "decision 1 Stage A: suspected bug, drop_documents_where never forgets the disk records of a deleted parked sheet; see ADR-0006 port design decision 1 (Stage A)"]
fn deleting_a_parked_sheet_forgets_its_disk_records() {
    let mut f = fixture();
    let (path, _saved, real) = park_saved_sheet(&mut f);

    delete(&mut f, "Other.snxsch");

    let saves = &f.app.document_state.document_saves;
    assert_eq!(saves.baseline(&path), None, "baseline left behind");
    assert_eq!(
        saves.alias_of(Path::new("elsewhere"), &real, |_| true),
        None,
        "real path left behind"
    );
}

/// B6: the saved parents follow the move whatever the project entry patch
/// found, as long as the move itself stands.
#[test]
fn a_rename_patches_the_saved_parent_whatever_the_project_entry_outcome() {
    for case in ["not listed", "no project file", "unreadable"] {
        let mut f = fixture();
        match case {
            "not listed" => {
                let mut saved = reopened(&f);
                saved.sheets.retain(|s| s.filename != "Child.snxsch");
                write_project(&f.prj, &saved).expect("write project");
            }
            "no project file" => std::fs::remove_file(&f.prj).expect("remove project"),
            _ => std::fs::write(&f.prj, b"{ broken").expect("damage project"),
        }
        let project_before = std::fs::read(&f.prj).ok();

        rename(&mut f, "Child.snxsch", "Kid.snxsch");

        assert!(f.dir.join("Kid.snxsch").exists(), "{case}: moved");
        assert_eq!(
            child_files(&f.dir.join("Root.snxsch")),
            ["Kid.snxsch"],
            "{case}: the saved parent follows"
        );
        assert_eq!(
            std::fs::read(&f.prj).ok(),
            project_before,
            "{case}: the project file is not written"
        );
    }
}

/// B10: the parent turns read-only after the refusal checks in `update`. The
/// rename and the project entry stand; that parent keeps the old name on
/// disk and Messages says so, with no card. The permission bits bind root too
/// (the write refuses a read-only file by its bits).
#[cfg(unix)]
#[test]
fn a_parent_unwritable_after_the_move_is_reported_and_the_rename_stands() {
    use std::os::unix::fs::PermissionsExt;
    let mut f = fixture();
    let root = f.dir.join("Root.snxsch");
    let before = std::fs::read(&root).unwrap();
    let task = rename_task(&mut f, "Child.snxsch", "Kid.snxsch");
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o444)).unwrap();

    crate::settle_support::settle_task(&mut f.app, task);
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o644)).unwrap();

    assert!(f.dir.join("Kid.snxsch").exists(), "not undone");
    assert!(!f.dir.join("Child.snxsch").exists());
    assert!(names(&reopened(&f)).contains(&"Kid.snxsch".to_string()));
    assert_eq!(
        std::fs::read(&root).unwrap(),
        before,
        "that parent unchanged"
    );
    let said = format!("rename: {} could not be written", root.display());
    assert!(
        signex_app::diagnostics::recent_entries()
            .iter()
            .any(|e| e.message.contains(&said)),
        "Messages names the parent"
    );
    assert!(f.app.document_view.error_notice.is_none(), "no card");
}
