//! #4147, the edges of a command client's open behind and of
//! `query_document_holders`: spellings, parked documents, a read that is
//! superseded or fails, the kinds the open refuses, and the holder kinds of
//! a board, a sheet waiting for its bodies and a document not loaded.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_types::schematic::SchematicSheet;

use super::open_route::{
    has_tab, holders, open, person_without_tab_strip, project_with_closed_documents,
};
use super::{app_in, fixture, sheet_entry};
use crate::app::handlers::document_files::save_async_tests::empty_board;
use crate::app::{CaseFold, FileMsg, Message, Signex};

fn sheet(id: u128) -> SchematicSheet {
    SchematicSheet {
        uuid: uuid::Uuid::from_u128(id),
        ..Default::default()
    }
}

/// The fixture's project in `dir` with `c.snxsch` listed and held by a
/// dirty engine whose tab was closed; the person on `b`.
fn with_parked_dirty_sheet(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_in(dir);
    let path = dir.join("c.snxsch");
    fixture::add_sheet_with(&mut app, &path, sheet(0x4150));
    app.document_state.tabs.retain(|tab| tab.path != path);
    app.document_state.mark_document_dirty(&path);
    app.document_state.projects[0]
        .data
        .sheets
        .push(sheet_entry("c"));
    fixture::activate(&mut app, &dir.join("b.snxsch"));
    (app, path)
}

/// A `..` segment is refused before the path is resolved: the key a path
/// is matched under folds it away, while the disk follows a link first.
#[test]
fn a_dot_dot_spelling_of_a_project_sheet_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_with_closed_documents(dir.path());
    std::fs::create_dir(dir.path().join("sub")).expect("a folder");
    let spelled = dir.path().join("sub").join("..").join("c.snxsch");
    let reply = open(&mut app, &spelled, None);
    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("`..` segment"), "{reply}");
    assert!(!has_tab(&app, &dir.path().join("c.snxsch")));
}

/// A project may list a sheet in a sibling folder through `../`: a command
/// client names it by its clean path, and the `..` the project's own path
/// holds is not refused as if the client had sent it.
#[test]
fn a_sheet_the_project_lists_in_a_sibling_folder_opens_by_its_clean_path() {
    let root = tempfile::tempdir().unwrap();
    let project_dir = root.path().join("proj");
    let shared = root.path().join("shared");
    std::fs::create_dir_all(&project_dir).expect("the project folder");
    std::fs::create_dir_all(&shared).expect("the sibling folder");
    signex_engine::Engine::new_with_path(sheet(0x4154), Some(shared.join("x.snxsch")))
        .expect("engine")
        .save()
        .expect("write the sheet");
    let mut app = app_in(&project_dir);
    app.document_state.projects[0]
        .data
        .sheets
        .push(signex_types::project::SheetEntry {
            filename: "../shared/x.snxsch".into(),
            ..sheet_entry("x")
        });
    let before = person_without_tab_strip(&app);
    let reply = open(&mut app, &shared.join("x.snxsch"), None);
    assert_eq!(reply["status"], "ran", "{reply}");
    let listed = project_dir.join("../shared/x.snxsch");
    assert!(has_tab(&app, &listed), "opened as the project lists it");
    assert_eq!(person_without_tab_strip(&app), before);
}

/// On a volume that folds case, another spelling of a sheet the person has
/// open in a tab is that sheet: the open behind leaves their tab in front.
#[test]
fn a_case_variant_of_an_open_sheet_opened_behind_leaves_the_persons_tab() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let held = dir.path().join("C.snxsch");
    fixture::add_sheet_with(&mut app, &held, sheet(0x4151));
    app.document_state.mark_document_clean(&held);
    let project = &mut app.document_state.projects[0];
    project.case_fold = CaseFold::FOLD;
    project.case_decided = true;
    fixture::activate(&mut app, &dir.path().join("b.snxsch"));
    let (active, tabs) = (app.document_state.active_tab, app.document_state.tabs.len());
    let _task = app
        .open_document_behind(dir.path().join("c.snxsch"), true)
        .expect("opened behind");
    assert_eq!(
        app.document_state.active_tab, active,
        "the person's tab stays"
    );
    assert_eq!(app.document_state.tabs.len(), tabs, "no second tab");
}

/// A sheet parked by its closed dirty tab gets its tab back behind, with
/// its edits; nothing is read.
#[test]
fn a_dirty_parked_sheet_opened_behind_gets_its_tab_back_behind() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = with_parked_dirty_sheet(dir.path());
    let before = person_without_tab_strip(&app);
    let reply = open(&mut app, &path, None);
    assert_eq!(reply["status"], "ran", "{reply}");
    assert!(has_tab(&app, &path), "its tab is back");
    assert!(app.document_state.is_document_dirty(&path), "edits kept");
    assert_eq!(person_without_tab_strip(&app), before);
}

/// A board parked by its closed dirty tab gets its tab back behind.
#[test]
fn a_dirty_parked_board_opened_behind_gets_its_tab_back_behind() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let board = dir.path().join("P.snxpcb");
    app.document_state.projects[0].data.pcb_file = Some("P.snxpcb".to_string());
    app.document_state.park_pcb_board(
        board.clone(),
        signex_engine::pcb::BoardEngine::new(empty_board(), 1),
    );
    app.document_state.mark_document_dirty(&board);
    let before = person_without_tab_strip(&app);
    let reply = open(&mut app, &board, None);
    assert_eq!(reply["status"], "ran", "{reply}");
    assert!(has_tab(&app, &board), "its tab is back");
    assert_eq!(person_without_tab_strip(&app), before);
}

fn sheet_read_landed(app: &mut Signex, path: &Path, result: Result<SchematicSheet, String>) {
    let _ = app.update(Message::File(FileMsg::SchematicOpenFinished {
        path: path.to_path_buf(),
        title: "c".to_string(),
        result: result.map(Box::new),
        disk: None,
    }));
}

/// A behind read superseded by a parked dirty engine brings that engine's
/// tab back behind whatever the read found, as the front path does.
#[test]
fn a_superseded_behind_read_brings_the_parked_sheet_back_behind() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = with_parked_dirty_sheet(dir.path());
    assert!(app.document_state.pending_opens.insert(path.clone()));
    app.document_state.pending_opens.mark_behind(&path, true);
    let active = app.document_state.active_tab;
    sheet_read_landed(&mut app, &path, Err("the file went away".into()));
    assert!(has_tab(&app, &path), "the parked sheet's tab is back");
    assert_eq!(
        app.document_state.active_tab, active,
        "the person's tab stays"
    );
}

/// A command client's open whose read fails tells Messages and raises no
/// notice card over the person's work.
#[test]
fn a_failed_read_of_a_command_clients_open_raises_no_card() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    // Listed in the project, never written to disk.
    app.document_state.projects[0]
        .data
        .sheets
        .push(sheet_entry("gone"));
    let gone = dir.path().join("gone.snxsch");
    let reply = open(&mut app, &gone, None);
    assert_eq!(reply["status"], "ran", "{reply}");
    assert!(!has_tab(&app, &gone));
    assert!(app.document_view.error_notice.is_none(), "no card");
}

/// Update PCB's open behind (#2984) keeps its card when the read fails.
#[test]
fn a_failed_read_of_an_open_behind_that_is_not_quiet_raises_the_card() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let path = dir.path().join("gone.snxsch");
    assert!(app.document_state.pending_opens.insert(path.clone()));
    app.document_state.pending_opens.mark_behind(&path, false);
    sheet_read_landed(&mut app, &path, Err("the file went away".into()));
    assert!(
        app.document_view.error_notice.is_some(),
        "the card is raised"
    );
}

/// The open takes a sheet or a board of an open project only.
#[test]
fn a_project_file_a_block_diagram_and_a_loose_sheet_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let loose = elsewhere.path().join("loose.snxsch");
    fixture::add_sheet_with(&mut app, &loose, sheet(0x4152));
    fixture::activate(&mut app, &dir.path().join("b.snxsch"));
    for (path, wanted) in [
        (dir.path().join("P.snxprj"), "not part of a project"),
        (dir.path().join("plan.snxblk"), "not a sheet or a board"),
        (loose, "not part of a project"),
    ] {
        let reply = open(&mut app, &path, Some(false));
        assert_eq!(reply["status"], "refused", "{path:?}: {reply}");
        let reason = reply["reason"].as_str().unwrap_or_default();
        assert!(reason.contains(wanted), "{path:?}: {reply}");
    }
    let active = app.document_state.tabs.get(app.document_state.active_tab);
    assert_eq!(
        active.map(|tab| tab.path.clone()),
        Some(dir.path().join("b.snxsch"))
    );
}

/// A board written by a newer format is read-only here.
#[test]
fn a_board_in_a_newer_format_reports_its_format() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let path = dir.path().join("P.snxpcb");
    let mut board = empty_board();
    board.unknown.newer_minor_source = Some("snxpcb/1.99".into());
    app.open_pcb_tab_behind(path.clone(), "P".to_string(), board);
    app.document_state.projects[0].data.pcb_file = Some("P.snxpcb".to_string());
    let answer = holders(&mut app, &path);
    assert_eq!(answer["editable"], false, "{answer}");
    assert_eq!(answer["holders"][0]["kind"], "newer_format", "{answer}");
    assert_eq!(answer["holders"][0]["format"], "snxpcb/1.99", "{answer}");
}

/// A sheet whose symbol bodies wait for its project is read-only, with no
/// format token. Run as a headless query: no open project gives it bodies.
#[test]
fn a_sheet_waiting_for_its_bodies_reports_it_is_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _task) = Signex::new();
    let path = dir.path().join("waiting.snxsch");
    let mut waiting = sheet(0x4153);
    waiting.unknown.bodies_pending = true;
    fixture::add_sheet_with(&mut app, &path, waiting);
    let operand = format!("document={}", path.display());
    let answer = crate::app::command::queries::tests::answer(
        &mut app,
        "query_document_holders",
        &[&operand],
    );
    assert_eq!(answer["editable"], false, "{answer}");
    let holder = &answer["holders"][0];
    assert_eq!(holder["kind"], "read_only", "{answer}");
    assert!(holder.get("format").is_none(), "{answer}");
    assert!(holder.get("library").is_none(), "{answer}");
}

/// A listed document that is not loaded: its format is not read yet, and
/// nothing holds it.
#[test]
fn a_document_not_loaded_is_listed_as_such_and_free() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_with_closed_documents(dir.path());
    let answer = holders(&mut app, &dir.path().join("c.snxsch"));
    assert_eq!(answer["loaded"], false, "{answer}");
    assert_eq!(answer["editable"], true, "{answer}");
    assert_eq!(answer["holders"], json!([]), "{answer}");
}

/// A deferred reopen behind (#3044) whose board gained a tab meanwhile
/// leaves the person's tab in front: it used to bring the board forward.
#[test]
fn a_deferred_reopen_behind_of_a_board_with_a_tab_leaves_the_persons_tab() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let board = dir.path().join("P.snxpcb");
    app.open_pcb_tab_behind(board.clone(), "P".to_string(), empty_board());
    assert!(app.document_state.pending_opens.insert(board.clone()));
    app.document_state.pending_opens.mark_behind(&board, false);
    let active = app.document_state.active_tab;
    let person = app.window_subject();
    let _task = app.reopen_deferred(board.clone(), person);
    assert_eq!(
        app.document_state.active_tab, active,
        "the person's tab stays"
    );
}
