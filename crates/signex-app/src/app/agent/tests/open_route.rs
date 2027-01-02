//! #4147: a command client opens a sheet or a board of the open project with
//! `open_document`, behind the person's tab unless it asks for the front,
//! and asks `query_document_holders` what holds a document. A path outside
//! the project is refused; the person's tab, view and typing stay.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_types::schematic::SchematicSheet;

use super::{app_in, call, call_settled, fixture, sheet_entry, snapshot};
use crate::app::Signex;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};

/// The fixture's project in `dir` with the sheet `c.snxsch` and the board
/// `P.snxpcb` written to disk and listed in it, neither of them open.
pub(super) fn project_with_closed_documents(dir: &Path) -> Signex {
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::from_u128(0x4147),
        ..Default::default()
    };
    signex_engine::Engine::new_with_path(sheet, Some(dir.join("c.snxsch")))
        .expect("engine")
        .save()
        .expect("write the sheet");
    let board = signex_types::project::SetupProfile::Standard
        .pcb(4)
        .new_board();
    let text = signex_types::format::SnxPcb::new(board)
        .write_string()
        .expect("encode");
    std::fs::write(dir.join("P.snxpcb"), text).expect("write the board");
    let mut app = app_in(dir);
    let project = &mut app.document_state.projects[0].data;
    project.sheets.push(sheet_entry("c"));
    project.pcb_file = Some("P.snxpcb".to_string());
    app
}

/// The person's snapshot without the tab strip, which an open adds to by
/// design, and the palette's catalog: the active tab and path, focus,
/// selection, tool, typing and the rest stay.
pub(super) fn person_without_tab_strip(app: &Signex) -> String {
    snapshot(app)
        .lines()
        .filter(|line| !line.starts_with("tabs=") && !line.starts_with("palette="))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn open(app: &mut Signex, path: &Path, behind: Option<bool>) -> Value {
    let mut args = json!({"path": path.display().to_string()});
    if let Some(behind) = behind {
        args["behind"] = json!(behind);
    }
    call_settled(app, "open_document", args)
}

pub(super) fn has_tab(app: &Signex, path: &Path) -> bool {
    app.document_state.tabs.iter().any(|tab| tab.path == path)
}

/// The issue's test: a command client opens an unloaded sheet and an
/// unloaded board through the channel; the person's active tab and focus
/// are the same before and after.
#[test]
fn a_command_client_opens_a_closed_sheet_and_board_behind_the_persons_tab() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_with_closed_documents(dir.path());
    let (sheet, board) = (dir.path().join("c.snxsch"), dir.path().join("P.snxpcb"));
    let before = person_without_tab_strip(&app);
    let active = app.document_state.active_tab;

    let opened = open(&mut app, &sheet, None);
    assert_eq!(opened["status"], "ran", "{opened}");
    let opened = open(&mut app, &board, None);
    assert_eq!(opened["status"], "ran", "{opened}");

    assert!(
        app.document_state.engines.contains_key(&sheet),
        "sheet loaded"
    );
    assert!(has_tab(&app, &sheet), "the sheet has its tab");
    assert!(
        app.document_state.board_engine(&board).is_some(),
        "board loaded"
    );
    assert!(has_tab(&app, &board), "the board has its tab");
    assert_eq!(
        app.document_state.active_tab, active,
        "the person's tab stays"
    );
    assert_eq!(person_without_tab_strip(&app), before);
}

/// `behind=false` brings the document to the front, as the person's open.
#[test]
fn behind_false_brings_the_opened_sheet_to_the_front() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_with_closed_documents(dir.path());
    let sheet = dir.path().join("c.snxsch");
    let opened = open(&mut app, &sheet, Some(false));
    assert_eq!(opened["status"], "ran", "{opened}");
    assert_eq!(
        app.document_state.active_path.as_deref(),
        Some(sheet.as_path())
    );
}

/// The person typing in place over the value of the first part of `sheet`.
fn type_in_place(app: &mut Signex, sheet: &Path) {
    let part = app.document_state.engines[sheet].document().symbols[0].uuid;
    app.interaction_state.editing_text = Some(crate::app::TextEditState {
        uuid: part,
        kind: signex_types::schematic::SelectedKind::SymbolValField,
        text: "LM324".into(),
        original_text: "LM358".into(),
        world_x: 20.0,
        world_y: 20.0,
        sheet: Some(sheet.to_path_buf()),
        placement: None,
    });
}

fn value_on(app: &Signex, sheet: &Path) -> String {
    let engine = &app.document_state.engines[sheet];
    engine.document().symbols[0].value.clone()
}

/// An open behind leaves the text the person types in place (#4571); one
/// that comes to the front applies it to its own sheet first.
#[test]
fn an_open_keeps_the_text_the_person_types_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_with_closed_documents(dir.path());
    let (typed_on, sheet) = (dir.path().join("b.snxsch"), dir.path().join("c.snxsch"));
    type_in_place(&mut app, &typed_on);

    let opened = open(&mut app, &dir.path().join("P.snxpcb"), None);
    assert_eq!(opened["status"], "ran", "{opened}");
    let editor = app.interaction_state.editing_text.as_ref();
    assert_eq!(editor.map(|edit| edit.text.as_str()), Some("LM324"));
    assert_eq!(value_on(&app, &typed_on), "LM358", "not entered yet");

    let opened = open(&mut app, &sheet, Some(false));
    assert_eq!(opened["status"], "ran", "{opened}");
    assert_eq!(app.sheet_in_view(), Some(sheet.as_path()), "in front");
    assert!(app.interaction_state.editing_text.is_none(), "it closed");
    assert_eq!(value_on(&app, &typed_on), "LM324", "on its own sheet");
}

/// A client's close of a sheet behind leaves it open while it holds text the
/// person typed in place.
#[test]
fn a_close_of_a_sheet_behind_waits_for_the_persons_typed_text() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let behind = dir.path().join("a.snxsch");
    type_in_place(&mut app, &behind);

    let args = json!({"document": behind.display().to_string()});
    let closed = call(&mut app, "close_active_document", args);

    assert_ne!(closed["status"], "ran", "{closed}");
    assert!(closed.to_string().contains("typed in place"), "{closed}");
    assert!(has_tab(&app, &behind), "still open");
    assert!(app.interaction_state.editing_text.is_some(), "still typed");
}

/// `behind=false` on a board: its tab is the active one.
#[test]
fn behind_false_brings_the_opened_board_to_the_front() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_with_closed_documents(dir.path());
    let board = dir.path().join("P.snxpcb");
    let opened = open(&mut app, &board, Some(false));
    assert_eq!(opened["status"], "ran", "{opened}");
    let active = app.document_state.tabs.get(app.document_state.active_tab);
    assert_eq!(active.map(|tab| tab.path.clone()), Some(board));
}

/// A document that has a tab already is left where it is: its tab does not
/// come to the front.
#[test]
fn an_open_of_a_document_with_a_tab_leaves_the_persons_tab_in_front() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let before = person_without_tab_strip(&app);
    let opened = open(&mut app, &dir.path().join("a.snxsch"), None);
    assert_eq!(opened["status"], "ran", "{opened}");
    assert_eq!(person_without_tab_strip(&app), before);
}

/// A path outside the open project is refused before anything is read.
#[test]
fn a_path_outside_the_project_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let mut app = project_with_closed_documents(dir.path());
    let stray = outside.path().join("stray.snxsch");
    std::fs::copy(dir.path().join("c.snxsch"), &stray).expect("copy the sheet");
    let tabs = app.document_state.tabs.len();
    let reply = open(&mut app, &stray, Some(false));
    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(
        reason.contains("not an open or referenced document"),
        "{reply}"
    );
    assert!(!app.document_state.engines.contains_key(&stray));
    assert_eq!(app.document_state.tabs.len(), tabs, "no tab was added");
}

/// #4062: a library is refused on the channel with the headless run's
/// reason, whether or not its file is there, and nothing opens.
#[test]
fn a_library_is_refused_with_why_and_opens_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_with_closed_documents(dir.path());
    let there = dir.path().join("Here.SNXLIB");
    std::fs::write(&there, "").expect("a library file");
    let tabs = app.document_state.tabs.len();
    for library in [dir.path().join("BenchLib").join("BenchLib.snxlib"), there] {
        let reply = open(&mut app, &library, None);
        assert_eq!(reply["status"], "refused", "{reply}");
        let reason = reply["reason"].as_str().unwrap_or_default();
        assert!(reason.contains("a library is not a document"), "{reply}");
        assert!(reason.contains("`query_library`"), "{reply}");
        assert!(!reason.contains("not an open or referenced"), "{reply}");
        assert!(!app.library.pending_mounts.contains_key(&library));
        assert!(app.library.library_at(&library).is_none());
    }
    assert_eq!(app.document_state.tabs.len(), tabs, "no tab was added");
}

/// A file the project does not list, in the project's own folder, is not one
/// of its documents either.
#[test]
fn an_unlisted_file_in_the_project_folder_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_with_closed_documents(dir.path());
    let unlisted = dir.path().join("unlisted.snxsch");
    std::fs::copy(dir.path().join("c.snxsch"), &unlisted).expect("copy the sheet");
    let reply = open(&mut app, &unlisted, None);
    assert_eq!(reply["status"], "refused", "{reply}");
    assert!(!has_tab(&app, &unlisted));
}

pub(super) fn holders(app: &mut Signex, path: &Path) -> Value {
    let reply = call(
        app,
        "query_document_holders",
        json!({"document": path.display().to_string()}),
    );
    assert_eq!(reply["status"], "answered", "{reply}");
    reply["data"].clone()
}

/// The fixture's project with `c.snxsch` open as `sheet` holds it, listed
/// in the project; the person stays on `b`.
pub(super) fn with_open_sheet(dir: &Path, sheet: SchematicSheet) -> (Signex, PathBuf) {
    let mut app = app_in(dir);
    let path = dir.join("c.snxsch");
    fixture::add_sheet_with(&mut app, &path, sheet);
    app.document_state.mark_document_clean(&path);
    app.document_state.projects[0]
        .data
        .sheets
        .push(sheet_entry("c"));
    fixture::activate(&mut app, &dir.join("b.snxsch"));
    (app, path)
}

#[test]
fn a_free_document_is_editable_and_held_by_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let answer = holders(&mut app, &dir.path().join("a.snxsch"));
    assert_eq!(answer["editable"], true, "{answer}");
    assert_eq!(answer["holders"], json!([]), "{answer}");
    assert_eq!(answer["loaded"], true, "{answer}");
}

/// Another editor's lease, through an installed extension's hook.
#[test]
fn a_leased_document_reports_the_lease_and_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    let (host, book) = holder_host();
    let mut app = app_in(dir.path()).with_extensions(host);
    let sheet = dir.path().join("a.snxsch");
    hold(&book, &sheet);
    let answer = holders(&mut app, &sheet);
    assert_eq!(answer["editable"], false, "{answer}");
    let holder = &answer["holders"][0];
    assert_eq!(holder["kind"], "lease", "{answer}");
    assert_eq!(holder["by"], "holder", "{answer}");
    let reason = holder["reason"].as_str().unwrap_or_default();
    assert!(reason.contains(HELD_REASON), "{answer}");
    // Asking logs nothing and changes nothing: the other sheet is free.
    let free = holders(&mut app, &dir.path().join("b.snxsch"));
    assert_eq!(free["editable"], true, "{free}");
}

/// A sheet written by a newer format is read-only here.
#[test]
fn a_sheet_in_a_newer_format_reports_its_format() {
    let dir = tempfile::tempdir().unwrap();
    let mut sheet = SchematicSheet {
        uuid: uuid::Uuid::from_u128(0x4148),
        ..Default::default()
    };
    sheet.unknown.newer_minor_source = Some("snxsch/1.99".into());
    let (mut app, path) = with_open_sheet(dir.path(), sheet);
    let answer = holders(&mut app, &path);
    assert_eq!(answer["editable"], false, "{answer}");
    let holder = &answer["holders"][0];
    assert_eq!(holder["kind"], "newer_format", "{answer}");
    assert_eq!(holder["format"], "snxsch/1.99", "{answer}");
}

/// A library device sheet is read-only: it is edited in its library.
#[test]
fn a_library_device_sheet_reports_it_is_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut sheet = SchematicSheet {
        uuid: uuid::Uuid::from_u128(0x4149),
        ..Default::default()
    };
    sheet.unknown.library_device = Some("Parts".into());
    let (mut app, path) = with_open_sheet(dir.path(), sheet);
    let answer = holders(&mut app, &path);
    assert_eq!(answer["editable"], false, "{answer}");
    let holder = &answer["holders"][0];
    assert_eq!(holder["kind"], "read_only", "{answer}");
    assert_eq!(holder["library"], "Parts", "{answer}");
}
