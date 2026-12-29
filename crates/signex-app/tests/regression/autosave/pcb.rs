//! #1185 — autosave and recovery for PCB tabs.
//!
//! Real files, the real sidecar writer and the real recovery prompt: a board
//! autosaved by one run is offered, restored or discarded by the next. A
//! dirty board whose tab closes is parked, so quit, Save All and a reopen
//! still find it (#2149).

use std::path::{Path, PathBuf};

use signex_app::app::{
    ContextMenuMsg, FileMsg, Message, ProjectCloseChoice, ProjectMsg, Signex, TabContextAction,
    WindowMsg,
};
use signex_app::autosave::{AutosaveMsg, RecoveryChoice, sidecar};
use signex_app::menu_bar::MenuMessage;
use signex_app::test_adapter::BoardEngines;
use signex_engine::pcb::BoardEngine;
use signex_types::pcb::PcbBoard;

use super::complete;

const ORIGINAL_THICKNESS: f64 = 1.6;
const EDITED_THICKNESS: f64 = 2.4;

fn board(thickness: f64) -> PcbBoard {
    PcbBoard {
        sketch: None,
        stackup: None,
        rooms: Vec::new(),
        options: Default::default(),
        unknown: Default::default(),
        uuid: uuid::Uuid::nil(),
        version: 1,
        generator: "signex-test".into(),
        thickness,
        outline: vec![],
        layers: vec![],
        setup: None,
        nets: vec![],
        footprints: vec![],
        segments: vec![],
        vias: vec![],
        zones: vec![],
        graphics: vec![],
        texts: vec![],
        free: Default::default(),
    }
}

struct Fixture {
    app: Signex,
    doc: PathBuf,
    recovery: PathBuf,
    _tmp: tempfile::TempDir,
}

fn write_original(doc: &Path) {
    let text = signex_types::format::SnxPcb::new(board(ORIGINAL_THICKNESS))
        .write_string()
        .unwrap();
    std::fs::write(doc, text).unwrap();
}

fn fresh_run(recovery: &Path, doc: &Path) -> Signex {
    let (mut app, _boot) = Signex::new();
    app.document_state
        .autosave
        .set_dir(Some(recovery.to_path_buf()));
    app.ui_state.autosave_enabled = true;
    let task = app.update(Message::File(FileMsg::Opened(Some(doc.to_path_buf()))));
    complete(&mut app, task);
    app
}

fn fixture() -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let doc = tmp.path().join("board.snxpcb");
    let recovery = tmp.path().join("recovery");
    write_original(&doc);
    let app = fresh_run(&recovery, &doc);
    assert_eq!(thickness_in_tab(&app, &doc), ORIGINAL_THICKNESS);
    Fixture {
        app,
        doc,
        recovery,
        _tmp: tmp,
    }
}

fn thickness_in_tab(app: &Signex, doc: &Path) -> f64 {
    app.document_state
        .first_tab_board_engine(doc)
        .map(|engine| engine.board())
        .expect("an open PCB tab")
        .thickness
}

fn is_dirty(app: &Signex, doc: &Path) -> bool {
    app.document_state.is_document_dirty(doc)
}

/// Change the open board and mark its tab dirty, as an edit would.
fn edit(app: &mut Signex, doc: &Path) {
    *app.document_state.board_engine_mut(doc).unwrap() =
        BoardEngine::new(board(EDITED_THICKNESS), 1);
    app.document_state.mark_document_dirty(doc);
}

fn tick(app: &mut Signex) {
    let task = app.update(Message::Autosave(AutosaveMsg::Ticked));
    complete(app, task);
}

fn answer(app: &mut Signex, choice: RecoveryChoice) {
    let task = app.update(Message::Autosave(AutosaveMsg::Recovery(choice)));
    complete(app, task);
}

fn sidecar_of(f: &Fixture) -> PathBuf {
    sidecar::sidecar_path(&f.recovery, &f.doc)
}

/// The first run edited and autosaved; a second run then opens the file.
fn next_run() -> (Fixture, Signex, Vec<u8>) {
    let mut f = fixture();
    edit(&mut f.app, &f.doc.clone());
    tick(&mut f.app);
    assert!(sidecar_of(&f).exists(), "the tick wrote a recovery copy");
    let on_disk = std::fs::read(&f.doc).unwrap();
    let next = fresh_run(&f.recovery, &f.doc);
    (f, next, on_disk)
}

#[test]
fn a_dirty_pcb_gets_a_sidecar_and_the_real_file_is_untouched() {
    let mut f = fixture();
    let before = std::fs::read(&f.doc).unwrap();
    edit(&mut f.app, &f.doc.clone());
    tick(&mut f.app);
    assert!(sidecar_of(&f).exists());
    assert_eq!(std::fs::read(&f.doc).unwrap(), before);
    assert!(is_dirty(&f.app, &f.doc), "a copy is not a save");
}

#[test]
fn a_clean_pcb_gets_no_sidecar() {
    let mut f = fixture();
    tick(&mut f.app);
    assert!(!sidecar_of(&f).exists());
}

#[test]
fn autosave_off_writes_no_pcb_sidecar() {
    let mut f = fixture();
    f.app.ui_state.autosave_enabled = false;
    edit(&mut f.app, &f.doc.clone());
    tick(&mut f.app);
    assert!(!sidecar_of(&f).exists());
}

#[test]
fn saving_the_pcb_removes_the_sidecar() {
    let mut f = fixture();
    edit(&mut f.app, &f.doc.clone());
    tick(&mut f.app);
    assert!(sidecar_of(&f).exists());

    signex_app::test_adapter::saves_to_disk(&mut f.app);
    let task = f.app.update(Message::File(FileMsg::Save));
    complete(&mut f.app, task);

    assert!(!is_dirty(&f.app, &f.doc));
    assert!(!sidecar_of(&f).exists(), "a save drops the recovery copy");
}

#[test]
fn opening_a_pcb_with_an_earlier_copy_offers_it() {
    let (f, next, _) = next_run();
    let offer = next.document_state.autosave.current_offer().expect("offer");
    assert_eq!(offer.path, f.doc);
    assert!(sidecar_of(&f).exists(), "offering deletes nothing");
}

#[test]
fn restore_loads_the_copy_as_unsaved_edits_and_never_writes_the_file() {
    let (f, mut next, on_disk) = next_run();
    assert_eq!(thickness_in_tab(&next, &f.doc), ORIGINAL_THICKNESS);
    answer(&mut next, RecoveryChoice::Restore);

    assert_eq!(thickness_in_tab(&next, &f.doc), EDITED_THICKNESS);
    assert!(is_dirty(&next, &f.doc), "restored content is unsaved");
    assert!(next.document_state.is_document_dirty(&f.doc));
    assert_eq!(std::fs::read(&f.doc).unwrap(), on_disk);
    assert!(sidecar_of(&f).exists(), "the copy stays until a save");

    signex_app::test_adapter::saves_to_disk(&mut next);
    let task = next.update(Message::File(FileMsg::Save));
    complete(&mut next, task);
    assert!(!sidecar_of(&f).exists());
    assert_ne!(std::fs::read(&f.doc).unwrap(), on_disk);
}

#[test]
fn discard_deletes_the_copy_and_leaves_the_pcb_clean() {
    let (f, mut next, on_disk) = next_run();
    answer(&mut next, RecoveryChoice::Discard);
    assert!(!sidecar_of(&f).exists());
    assert!(!is_dirty(&next, &f.doc));
    assert_eq!(thickness_in_tab(&next, &f.doc), ORIGINAL_THICKNESS);
    assert_eq!(std::fs::read(&f.doc).unwrap(), on_disk);
}

#[test]
fn decide_later_keeps_the_copy_and_autosave_does_not_overwrite_it() {
    let (f, mut next, _) = next_run();
    let copy = std::fs::read(sidecar_of(&f)).unwrap();
    answer(&mut next, RecoveryChoice::Later);
    *next.document_state.board_engine_mut(&f.doc).unwrap() = BoardEngine::new(board(3.2), 1);
    next.document_state.mark_document_dirty(&f.doc);
    tick(&mut next);
    assert_eq!(std::fs::read(sidecar_of(&f)).unwrap(), copy);
}

fn save_as(app: &mut Signex, from: &Path, to: &Path) {
    signex_app::test_adapter::saves_to_disk(app);
    let task = app.update(Message::File(FileMsg::SaveAs {
        from_path: from.to_path_buf(),
        to_path: to.to_path_buf(),
    }));
    complete(app, task);
}

/// The replaced board has a copy an earlier run left and nobody has seen. The
/// open board has a copy of its own, which goes: its edits are saved.
#[test]
fn a_save_as_over_a_board_offers_that_boards_earlier_copy() {
    let mut f = fixture();
    let taken = f.doc.with_file_name("taken.snxpcb");
    write_original(&taken);
    sidecar::write(&f.recovery, &taken, b"edits nobody has seen").unwrap();
    edit(&mut f.app, &f.doc.clone());
    tick(&mut f.app);
    assert!(sidecar_of(&f).exists());

    save_as(&mut f.app, &f.doc.clone(), &taken);
    edit(&mut f.app, &taken);
    tick(&mut f.app);

    let kept = std::fs::read(sidecar::sidecar_path(&f.recovery, &taken)).unwrap();
    assert_eq!(kept, b"edits nobody has seen");
    let offer = f.app.document_state.autosave.current_offer();
    assert_eq!(offer.expect("an offer").path, taken);
    assert!(!sidecar_of(&f).exists());
}

/// As for a sheet: the source file still differs from the copy.
#[test]
fn a_save_as_keeps_the_copy_of_its_source_the_user_put_off() {
    let (f, mut next, _) = next_run();
    let earlier = std::fs::read(sidecar_of(&f)).unwrap();
    answer(&mut next, RecoveryChoice::Later);
    let renamed = f.doc.with_file_name("renamed.snxpcb");

    save_as(&mut next, &f.doc, &renamed);

    assert!(renamed.is_file());
    assert_eq!(std::fs::read(sidecar_of(&f)).unwrap(), earlier);
    assert!(!sidecar::sidecar_path(&f.recovery, &renamed).exists());
}

#[test]
fn a_copy_that_is_not_a_readable_pcb_is_refused_and_kept() {
    let tmp = tempfile::tempdir().unwrap();
    let doc = tmp.path().join("board.snxpcb");
    let recovery = tmp.path().join("recovery");
    write_original(&doc);
    sidecar::write(&recovery, &doc, b"not a board").unwrap();

    let mut app = fresh_run(&recovery, &doc);
    assert!(app.document_state.autosave.current_offer().is_some());
    answer(&mut app, RecoveryChoice::Restore);
    assert!(app.document_view.error_notice.is_some());
    assert!(sidecar::sidecar_path(&recovery, &doc).exists());
    assert_eq!(thickness_in_tab(&app, &doc), ORIGINAL_THICKNESS);
}

#[test]
fn a_tick_during_an_in_flight_save_that_then_fails_keeps_the_sidecar() {
    let mut f = fixture();
    edit(&mut f.app, &f.doc.clone());
    tick(&mut f.app);
    assert!(sidecar_of(&f).exists());

    signex_app::test_adapter::saves_to_disk(&mut f.app);
    let save = f.app.update(Message::File(FileMsg::Save));
    tick(&mut f.app);
    assert!(sidecar_of(&f).exists(), "a save in flight is not a save");

    // The write fails: a directory sits where the file belongs.
    std::fs::remove_file(&f.doc).unwrap();
    std::fs::create_dir(&f.doc).unwrap();
    for message in super::run(save) {
        let task = f.app.update(message);
        complete(&mut f.app, task);
    }

    assert!(is_dirty(&f.app, &f.doc), "the failed save leaves it dirty");
    tick(&mut f.app);
    assert!(sidecar_of(&f).exists(), "the recovery copy survives");
}

/// #2172: a restore brings back the copy's content, not its identity.
#[test]
fn restore_keeps_the_id_of_the_open_board() {
    let (f, mut next, _) = next_run();
    let live = uuid::Uuid::now_v7();
    let Some(engine) = next.document_state.board_engine_mut(&f.doc) else {
        panic!("an open PCB tab")
    };
    engine.reassign_document_id(live);
    answer(&mut next, RecoveryChoice::Restore);
    assert_eq!(thickness_in_tab(&next, &f.doc), EDITED_THICKNESS);
    assert_eq!(
        next.document_state
            .first_tab_board_engine(&f.doc)
            .unwrap()
            .board()
            .uuid,
        live
    );
}

/// Close the first tab the way the user does (its close button).
fn close_first_tab(app: &mut Signex) {
    let close = app.update(Message::ContextMenu(ContextMenuMsg::TabAction(
        TabContextAction::Close(0),
    )));
    complete(app, close);
}

/// Send `message` and run what it starts in the runtime's order, so a Save
/// All settles after its writes land.
fn send(app: &mut Signex, message: Message) {
    crate::settle_support::settle(app, message);
}

fn thickness_on_disk(doc: &Path) -> f64 {
    let text = std::fs::read_to_string(doc).unwrap();
    signex_types::format::SnxPcb::parse(&text)
        .unwrap()
        .board
        .thickness
}

/// The next run restored the copy, then the user closed the board's tab.
fn restored_then_closed() -> (Fixture, Signex, Vec<u8>) {
    let (f, mut next, on_disk) = next_run();
    answer(&mut next, RecoveryChoice::Restore);
    close_first_tab(&mut next);
    assert!(next.document_state.tabs.is_empty());
    (f, next, on_disk)
}

#[test]
fn a_restored_board_closed_from_its_tab_keeps_its_edits_and_copy() {
    let (f, mut next, on_disk) = restored_then_closed();
    assert!(
        is_dirty(&next, &f.doc),
        "the close parks the restored edits"
    );
    assert!(sidecar_of(&f).exists(), "the recovery copy is not swept");
    assert_eq!(std::fs::read(&f.doc).unwrap(), on_disk);

    let _ = next.update(Message::Window(WindowMsg::CloseMainWindow));
    let prompt = next
        .ui_state
        .app_quit_confirm
        .as_ref()
        .expect("quit prompts for the parked board");
    assert!(prompt.dirty_paths.contains(&f.doc));
}

#[test]
fn reopening_a_parked_board_shows_its_unsaved_edits() {
    let (f, mut next, on_disk) = restored_then_closed();
    send(
        &mut next,
        Message::File(FileMsg::Opened(Some(f.doc.clone()))),
    );
    assert_eq!(thickness_in_tab(&next, &f.doc), EDITED_THICKNESS);
    assert!(is_dirty(&next, &f.doc));
    assert_eq!(std::fs::read(&f.doc).unwrap(), on_disk);
}

#[test]
fn save_all_writes_a_parked_board() {
    let (f, mut next, _) = restored_then_closed();
    send(&mut next, Message::Menu(MenuMessage::SaveAll));
    assert_eq!(thickness_on_disk(&f.doc), EDITED_THICKNESS);
    assert!(!is_dirty(&next, &f.doc));
    assert!(!sidecar_of(&f).exists(), "a saved board needs no copy");
    assert!(next.document_view.error_notice.is_none());
}

#[test]
fn save_all_writes_a_dirty_board_in_its_tab() {
    let mut f = fixture();
    edit(&mut f.app, &f.doc.clone());
    send(&mut f.app, Message::Menu(MenuMessage::SaveAll));
    assert_eq!(thickness_on_disk(&f.doc), EDITED_THICKNESS);
    assert!(!is_dirty(&f.app, &f.doc));
    assert!(f.app.document_view.error_notice.is_none());
}

#[test]
fn quit_save_all_writes_a_parked_board() {
    let (f, mut next, _) = restored_then_closed();
    let _ = next.update(Message::Window(WindowMsg::CloseMainWindow));
    assert!(next.ui_state.app_quit_confirm.is_some());
    send(
        &mut next,
        Message::Project(ProjectMsg::AppQuitConfirm(ProjectCloseChoice::SaveAll)),
    );
    assert_eq!(thickness_on_disk(&f.doc), EDITED_THICKNESS);
    assert!(!is_dirty(&next, &f.doc));
    assert!(next.document_view.error_notice.is_none());
}

#[test]
fn quit_discard_all_drops_a_parked_board_and_its_recovery_copy() {
    let (f, mut next, on_disk) = restored_then_closed();
    assert!(sidecar_of(&f).exists());
    let _ = next.update(Message::Window(WindowMsg::CloseMainWindow));
    assert!(next.ui_state.app_quit_confirm.is_some());
    let quit = next.update(Message::Project(ProjectMsg::AppQuitConfirm(
        ProjectCloseChoice::DiscardAll,
    )));
    let mut driver = signex_app::task_driver::TaskDriver::new();
    driver.settle(&mut next, quit).expect("quit settled");
    assert!(driver.has_exited(), "the quit went through");
    assert!(!sidecar_of(&f).exists(), "the discard removes the copy");
    assert_eq!(std::fs::read(&f.doc).unwrap(), on_disk, "nothing written");
}
