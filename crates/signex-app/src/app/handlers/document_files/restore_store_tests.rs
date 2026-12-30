//! A History restore of a sheet or a board through the document store
//! (write-ledger.md, B8): it replaces only the version the open document was
//! read from or last saved as, for the subject that asked, and says so when
//! nothing was restored.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use iced::Task;
use signex_commands::admission::Subject;
use signex_io::{BindOutcome, BindRefusal};

use super::restore_commit_tests::commit_revision;
use super::save_async_tests::empty_board;
use super::save_port_tests::{Scene, ctrl_s, edit, encoded, scene, unbound_scene, with_tab};
use crate::app::core::ports::admission::{BindCompletion, BindHolder};
use crate::app::handlers::menu::export::settle;
use crate::app::root_binding::folder_key;
use crate::app::state::NoticeAction;
use crate::app::{FileMsg, Message, OverlayMsg, Signex};
use crate::persist::ContentHash;

/// The scene's sheet with two committed versions, `old` and the one open.
struct History {
    s: Scene,
    sha: String,
    old: Vec<u8>,
}

/// The file at `path` holds `bytes`, and its document is open as them.
fn on_disk_as_open(app: &mut Signex, path: &Path, bytes: &[u8]) {
    std::fs::write(path, bytes).expect("the file");
    app.record_disk_baseline(path, ContentHash::of(bytes));
    app.document_state.mark_document_clean(path);
}

/// Commit `first` as the sheet's old version, then open an edited one.
fn history_of(mut s: Scene, first: &[u8]) -> History {
    s.app.document_state.projects[0].data.enable_git = true;
    let text = std::str::from_utf8(first).expect("text");
    let sha = commit_revision(s.dir.path(), &s.sheet, text);
    edit(&mut s.app, &s.sheet, 1);
    let open = encoded(&s.app, &s.sheet);
    on_disk_as_open(&mut s.app, &s.sheet, &open);
    with_tab(&mut s.app, &s.sheet);
    let old = first.to_vec();
    History { s, sha, old }
}

fn history() -> History {
    let s = scene();
    let first = s.on_disk();
    history_of(s, &first)
}

fn click(h: &mut History) -> Task<Message> {
    let sha = h.sha.clone();
    h.s.app.click_restore_on_listed_history(&sha)
}

fn restore(h: &mut History) {
    let task = click(h);
    settle(&mut h.s.app, task);
}

/// What the open sheet holds.
fn open_bytes(h: &History) -> Vec<u8> {
    encoded(&h.s.app, &h.s.sheet)
}

fn baseline(app: &Signex, path: &Path) -> Option<ContentHash> {
    app.document_state.document_saves.baseline(path)
}

/// Who asked for each commit the restore queued; the update's tail, which
/// would start them, does not run.
fn commit_askers(app: &mut Signex, task: Task<Message>) -> Vec<Option<Subject>> {
    for message in crate::persist::run_task::outputs(task) {
        if let Message::File(FileMsg::PortSave(ended)) = message {
            let _ = app.dispatch_port_save(ended);
        }
    }
    let commits = &app.document_state.version_queue.queued();
    commits.iter().map(|c| c.asked_by.clone()).collect()
}

/// The store writes the restored sheet; the sheet shows it, clean, and the
/// next save compares with it.
#[test]
fn a_sheets_restore_goes_through_the_store() {
    let mut h = history();
    restore(&mut h);

    assert_eq!(h.s.writes(), 1, "the store wrote it");
    assert_eq!(h.s.on_disk(), h.old);
    assert_eq!(open_bytes(&h), h.old, "the sheet follows its file");
    assert!(!h.s.is_dirty());
    let recorded = baseline(&h.s.app, &h.s.sheet);
    assert_eq!(recorded, Some(ContentHash::of(&h.old)));
    let saves = &h.s.app.document_state.document_saves;
    assert!(!saves.is_saving(&h.s.sheet), "nothing is held any more");
}

/// A board is restored the same way.
#[test]
fn a_boards_restore_goes_through_the_store() {
    let mut s = scene();
    s.app.document_state.projects[0].data.enable_git = true;
    let board = s.dir.path().join("board.snxpcb");
    let encode = |board| {
        let text = signex_types::format::SnxPcb::new(board).write_string();
        text.expect("encode")
    };
    let old = encode(empty_board());
    let sha = commit_revision(s.dir.path(), &board, &old);
    let newer = format!("{old}\n");
    s.app
        .open_pcb_tab(board.clone(), "board".into(), empty_board());
    on_disk_as_open(&mut s.app, &board, newer.as_bytes());

    let task = s.app.click_restore_on_listed_history(&sha);
    settle(&mut s.app, task);

    assert_eq!(s.writes(), 1, "the store wrote it");
    assert_eq!(std::fs::read_to_string(&board).expect("the board"), old);
    assert!(!s.app.document_state.is_document_dirty(&board));
    let recorded = baseline(&s.app, &board);
    assert_eq!(recorded, Some(ContentHash::of(old.as_bytes())));
}

/// Another program changed the file: nothing is restored, the open sheet
/// stays, and the card asks. After Reload the restore replaces the version
/// the person has now seen.
#[test]
fn a_restore_over_an_outside_change_asks_first() {
    let mut h = history();
    let ours = open_bytes(&h);
    let theirs = [ours.as_slice(), b"\n"].concat();
    std::fs::write(&h.s.sheet, &theirs).expect("an outside change");
    restore(&mut h);

    assert_eq!(h.s.on_disk(), theirs, "their version is kept");
    assert_eq!(open_bytes(&h), ours);
    let card = h.s.app.document_view.error_notice.as_ref().expect("a card");
    assert!(
        matches!(&card.action, Some(NoticeAction::DiskChanged { path, .. }) if *path == h.s.sheet),
        "{card:?}"
    );

    let reload = Message::Overlay(OverlayMsg::DiskConflictReloadChosen);
    let task = h.s.app.update(reload);
    settle(&mut h.s.app, task);
    restore(&mut h);
    assert_eq!(h.s.on_disk(), h.old);
    assert!(!h.s.is_dirty());
}

/// A file deleted on disk is brought back by a restore.
#[test]
fn a_restore_brings_a_deleted_file_back() {
    let mut h = history();
    std::fs::remove_file(&h.s.sheet).expect("deleted");
    restore(&mut h);

    assert_eq!(h.s.writes(), 1, "the store wrote it");
    assert_eq!(h.s.on_disk(), h.old);
    assert!(!h.s.is_dirty());
}

/// A version that cannot be read as a sheet replaces neither the file nor
/// the open sheet.
#[test]
fn a_version_that_does_not_parse_is_not_restored() {
    let mut h = history_of(scene(), b"not a sheet");
    let ours = open_bytes(&h);
    restore(&mut h);

    assert_eq!(h.s.on_disk(), ours, "the file is untouched");
    assert_eq!(open_bytes(&h), ours, "the sheet stays open");
    assert!(!h.s.is_dirty());
    assert!(h.s.app.document_view.error_notice.is_some(), "it is said");
}

/// A version the project's history does not hold is said, and nothing is
/// written.
#[test]
fn a_version_the_history_does_not_hold_is_not_restored() {
    let mut h = history();
    let ours = open_bytes(&h);
    h.sha = "1234567890123456789012345678901234567890".into();
    restore(&mut h);

    assert_eq!(h.s.writes(), 0, "the store was not asked to write");
    assert_eq!(h.s.on_disk(), ours, "the file is untouched");
    assert!(!h.s.is_dirty());
    let card = h.s.app.document_view.error_notice.as_ref().expect("a card");
    let said = format!("{card:?}");
    assert!(said.contains("there is no such version"), "{said}");
}

/// Edits made while the restore runs stay open and unsaved.
#[test]
fn an_edit_during_a_store_restore_is_kept() {
    let mut h = history();
    let task = click(&mut h);
    edit(&mut h.s.app, &h.s.sheet, 2);
    let edited = open_bytes(&h);
    settle(&mut h.s.app, task);

    assert_eq!(h.s.writes(), 1, "the store wrote it");
    assert_eq!(h.s.on_disk(), h.old);
    assert_eq!(open_bytes(&h), edited);
    assert!(h.s.is_dirty());
    assert!(h.s.app.document_view.error_notice.is_some(), "it is said");
}

/// The tab is closed while the restore runs: the store still writes the
/// version, and what it wrote is recorded although nothing is open there.
#[test]
fn a_store_restore_whose_tab_was_closed_still_records_what_it_wrote() {
    let mut h = history();
    let task = click(&mut h);
    let tab = h.s.app.document_state.active_tab;
    let _closed = h.s.app.close_tab_parking_dirty(tab);
    let docs = &h.s.app.document_state;
    assert!(!docs.engines.contains_key(&h.s.sheet), "nothing is parked");
    assert_eq!(baseline(&h.s.app, &h.s.sheet), None, "the close forgot it");
    settle(&mut h.s.app, task);

    assert_eq!(h.s.writes(), 1, "the store wrote it");
    assert_eq!(h.s.on_disk(), h.old);
    let recorded = baseline(&h.s.app, &h.s.sheet);
    assert_eq!(recorded, Some(ContentHash::of(&h.old)));
    let docs = &h.s.app.document_state;
    assert!(!docs.engines.contains_key(&h.s.sheet), "it stays closed");
    assert!(!h.s.is_dirty());
}

/// A second click while the restore runs starts nothing and raises no card.
#[test]
fn a_second_click_during_a_store_restore_does_nothing() {
    let mut h = history();
    let first = click(&mut h);
    let second = click(&mut h);
    assert_eq!(second.units(), 0);
    assert!(h.s.app.document_view.error_notice.is_none());
    settle(&mut h.s.app, first);
    assert_eq!(h.s.writes(), 1, "one restore");
}

/// A project whose folder is not bound: refused with the reason, nothing
/// written, and Save Project As offered.
#[test]
fn a_restore_in_an_unbound_folder_is_refused_with_the_copy_offered() {
    let mut s = unbound_scene();
    let refused = BindCompletion::for_tests(
        BindHolder::Project(s.project),
        folder_key(s.dir.path()).expect("a key"),
        BindOutcome::Refused(BindRefusal::NoStableIdentity),
    );
    let task = s.app.handle_root_bound(s.project, Ok(refused));
    settle(&mut s.app, task);
    let first = s.on_disk();
    let mut h = history_of(s, &first);
    let before = h.s.on_disk();
    restore(&mut h);

    assert_eq!(h.s.on_disk(), before);
    let card = h.s.app.document_view.error_notice.as_ref().expect("a card");
    let project = h.s.project;
    assert_eq!(card.action, Some(NoticeAction::SaveProjectAs { project }));
    let said = card.system.as_ref().expect("the reason").to_string();
    assert!(said.contains(&BindRefusal::NoStableIdentity.to_string()));
}

/// The store's answer is lost: the open sheet is kept as unsaved, and a save
/// of it reads the file first and lands.
#[test]
fn a_lost_restore_keeps_the_open_sheet_as_unsaved() {
    let mut h = history();
    let ours = open_bytes(&h);
    h.s.watch.lands_then_drops.store(1, Ordering::SeqCst);
    restore(&mut h);

    assert_eq!(h.s.on_disk(), h.old, "it landed, unknown to the app");
    assert_eq!(open_bytes(&h), ours);
    assert!(h.s.is_dirty());
    assert!(h.s.app.document_view.error_notice.is_some(), "it is said");

    let task = ctrl_s(&mut h.s.app);
    settle(&mut h.s.app, task);
    assert_eq!(h.s.on_disk(), ours);
    assert!(!h.s.is_dirty());
}

/// The restore's commit carries the subject that clicked.
#[test]
fn a_restores_commit_carries_the_subject_that_asked() {
    let mut h = history();
    let task = click(&mut h);
    let askers = commit_askers(&mut h.s.app, task);
    assert_eq!(askers, [Some(h.s.app.window_subject())]);

    let mut h = history();
    let agent = crate::app::agent::Origin::agent(None);
    let sha = h.sha.clone();
    let task = (h.s.app).with_origin(agent, |app| app.click_restore_on_listed_history(&sha));
    let askers = commit_askers(&mut h.s.app, task);
    assert_eq!(askers, [Some(h.s.app.agent_subject())]);
}

/// While the last save's answer is lost the restore is refused: what it
/// would replace is not known.
#[test]
fn a_restore_after_a_lost_save_is_refused() {
    let mut h = history();
    edit(&mut h.s.app, &h.s.sheet, 2);
    h.s.watch.lands_then_drops.store(1, Ordering::SeqCst);
    let task = ctrl_s(&mut h.s.app);
    settle(&mut h.s.app, task);
    let landed: PathBuf = h.s.sheet.clone();
    let before = std::fs::read(&landed).expect("the sheet");
    h.s.app.document_view.error_notice = None;

    // The first click asks about the unsaved edits, the second restores.
    let asked = click(&mut h);
    settle(&mut h.s.app, asked);
    restore(&mut h);
    assert_eq!(h.s.on_disk(), before);
    assert_eq!(h.s.writes(), 1, "only the save wrote");
    assert!(h.s.app.document_view.error_notice.is_some(), "it is said");
}
