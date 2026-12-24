//! A board's save through the document store (write-ledger.md, Stage D): what
//! reaches disk, an outside change and its Overwrite, a folder that is not
//! bound, a board of no project, and the subject a waiting save keeps.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_io::{BindOutcome, BindRefusal, OriginClass};

use super::save_async_tests::empty_board;
use super::save_loose_tests::refused_save;
use super::save_port::PortSaveMsg;
use super::save_port_tests::{Scene, scene, unbound_scene};
use crate::app::contracts::SaveAllNext;
use crate::app::core::ports::admission::{BindCompletion, BindHolder};
use crate::app::handlers::menu::export::settle;
use crate::app::root_binding::folder_key;
use crate::app::state::NoticeAction;
use crate::app::{FileMsg, Message, OverlayMsg, Signex};
use crate::persist::ContentHash;

/// The bytes the open board at `path` saves as.
fn encoded(app: &Signex, path: &Path) -> Vec<u8> {
    let board = app.document_state.pcb_board(path).expect("the open board");
    let text = signex_types::format::SnxPcb::new(board.clone()).write_string();
    text.expect("encode").into_bytes()
}

/// Open an edited board at `path` in the tab in view; its file holds the
/// board as it was loaded.
fn open_edited_board(app: &mut Signex, path: &Path) {
    let loaded = signex_types::format::SnxPcb::new(empty_board()).write_string();
    let loaded = loaded.expect("encode").into_bytes();
    std::fs::write(path, &loaded).expect("the board file");
    app.open_pcb_tab(path.to_path_buf(), "board".into(), empty_board());
    app.record_disk_baseline(path, ContentHash::of(&loaded));
    app.document_state.mark_document_dirty(path);
}

/// The scene with an edited board of its project in view.
fn board_in(mut s: Scene) -> (Scene, PathBuf) {
    let path = s.dir.path().join("board.snxpcb");
    open_edited_board(&mut s.app, &path);
    (s, path)
}

fn ctrl_s(app: &mut Signex) -> Task<Message> {
    app.update(Message::File(FileMsg::Save))
}

fn save(app: &mut Signex) {
    let task = ctrl_s(app);
    settle(app, task);
}

fn overwrite(app: &mut Signex) {
    let task = app.update(Message::Overlay(OverlayMsg::DiskConflictOverwriteChosen));
    settle(app, task);
}

fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).expect("the board file")
}

fn is_dirty(app: &Signex, path: &Path) -> bool {
    app.document_state.is_document_dirty(path)
}

/// Ctrl+S and Save All both write a board through the store.
#[test]
fn a_boards_saves_go_through_the_store() {
    let (mut s, board) = board_in(scene());
    let edited = encoded(&s.app, &board);
    save(&mut s.app);
    assert_eq!(s.writes(), 1, "the store wrote it");
    assert_eq!(read(&board), edited);
    assert!(!is_dirty(&s.app, &board));
    let baseline = s.app.document_state.document_saves.baseline(&board);
    assert_eq!(baseline, Some(ContentHash::of(&edited)));

    s.app.document_state.mark_document_dirty(&board);
    let paths = [board.clone()];
    let task = (s.app).begin_save_all("Save All", &paths, &[], SaveAllNext::Nothing);
    settle(&mut s.app, task);
    assert_eq!(s.writes(), 2);
    assert!(!is_dirty(&s.app, &board));
}

/// A file another program changed gets its card, and Overwrite replaces only
/// the version that card was about.
#[test]
fn overwrite_of_a_board_asks_again_when_the_file_changed_once_more() {
    let (mut s, board) = board_in(scene());
    let ours = encoded(&s.app, &board);
    std::fs::write(&board, b"theirs").expect("an outside change");
    save(&mut s.app);
    assert_eq!(read(&board), b"theirs");
    assert!(s.app.document_view.error_notice.is_some(), "the card is up");

    std::fs::write(&board, b"theirs, later").expect("a second change");
    overwrite(&mut s.app);
    assert_eq!(read(&board), b"theirs, later");
    assert!(is_dirty(&s.app, &board));
    assert!(s.app.document_view.error_notice.is_some(), "asked again");

    overwrite(&mut s.app);
    assert_eq!(read(&board), ours);
    assert!(!is_dirty(&s.app, &board));
}

/// A board never saved before does not replace a file it finds there.
#[test]
fn a_boards_first_save_never_replaces_a_file_that_appeared() {
    let (mut s, board) = board_in(scene());
    (s.app.document_state.document_saves).forget_where(|path| path == board);
    s.app
        .document_state
        .document_saves
        .forget_disk_records(&board);
    std::fs::write(&board, b"appeared").expect("a file");
    save(&mut s.app);

    assert_eq!(read(&board), b"appeared");
    assert!(is_dirty(&s.app, &board));
    assert!(s.app.document_view.error_notice.is_some(), "the card asks");
}

/// A board of a project whose folder is not bound is refused with the
/// reason; the card offers Save Project As.
#[test]
fn an_unbound_projects_board_is_refused_with_the_copy_offered() {
    let mut s = unbound_scene();
    let refused = BindCompletion::for_tests(
        BindHolder::Project(s.project),
        folder_key(s.dir.path()).expect("a key"),
        BindOutcome::Refused(BindRefusal::NoStableIdentity),
    );
    let task = s.app.handle_root_bound(s.project, Ok(refused));
    settle(&mut s.app, task);
    let (mut s, board) = board_in(s);
    let before = read(&board);
    save(&mut s.app);

    assert_eq!(s.writes(), 0);
    assert_eq!(read(&board), before);
    assert!(is_dirty(&s.app, &board));
    let card = s.app.document_view.error_notice.as_ref().expect("a card");
    let system = card.system.as_ref().expect("the reason").to_string();
    let why = BindRefusal::NoStableIdentity.to_string();
    assert!(system.contains(&why), "{system}");
    let offer = NoticeAction::SaveProjectAs { project: s.project };
    assert_eq!(card.action, Some(offer));
}

/// A board of no project binds its folder and saves through the store.
#[test]
fn a_loose_boards_save_binds_its_folder() {
    let mut s = scene();
    let folder = tempfile::tempdir().expect("a temp folder");
    let board = folder.path().join("loose.snxpcb");
    open_edited_board(&mut s.app, &board);
    let edited = encoded(&s.app, &board);
    save(&mut s.app);

    assert_eq!(s.writes(), 1, "the store wrote it");
    assert_eq!(read(&board), edited);
    assert!(!is_dirty(&s.app, &board));
}

/// The scene with an edited board of no project whose save its folder
/// refused, and what the board's file holds.
fn refused_loose_board() -> (Scene, tempfile::TempDir, PathBuf, Vec<u8>) {
    let mut s = scene();
    let folder = tempfile::tempdir().expect("a temp folder");
    let board = folder.path().join("loose.snxpcb");
    open_edited_board(&mut s.app, &board);
    // The file holds something else than the board, so a write would show.
    let before = [read(&board).as_slice(), b"\n"].concat();
    std::fs::write(&board, &before).expect("the board file");
    s.app.record_disk_baseline(&board, ContentHash::of(&before));
    refused_save(&mut s.app, folder.path());
    (s, folder, board, before)
}

/// A board of no project whose folder cannot be bound keeps its file and its
/// edits; the card says why and offers Save As for it.
#[test]
fn a_loose_board_in_a_refused_folder_keeps_its_edits() {
    let (mut s, _folder, board, before) = refused_loose_board();

    assert_eq!(s.writes(), 0);
    assert_eq!(read(&board), before);
    assert!(is_dirty(&s.app, &board));
    let card = s.app.document_view.error_notice.as_ref().expect("a card");
    let offer = NoticeAction::SaveAs {
        path: board.clone(),
    };
    assert_eq!(card.action, Some(offer));
    let said = card.system.as_ref().expect("the reason").to_string();
    let why = BindRefusal::NoStableIdentity.to_string();
    assert!(said.contains(&why), "{said}");

    let asks = s
        .app
        .update(Message::Overlay(OverlayMsg::UnboundSaveAsChosen));
    assert!(asks.units() > 0, "the dialog opens");
    assert!(s.app.document_view.error_notice.is_none(), "the card goes");
}

/// The place picked from that card gets the board with its edits, and the
/// open board goes on there; the old file stays as it is.
#[test]
fn a_refused_loose_board_is_saved_where_the_person_picks() {
    let (mut s, _folder, board, before) = refused_loose_board();
    let elsewhere = tempfile::tempdir().expect("a temp folder");
    let picked = elsewhere.path().join("kept.snxpcb");
    let old_id = s.app.document_state.pcb_board(&board).expect("open").uuid;
    let task = s.app.update(Message::File(FileMsg::SaveAs {
        from_path: board.clone(),
        to_path: picked.clone(),
    }));
    settle(&mut s.app, task);

    assert_eq!(s.writes(), 1, "the store wrote it");
    assert_eq!(read(&board), before, "the old file is untouched");
    assert_eq!(read(&picked), encoded(&s.app, &picked), "with its edits");
    let docs = &s.app.document_state;
    assert!(!docs.holds_pcb(&board), "the open board moved on");
    assert_eq!(docs.tabs[docs.active_tab].path, picked);
    assert!(!is_dirty(&s.app, &picked) && !is_dirty(&s.app, &board));
    assert_ne!(docs.pcb_board(&picked).expect("open").uuid, old_id);
    let baseline = docs.document_saves.baseline(&picked);
    assert_eq!(baseline, Some(ContentHash::of(&read(&picked))));

    s.app.document_state.mark_document_dirty(&picked);
    save(&mut s.app);
    assert_eq!(s.writes(), 2, "the next save goes there too");
    assert_eq!(read(&board), before);
}

/// While the project's folder is renamed a board's save is refused.
#[test]
fn a_boards_save_is_refused_while_its_project_moves() {
    let (mut s, board) = board_in(scene());
    s.app
        .document_state
        .project_folder_renames
        .insert(s.project);

    let refused = s.app.begin_pcb_save(board.clone());

    assert!(refused.is_err(), "refused");
    assert_eq!(s.writes(), 0);
    assert!(is_dirty(&s.app, &board));
}

/// An agent's save queued behind a running write still runs as the agent's.
#[test]
fn a_queued_board_save_keeps_its_asker() {
    let (mut s, board) = board_in(scene());
    let first = ctrl_s(&mut s.app);
    s.app.document_state.mark_document_dirty(&board);
    // The person drew on during the write, so there is more to save.
    *(s.app.document_state.pcb_revisions)
        .entry(board.clone())
        .or_default() += 1;
    let agent = s.app.agent_subject();
    let queued = s.app.begin_pcb_save_asked(board.clone(), agent);
    drop(queued.expect("queued"));

    let mut askers = Vec::new();
    let mut tasks = vec![first];
    while let Some(task) = tasks.pop() {
        for message in crate::persist::run_task::outputs(task) {
            if let Message::File(FileMsg::PortSave(PortSaveMsg::Ended { asked_by, .. })) = &message
            {
                askers.push(asked_by.origin());
            }
            tasks.push(s.app.update(message));
        }
    }
    assert_eq!(askers, [OriginClass::Person, OriginClass::Agent]);
    assert_eq!(s.writes(), 2);
}

/// Ctrl+S twice, then the tab closed while the first write runs: that write
/// saves the board and lets it go, so the waiting save ends without a
/// failure card.
#[test]
fn a_waiting_save_of_a_board_closed_and_saved_ends_without_a_card() {
    let (mut s, board) = board_in(scene());
    let edited = encoded(&s.app, &board);
    let first = ctrl_s(&mut s.app);
    let queued = ctrl_s(&mut s.app);
    let tab = s.app.document_state.active_tab;
    let closed = s.app.close_tab_parking_dirty(tab);
    settle(&mut s.app, Task::batch([first, queued, closed]));

    assert_eq!(read(&board), edited, "the first write saved the board");
    assert_eq!(s.writes(), 1);
    assert!(!is_dirty(&s.app, &board));
    assert_eq!(s.app.document_view.error_notice, None, "no card");
    let saves = &s.app.document_state.document_saves;
    assert_eq!(saves.failure(&board), None, "no failure recorded");
    assert!(!saves.is_any_saving(), "nothing is left waiting");
}
