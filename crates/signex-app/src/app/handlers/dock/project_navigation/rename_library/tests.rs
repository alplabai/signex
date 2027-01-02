//! The rollback of a library rename (#739, #859): the reverse patch of the
//! saved `.snxprj` and the move back run on a worker, and the completion
//! reports what is left. A library folder rename moves every record keyed
//! under the folder (#2970).

use super::super::project_rename_tests::run_task;
use super::*;
use crate::app::core::undo_groups::{BOARDS_TURN, OtherMembers};
use crate::app::handlers::document_files::save_async_tests::{empty_board, press_save};

/// The rename of `old` to `new` in the app's one project, under way.
fn running_rename(app: &mut Signex, old: &Path, new: &Path) -> LibraryRenameRequest {
    let id = app.document_state.pending_path_ops.begin(
        PathOpKind::RenameLibrary,
        vec![old.to_path_buf(), new.to_path_buf()],
        Default::default(),
    );
    LibraryRenameRequest {
        id,
        old: old.to_path_buf(),
        new: new.to_path_buf(),
        project: app.document_state.projects[0].id,
        project_path: app.document_state.projects[0].path.clone(),
        asked_by: app.command_subject(),
    }
}

/// Undo, in an app with the project at `project_path` open, the rename whose
/// file is at `new` and whose project patch was `patch`.
fn roll_back(project_path: &Path, [old, new]: [&Path; 2], patch: &EntryPatch) -> Signex {
    let mut app = app_with_open_project(project_path);
    crate::test_adapter::saves_to_disk(&mut app);
    let request = running_rename(&mut app, old, new);
    let task = app.start_library_rollback(request, "r".into(), patch);
    run_task(&mut app, task);
    assert!(app.document_state.pending_path_ops.is_empty());
    app
}

fn app_with_open_project(project_path: &Path) -> Signex {
    let (mut app, _task) = Signex::new();
    let id = app.document_state.mint_project_id();
    app.document_state
        .projects
        .push(crate::app::state::LoadedProject {
            id,
            path: project_path.to_path_buf(),
            data: serde_json::from_value(serde_json::json!({
                "name": "proj",
                "dir": "",
                "schematic_root": null,
                "pcb_file": null,
            }))
            .expect("project data"),
            pending_libraries: Default::default(),
            case_fold: Default::default(),
            case_probed: false,
            case_decided: false,
        });
    app
}

/// The project file was damaged after the rename patched it, so the reverse
/// patch cannot be made. The file is back, so the project is dirtied: a save
/// then writes the old-path entry the saved file no longer lists.
#[test]
fn a_failed_reverse_patch_dirties_the_stale_project_once_the_file_is_back() {
    let tmp = tempfile::TempDir::new().unwrap();
    let project_path = tmp.path().join("proj.snxprj");
    std::fs::write(&project_path, b"{ not json").unwrap();
    let old_path = tmp.path().join("alpha.snxlib");
    let new_path = tmp.path().join("alpha2.snxlib");
    std::fs::write(&new_path, b"x").unwrap();

    let patched = std::sync::Arc::new(b"lists alpha2".to_vec());
    let patch = EntryPatch::Patched(patched, ContentHash::of(b"lists alpha"));
    let app = roll_back(&project_path, [&old_path, &new_path], &patch);

    assert!(old_path.exists() && !new_path.exists(), "moved back");
    assert_eq!(std::fs::read(&project_path).unwrap(), b"{ not json");
    assert!(app.document_state.is_document_dirty(&project_path));
    let notice = app.document_view.error_notice.as_ref().expect("the card");
    let detail = format!("{notice:?}");
    assert!(detail.contains("Save the project"), "got: {detail}");
}

#[test]
fn the_stale_project_is_dirtied_only_when_the_file_moves_back() {
    let tmp = tempfile::TempDir::new().unwrap();
    let project_path = tmp.path().join("proj.snxprj");
    let old_path = tmp.path().join("alpha.snxlib");
    let new_path = tmp.path().join("alpha2.snxlib");
    let mut app = app_with_open_project(&project_path);
    let stale = || Some((project_path.clone(), "; still lists it".to_string()));

    app.report_library_rollback(&old_path, &new_path, "r", Ok(()), stale());
    assert!(app.document_state.is_document_dirty(&project_path));

    app.document_state.mark_documents_clean_where(|_| true);
    app.report_library_rollback(
        &old_path,
        &new_path,
        "r",
        Err("denied".to_string()),
        stale(),
    );
    assert!(!app.document_state.has_dirty_documents());
    assert!(
        app.document_view.error_notice.is_some(),
        "a stranded library raises the card"
    );
}

#[test]
fn a_project_closed_meanwhile_is_not_dirtied_by_the_rollback() {
    let tmp = tempfile::TempDir::new().unwrap();
    let project_path = tmp.path().join("proj.snxprj");
    let (mut app, _task) = Signex::new();

    app.report_library_rollback(
        &tmp.path().join("a.snxlib"),
        &tmp.path().join("b.snxlib"),
        "r",
        Ok(()),
        Some((project_path, "; still lists it".to_string())),
    );

    assert!(!app.document_state.has_dirty_documents());
}

/// A board open from inside a renamed library folder keeps its board: the
/// board store follows the tab to the new path (#2449).
#[test]
fn a_board_open_under_a_renamed_library_moves_with_its_tab() {
    let tmp = tempfile::TempDir::new().unwrap();
    let old_path = tmp.path().join("alpha.snxlib");
    let new_path = tmp.path().join("alpha2.snxlib");
    let board = old_path.join("demo.snxpcb");
    let moved = new_path.join("demo.snxpcb");
    let (mut app, _task) = Signex::new();
    let pcb = crate::app::handlers::document_files::save_async_tests::empty_board();
    app.open_pcb_tab(board.clone(), "demo".into(), pcb);

    app.rekey_library_documents(&old_path, &new_path, Default::default());

    let docs = &mut app.document_state;
    assert_eq!(docs.tabs[0].path, moved);
    assert!(docs.board_engine_mut(&moved).is_some(), "the board moved");
    assert!(
        !docs.boards.contains_key(&board),
        "nothing is left at the old path"
    );
}

// ── A library folder rename moves every record keyed under it (#2970) ──

const MOVED_NAME: &str = "Moved.snxlib";

/// A saved project listing the folder `Lib.snxlib` as a project-local
/// library, with `Lib.snxlib/demo.snxpcb` open in the front tab, its
/// recovery check done, and recovery copies kept under the fixture.
struct LibraryFolder {
    app: Signex,
    old: PathBuf,
    board: PathBuf,
    recovery: PathBuf,
    dir: tempfile::TempDir,
}

impl LibraryFolder {
    fn new() -> Self {
        let dir = tempfile::TempDir::new().unwrap();
        let old = dir.path().join("Lib.snxlib");
        std::fs::create_dir(&old).unwrap();
        let board = old.join("demo.snxpcb");
        std::fs::write(&board, b"board").unwrap();
        let project_path = dir.path().join("proj.snxprj");
        let mut data: signex_types::project::ProjectData =
            serde_json::from_value(serde_json::json!({
                "name": "proj",
                "dir": dir.path().to_string_lossy(),
                "schematic_root": null,
                "pcb_file": null,
            }))
            .expect("project data");
        data.libraries = vec![
            serde_json::from_value(serde_json::json!({
                "path": "Lib.snxlib",
                "kind": "project_local",
            }))
            .expect("library entry"),
        ];
        signex_types::project::write_project(&project_path, &data).expect("project written");
        let mut app = app_with_open_project(&project_path);
        app.document_state.projects[0].data = data;
        let recovery = dir.path().join("recovery");
        app.document_state.autosave.set_dir(Some(recovery.clone()));
        app.open_pcb_tab(board.clone(), "demo".into(), empty_board());
        crate::test_adapter::saves_to_disk(&mut app);
        // The open's recovery check is done: a rename waits for one.
        app.document_state.recovery_check_due.clear();
        app.document_state.autosave.finish_check(&board);
        Self {
            app,
            old,
            board,
            recovery,
            dir,
        }
    }

    fn new_library(&self) -> PathBuf {
        self.dir.path().join(MOVED_NAME)
    }

    /// Where `path`, under the old library folder, lives after the rename.
    fn moved(&self, path: &Path) -> PathBuf {
        self.new_library()
            .join(path.strip_prefix(&self.old).expect("under the library"))
    }

    /// Press Rename in the project tree's dialog; the worker task is
    /// returned unrun.
    fn submit(&mut self) -> iced::Task<Message> {
        self.app.ui_state.rename_dialog = Some(Box::new(crate::app::RenameDialogState {
            project_id: None,
            target_path: self.old.clone(),
            tree_path: vec![0, 0],
            buffer: MOVED_NAME.into(),
            error: None,
            is_project_rename: false,
            placing_symbols: Vec::new(),
            name_clash: None,
            placing_known: true,
        }));
        self.app.update(Message::Rename(RenameMsg::Submit))
    }

    fn refusal(&self) -> Option<String> {
        self.app
            .ui_state
            .rename_dialog
            .as_ref()
            .and_then(|dialog| dialog.error.clone())
    }

    /// The library was renamed: the app hears of the move as it does from the
    /// worker. The store moves no folder, so the test does.
    fn rename(&mut self) {
        self.rename_with(EntryPatch::NotListed);
    }

    /// [`Self::rename`], where `patch` says what became of the saved project.
    fn rename_with(&mut self, patch: EntryPatch) {
        let new = self.new_library();
        std::fs::rename(&self.old, &new).expect("the folder moves");
        let request = running_rename(&mut self.app, &self.old, &new);
        let result = Ok(patch);
        let done = Box::new(LibraryRenameDone { request, result });
        let task = (self.app).update(Message::Rename(RenameMsg::LibraryRenamed(done)));
        run_task(&mut self.app, task);
        assert!(self.app.document_state.pending_path_ops.is_empty());
    }

    /// A recovery copy of the board written this run, as an autosave tick
    /// of the dirty board leaves it.
    fn autosave_board(&mut self, bytes: &[u8]) {
        let board = self.board.clone();
        self.app.document_state.mark_document_dirty(&board);
        crate::autosave::sidecar::write(&self.recovery, &board, bytes).expect("sidecar");
        let autosave = &mut self.app.document_state.autosave;
        autosave.begin(&board);
        autosave.finish(&board, crate::autosave::DocStamp::of_bytes(bytes), true);
    }

    /// No record names a path under the old library folder.
    fn assert_nothing_left_at_the_old_path(&self) {
        let left = self.app.library_keyed_paths(&self.old, Default::default());
        assert!(left.is_empty(), "left at the old path: {left:?}");
    }
}

fn grid_command(app: &Signex, board: &Path) -> signex_engine::pcb::BoardCommand {
    let mut options = app
        .document_state
        .pcb_board(board)
        .expect("board")
        .options
        .clone();
    options.grids.push(
        serde_json::from_value(serde_json::json!({
            "uuid": uuid::Uuid::from_u128(0xC0), "name": "Parts", "step_mm": 10.0,
            "origin": {"x": 0.0, "y": 0.0}, "color": {"r": 0, "g": 0, "b": 0, "a": 255},
            "components": true, "non_components": false
        }))
        .expect("grid"),
    );
    signex_engine::pcb::BoardCommand::SetBoardOptions {
        options: Box::new(options),
    }
}

/// The store moves files, not folders: a library that is a folder keeps its
/// name, and the dialog says why.
#[test]
fn a_library_that_is_a_folder_is_not_renamed() {
    let mut f = LibraryFolder::new();

    let task = f.submit();
    run_task(&mut f.app, task);

    let reason = f.refusal().expect("the dialog stays open");
    assert!(
        reason.contains("only a library that is one file"),
        "{reason}"
    );
    assert!(f.board.is_file() && !f.new_library().exists());
    assert!(f.app.document_state.pending_path_ops.is_empty());
}

/// Only the project's own entry follows; the project is unsaved only when its
/// saved file could not be given the new name.
#[test]
fn a_renamed_library_leaves_the_project_unsaved_only_when_its_file_was_not_patched() {
    let patched = EntryPatch::Patched(
        std::sync::Arc::new(b"{}".to_vec()),
        ContentHash::of(b"before"),
    );
    for (patch, unsaved) in [
        (patched, false),
        (EntryPatch::NotListed, true),
        (EntryPatch::NoProjectFile, true),
    ] {
        let mut f = LibraryFolder::new();
        let libraries = &mut f.app.document_state.projects[0].data.libraries;
        let mut shared = libraries[0].clone();
        shared.path.clone_from(&f.old);
        shared.kind = LibraryEntryKind::Shared;
        libraries.push(shared);

        f.rename_with(patch.clone());

        let project = &f.app.document_state.projects[0];
        let paths = [0, 1].map(|at| project.data.libraries[at].path.as_path());
        assert_eq!(paths, [Path::new(MOVED_NAME), &*f.old], "{patch:?}");
        let dirty = f.app.document_state.is_document_dirty(&project.path);
        assert_eq!(dirty, unsaved, "{patch:?}");
    }
}

#[test]
fn after_a_library_folder_rename_crash_recovery_finds_the_boards_copy_at_the_new_path() {
    let mut f = LibraryFolder::new();
    f.autosave_board(b"unsaved");
    let old_copy = crate::autosave::sidecar::sidecar_path(&f.recovery, &f.board);

    f.rename();

    let moved = f.moved(&f.board);
    let new_copy = crate::autosave::sidecar::sidecar_path(&f.recovery, &moved);
    assert!(!old_copy.exists(), "nothing is left under the old key");
    assert_eq!(std::fs::read(&new_copy).expect("moved copy"), b"unsaved");
    f.assert_nothing_left_at_the_old_path();

    // A crash now: the next run opens the board at its new path and is
    // offered the copy.
    let (mut next, _task) = Signex::new();
    next.document_state
        .autosave
        .set_dir(Some(f.recovery.clone()));
    next.open_pcb_tab(moved.clone(), "demo".into(), empty_board());
    let task = next.start_due_recovery_checks();
    run_task(&mut next, task);
    assert_eq!(
        next.document_state
            .autosave
            .current_offer()
            .map(|offer| offer.path.clone()),
        Some(moved)
    );
}

#[test]
fn a_library_folder_rename_waits_for_a_save_of_a_board_inside_it() {
    let mut f = LibraryFolder::new();
    let writing = f
        .app
        .document_state
        .document_saves
        .begin_work(f.board.clone());

    let task = f.submit();

    assert!(
        f.refusal()
            .is_some_and(|reason| reason.contains("still being saved")),
        "{:?}",
        f.refusal()
    );
    assert!(f.app.document_state.pending_path_ops.is_empty());
    run_task(&mut f.app, task);
    assert!(f.board.is_file(), "nothing moved");
    drop(writing);
    f.app.document_state.document_saves.finish(&f.board);
}

#[test]
fn after_a_library_folder_rename_a_save_record_follows_and_the_save_lands_at_the_new_path() {
    let mut f = LibraryFolder::new();
    f.app
        .document_state
        .document_saves
        .record_failure(f.board.clone(), "disk full".into());

    f.rename();

    let moved = f.moved(&f.board);
    let saves = &f.app.document_state.document_saves;
    assert_eq!(saves.failure(&moved), Some("disk full"), "the card follows");
    assert_eq!(saves.failure(&f.board), None);
    f.assert_nothing_left_at_the_old_path();

    f.app.document_state.mark_document_dirty(&moved);
    press_save(&mut f.app);

    assert_ne!(std::fs::read(&moved).expect("board"), b"board", "written");
    assert!(!f.board.exists(), "nothing written at the old path");
    assert!(!f.app.document_state.is_document_dirty(&moved));
}

#[test]
fn undo_still_works_on_a_board_in_a_renamed_library_folder() {
    let mut f = LibraryFolder::new();
    let board = f.board.clone();
    let command = grid_command(&f.app, &board);
    f.app
        .execute_board_commands(&board, vec![command], None)
        .expect("the edit");
    let revision = f.app.document_state.pcb_revisions[&board];

    f.rename();

    let moved = f.moved(&board);
    // #4485: the moved board takes a fresh revision at its new path, one
    // its engine holds too.
    let now = f.app.document_state.pcb_revisions.get(&moved).copied();
    assert!(
        now.is_some_and(|now| now > revision),
        "a fresh save revision follows: {now:?} after {revision}"
    );
    let engine = (f.app.document_state.board_engine(&moved)).map(|e| e.revision());
    assert_eq!(engine, now, "the map and the engine agree");
    f.assert_nothing_left_at_the_old_path();
    assert!(f.app.step_board_history(&moved, true), "undone");
    let grids = &f
        .app
        .document_state
        .pcb_board(&moved)
        .expect("board")
        .options
        .grids;
    assert!(grids.is_empty(), "the edit was taken back");
}

#[test]
fn a_library_folder_rename_moves_the_active_boards_path() {
    let mut f = LibraryFolder::new();
    // The audit's case: the active path names the board.
    f.app.document_state.active_path = Some(f.board.clone());

    f.rename();

    let moved = f.moved(&f.board);
    assert_eq!(f.app.active_tab_path(), Some(moved.clone()));
    assert_eq!(f.app.document_state.active_path, Some(moved));
    assert!(
        f.app.active_pcb().is_some(),
        "the front tab still shows its board"
    );
    f.assert_nothing_left_at_the_old_path();
}

#[test]
fn a_library_folder_rename_the_app_cannot_follow_moves_nothing_in_memory() {
    let mut f = LibraryFolder::new();
    f.autosave_board(b"unsaved");
    let board = f.board.clone();
    f.app
        .document_state
        .document_saves
        .record_failure(board.clone(), "disk full".into());
    // A mount of the library started while the folder moved: the mount
    // cannot follow.
    f.app
        .library
        .pending_mounts
        .insert(f.old.clone(), crate::library::mount::MountIntent::Silent);

    f.rename();

    let docs = &f.app.document_state;
    assert_eq!(docs.tabs[0].path, board);
    assert!(docs.board_engine(&board).is_some());
    assert!(docs.pcb_revisions.contains_key(&board));
    assert!(docs.is_document_dirty(&board));
    assert_eq!(docs.document_saves.failure(&board), Some("disk full"));
    assert!(docs.autosave.document_keys().any(|key| key == board));
    assert!(
        f.app
            .library_keyed_paths(&f.new_library(), Default::default())
            .is_empty(),
        "nothing names the new path"
    );
}

#[test]
fn a_rollback_of_an_unsaved_project_moves_the_file_back() {
    let tmp = tempfile::TempDir::new().unwrap();
    let project_path = tmp.path().join("missing.snxprj");
    let old_path = tmp.path().join("alpha.snxlib");
    let new_path = tmp.path().join("alpha2.snxlib");
    std::fs::write(&new_path, b"x").unwrap();

    let app = roll_back(
        &project_path,
        [&old_path, &new_path],
        &EntryPatch::NoProjectFile,
    );

    assert!(old_path.exists() && !new_path.exists(), "moved back");
    assert!(!app.document_state.is_document_dirty(&project_path));
}

/// The window side too: a tab undocked to a window of its own, the board the
/// 3D view shows and the board being sketched. What lies outside the folder
/// is not named.
#[test]
fn a_library_folder_rename_names_what_only_a_window_or_a_board_mode_shows() {
    use crate::app::state::{Board3dSession, BoardSketchSession, WindowKind};
    let (mut app, _task) = Signex::new();
    let root = Path::new("/w/Lib.snxlib");
    for path in [root.join("a.snxsch"), "/w/b.snxsch".into()] {
        let title = String::new();
        let window = WindowKind::UndockedTab { path, title };
        (app.ui_state.windows).insert(iced::window::Id::unique(), window);
    }
    let board = root.join("b.snxpcb");
    app.interaction_state.board_3d = Some(Board3dSession::open(&board));
    let sketched = root.join("c.snxpcb");
    let session = BoardSketchSession::open(&sketched, &empty_board());
    app.interaction_state.board_sketch = Some(session);

    let want = [root.join("a.snxsch"), board, sketched];
    assert_eq!(app.library_keyed_paths(root, Default::default()), want);
}

/// A folder rename moves what is held under the folder without a tab too:
/// a sheet, a library draft, a parked board, a board's save revision, an
/// Export Job, and each list of an undo group. A block diagram is not among
/// them today.
#[test]
fn a_library_folder_rename_names_every_document_held_without_a_tab() {
    use crate::app::state::document_kinds::in_reverse_order;
    documents_held_without_a_tab_are_named();
    in_reverse_order(documents_held_without_a_tab_are_named);
}

fn documents_held_without_a_tab_are_named() {
    let (mut app, _task) = Signex::new();
    let root = Path::new("/w/Lib.snxlib");
    let under = |name: &str| root.join(name);
    let docs = &mut app.document_state;
    let sheet = signex_engine::Engine::new(Default::default()).expect("engine");
    docs.insert_engine(under("a.snxsch"), sheet);
    let symbol = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("s"));
    let symbol = crate::app::SymbolDocument::new(under("s.snxsym"), symbol);
    docs.symbol_editors.insert(under("s.snxsym"), symbol);
    let footprint = signex_library::Footprint::empty("f");
    let footprint = signex_library::FootprintFile::from_footprint(footprint);
    let footprint = crate::app::FootprintDocument::new(under("f.snxfpt"), footprint);
    docs.footprint_editors.insert(under("f.snxfpt"), footprint);
    let board = signex_engine::pcb::BoardEngine::new(empty_board(), 1);
    docs.park_pcb_board(under("parked.snxpcb"), board);
    docs.pcb_revisions.insert(under("saved.snxpcb"), 3);
    docs.output_jobs
        .insert(under("j.snxout"), Default::default());
    let diagram = signex_types::block_diagram::BlockDiagram::with_id(
        signex_types::document_id::DocumentId::new(),
    );
    let diagram = crate::app::block_diagram::BlockDiagramEditor::created(diagram);
    let diagrams = &mut docs.block_diagrams.editors;
    diagrams.insert(under("d.snxblk"), diagram);
    let one = |name: &str| vec![under(name)];
    let group = crate::app::undo_groups::UndoGroupSheets {
        live: one("live"),
        undone: one("undone"),
        kind: Default::default(),
        parked: one("parked"),
        clean_before: one("clean"),
        dropped: one("dropped"),
        others: OtherMembers::of(BOARDS_TURN, one("boards")),
    };
    let id = signex_engine::UndoGroupId::new(9_000);
    app.document_state.undo_groups.insert(id, group);

    let mut want = [
        "a.snxsch",
        "s.snxsym",
        "f.snxfpt",
        "parked.snxpcb",
        "saved.snxpcb",
        "j.snxout",
        "live",
        "undone",
        "parked",
        "clean",
        "dropped",
        "boards",
    ]
    .map(under);
    want.sort();
    assert_eq!(app.library_keyed_paths(root, Default::default()), want);
    let mut drafts: Vec<_> = app.library_draft_paths(root, Default::default()).collect();
    drafts.sort();
    assert_eq!(drafts, [under("f.snxfpt"), under("s.snxsym")]);

    let (old, new) = (under("live"), under("moved"));
    for name in ["undone", "parked", "clean", "dropped", "boards"] {
        app.document_state.rekey_undo_sheets(&under(name), &old);
    }
    app.document_state.rekey_undo_sheets(&old, &new);
    let group = &app.document_state.undo_groups[&id];
    let lists = [&group.live[..], &group.undone, &group.parked];
    let boards = group.others.at(BOARDS_TURN);
    let more = [&group.clean_before[..], &group.dropped, boards];
    for list in lists.into_iter().chain(more) {
        assert_eq!(list, std::slice::from_ref(&new));
    }
}
