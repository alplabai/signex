//! #2470: `update_pcb_from_schematic` on the agent channel names a sheet of
//! the project and is answered once its list is read, with the change list;
//! the person's tab does not move.

use serde_json::json;

use super::{app_in, call_settled, fixture};
use crate::app::Signex;

/// The fixture's project with an empty board named and open behind `b`.
fn app_with_board(dir: &std::path::Path) -> Signex {
    let mut app = app_in(dir);
    let board = signex_types::project::SetupProfile::Standard
        .pcb(4)
        .new_board();
    app.open_pcb_tab(dir.join("P.snxpcb"), "P.snxpcb".to_string(), board);
    app.document_state.projects[0].data.pcb_file = Some("P.snxpcb".to_string());
    let project = app.document_state.projects[0].id;
    for tab in &mut app.document_state.tabs {
        tab.project_id = Some(project);
    }
    fixture::activate(&mut app, &dir.join("b.snxsch"));
    app
}

#[test]
fn a_dry_run_on_the_channel_is_answered_with_the_change_list() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_board(dir.path());
    let active = app.document_state.active_tab;
    let doc = dir.path().join("a.snxsch").display().to_string();
    let reply = call_settled(
        &mut app,
        "update_pcb_from_schematic",
        json!({"document": doc, "dry_run": true}),
    );
    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(reply["data"]["dry_run"], true, "{reply}");
    let board = dir.path().join("P.snxpcb").display().to_string();
    assert_eq!(reply["data"]["board"], board, "{reply}");
    assert!(reply["data"]["changes"].is_array(), "{reply}");
    assert_eq!(reply["changed"], json!([]), "a dry run changes nothing");
    assert_eq!(app.document_state.active_tab, active, "the tab stays");
    assert!(app.ui_state.update_pcb.is_none(), "no dialog is left open");
    assert!(app.agent.update_pcb_run.is_none(), "the run ended");
    assert!(app.agent.waiting.is_empty(), "answered on the socket");
}

/// The channel keeps its own rule: its gate needs a named document, so the
/// only-board fallback of a script's call does not apply here, even with a
/// single board open.
#[test]
fn update_pcb_on_the_channel_needs_its_document() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_board(dir.path());
    let reply = super::call(
        &mut app,
        "update_pcb_from_schematic",
        json!({"dry_run": true}),
    );
    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("explicit `document`"), "{reply}");
    assert!(app.ui_state.update_pcb.is_none());
    assert!(app.agent.update_pcb_run.is_none(), "no run is left waiting");
}

/// #2984: a run on a project whose board is closed opens it behind the
/// person's tab; their tab stays in front and the text they type is kept.
#[test]
fn a_run_on_a_closed_board_keeps_the_persons_tab_and_typing() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let board = signex_types::project::SetupProfile::Standard
        .pcb(4)
        .new_board();
    let text = signex_types::format::SnxPcb::new(board)
        .write_string()
        .expect("encode");
    std::fs::write(dir.path().join("P.snxpcb"), text).expect("write the board");
    app.document_state.projects[0].data.pcb_file = Some("P.snxpcb".to_string());
    let project = app.document_state.projects[0].id;
    for tab in &mut app.document_state.tabs {
        tab.project_id = Some(project);
    }
    fixture::activate(&mut app, &dir.path().join("b.snxsch"));
    app.interaction_state.editing_text = Some(crate::app::TextEditState {
        uuid: uuid::Uuid::from_u128(0x2984),
        kind: signex_types::schematic::SelectedKind::Label,
        text: "half typed".into(),
        original_text: "x".into(),
        world_x: 0.0,
        world_y: 0.0,
        sheet: None,
        placement: None,
    });
    let active = app.document_state.active_tab;
    let doc = dir.path().join("a.snxsch").display().to_string();
    let reply = call_settled(
        &mut app,
        "update_pcb_from_schematic",
        json!({"document": doc, "dry_run": true}),
    );
    assert_eq!(reply["status"], "answered", "{reply}");
    assert!(
        app.document_state
            .board_engine(&dir.path().join("P.snxpcb"))
            .is_some(),
        "the board was opened"
    );
    assert_eq!(app.document_state.active_tab, active, "the tab stays");
    let typing = app.interaction_state.editing_text.as_ref();
    assert_eq!(typing.map(|t| t.text.as_str()), Some("half typed"));
}

/// `P.snxpcb` written to `dir`, with its companion `P.snxprj` beside it.
fn write_board(dir: &std::path::Path) -> std::path::PathBuf {
    let board = signex_types::project::SetupProfile::Standard
        .pcb(4)
        .new_board();
    let text = signex_types::format::SnxPcb::new(board)
        .write_string()
        .expect("encode");
    let path = dir.join("P.snxpcb");
    std::fs::write(&path, text).expect("write the board");
    std::fs::write(dir.join("P.snxprj"), "{}").expect("write the project");
    path
}

/// #3044: the person opens the board while it opens behind their tab. The
/// open is theirs, so the board comes to the front when the read lands.
#[test]
fn the_persons_open_of_a_board_opening_behind_brings_it_to_the_front() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let path = write_board(dir.path());
    let _read = app
        .open_document_behind(path.clone(), false)
        .expect("opened behind");
    assert!(app.document_state.pending_opens.is_behind(&path));
    let _none = app
        .open_path_reported(path.clone())
        .expect("the person's open");
    assert!(
        !app.document_state.pending_opens.is_behind(&path),
        "the person's open takes the front"
    );
}

/// #3044: a behind open of a board the person is already opening leaves
/// their open in front; only a claim the behind open starts is behind.
#[test]
fn a_behind_open_of_a_board_the_person_is_opening_leaves_it_in_front() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let path = write_board(dir.path());
    let _read = app
        .open_path_reported(path.clone())
        .expect("the person's open");
    assert!(app.document_state.pending_opens.contains(&path));
    let _none = app
        .open_document_behind(path.clone(), false)
        .expect("opened behind");
    assert!(
        !app.document_state.pending_opens.is_behind(&path),
        "the person's open stays in front"
    );
}

/// #3044: a second behind open of a board already opening behind keeps it
/// behind.
#[test]
fn a_second_behind_open_of_a_board_opening_behind_keeps_it_behind() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let path = write_board(dir.path());
    let _read = app
        .open_document_behind(path.clone(), false)
        .expect("opened behind");
    let _none = app
        .open_document_behind(path.clone(), false)
        .expect("again behind");
    assert!(app.document_state.pending_opens.is_behind(&path));
}

/// #3044: a board opened behind the person's tab loads its project without
/// taking the person's active project.
#[test]
fn a_board_opened_behind_keeps_the_persons_active_project() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let path = write_board(dir.path());
    let mut other = app.document_state.projects[0].clone();
    other.id = app.document_state.mint_project_id();
    other.path = dir.path().join("other").join("Q.snxprj");
    let theirs = other.id;
    app.document_state.projects.push(other);
    app.document_state.active_project = Some(theirs);
    let _read = app
        .open_document_behind(path, false)
        .expect("opened behind");
    assert_eq!(app.document_state.active_project, Some(theirs));
}

/// The read of the board at `path` landing, as the open worker reports it.
fn board_read_landed(
    app: &mut Signex,
    path: &std::path::Path,
    disk: Option<crate::persist::DiskRead>,
) {
    let board = crate::app::handlers::document_files::save_async_tests::empty_board();
    let _ = app.update(crate::app::Message::File(
        crate::app::FileMsg::PcbOpenFinished {
            path: path.to_path_buf(),
            title: "P.snxpcb".to_string(),
            result: Ok(Box::new(board)),
            disk,
        },
    ));
}

/// #3044: a behind open that lands on a board parked when its dirty tab
/// closed adds the parked board's tab and leaves the person's tab in front.
#[test]
fn a_behind_open_landing_on_a_parked_board_adds_its_tab_behind() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let path = dir.path().join("P.snxpcb");
    let empty = crate::app::handlers::document_files::save_async_tests::empty_board();
    app.document_state
        .park_pcb_board(path.clone(), signex_engine::pcb::BoardEngine::new(empty, 1));
    assert!(app.document_state.pending_opens.insert(path.clone()));
    app.document_state.pending_opens.mark_behind(&path, false);
    let (active, tabs) = (app.document_state.active_tab, app.document_state.tabs.len());
    board_read_landed(&mut app, &path, None);
    assert!(app.has_tab_for(&path), "the parked board's tab is added");
    assert_eq!(app.document_state.tabs.len(), tabs + 1);
    assert_eq!(
        app.document_state.active_tab, active,
        "the person's tab stays"
    );
}

/// #3044: a behind open reaching, through a symlink, a board open in a tab
/// that is not the active one shows no second tab and leaves the active one.
#[test]
fn a_behind_open_through_a_symlink_to_an_open_board_leaves_the_active_tab() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let held = dir.path().join("P.snxpcb");
    let empty = crate::app::handlers::document_files::save_async_tests::empty_board();
    app.open_pcb_tab_behind(held.clone(), "P.snxpcb".to_string(), empty);
    let real = dir.path().join("real.snxpcb");
    app.document_state
        .document_saves
        .set_real_path(held.clone(), real.clone());
    let link = dir.path().join("link.snxpcb");
    assert!(app.document_state.pending_opens.insert(link.clone()));
    app.document_state.pending_opens.mark_behind(&link, false);
    let (active, tabs) = (app.document_state.active_tab, app.document_state.tabs.len());
    assert_ne!(
        app.document_state.tabs[active].path, held,
        "the board is behind"
    );
    let disk = crate::persist::DiskRead {
        real_path: Some(real),
        ..crate::persist::DiskRead::of_bytes(b"")
    };
    board_read_landed(&mut app, &link, Some(disk));
    assert!(!app.has_tab_for(&link), "no second tab for one file");
    assert_eq!(app.document_state.tabs.len(), tabs);
    assert_eq!(
        app.document_state.active_tab, active,
        "the person's tab stays"
    );
}
