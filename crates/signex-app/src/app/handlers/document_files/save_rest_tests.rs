//! The sheet saves beside Ctrl+S through the document store (write-ledger.md,
//! Stage D): Save All, Save As, and the Overwrite and Re-create of the File
//! Changed on Disk card, which replace only what the card was about.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use signex_io::{BindOutcome, BindRefusal};

use super::save_port_tests::{
    Scene, ctrl_s, edit, encoded, open_sheet, scene, unbound_scene, with_tab,
};

use crate::app::contracts::SaveAllNext;
use crate::app::core::ports::admission::{BindCompletion, BindHolder};
use crate::app::handlers::menu::export::settle;
use crate::app::root_binding::folder_key;
use crate::app::{FileMsg, Message, OverlayMsg, Signex};
use crate::persist::ContentHash;

fn save_all(app: &mut Signex, paths: &[PathBuf]) {
    let task = app.begin_save_all("Save All", paths, &[], SaveAllNext::Nothing);
    settle(app, task);
}

fn save_as(app: &mut Signex, from: &Path, to: &Path) {
    let task = app.update(Message::File(FileMsg::SaveAs {
        from_path: from.to_path_buf(),
        to_path: to.to_path_buf(),
    }));
    settle(app, task);
}

fn overwrite(s: &mut Scene) {
    let chosen = OverlayMsg::DiskConflictOverwriteChosen;
    let task = s.app.update(Message::Overlay(chosen));
    settle(&mut s.app, task);
}

/// The scene with edit 1 refused because the file holds `theirs` (gone when
/// `None`), its card up.
fn conflicted(theirs: Option<&[u8]>) -> Scene {
    let mut s = scene();
    with_tab(&mut s.app, &s.sheet);
    edit(&mut s.app, &s.sheet, 1);
    match theirs {
        Some(bytes) => std::fs::write(&s.sheet, bytes).expect("an outside change"),
        None => std::fs::remove_file(&s.sheet).expect("the file goes"),
    }
    let task = ctrl_s(&mut s.app);
    settle(&mut s.app, task);
    assert!(s.app.document_view.error_notice.is_some(), "the card is up");
    s
}

/// Save All writes a project's sheet and a loose sheet whose folder is not
/// bound yet through the store, and only then says what it saved.
#[test]
fn save_all_writes_every_sheet_through_the_store() {
    let mut s = scene();
    edit(&mut s.app, &s.sheet, 1);
    let folder = tempfile::tempdir().expect("a temp folder");
    let loose = folder.path().join("loose.snxsch");
    open_sheet(&mut s.app, &loose);
    with_tab(&mut s.app, &loose);
    edit(&mut s.app, &loose, 2);
    let (first, second) = (encoded(&s.app, &s.sheet), encoded(&s.app, &loose));
    let paths = [s.sheet.clone(), loose.clone()];
    save_all(&mut s.app, &paths);

    assert_eq!(s.writes(), 2, "both through the store");
    assert_eq!(s.on_disk(), first);
    assert_eq!(std::fs::read(&loose).expect("the loose sheet"), second);
    assert!(!s.is_dirty());
    assert!(!s.app.document_state.is_document_dirty(&loose));
    assert_eq!(s.app.document_view.error_notice, None, "nothing failed");
    assert!(s.app.document_state.parked_save_all_settles.is_empty());
}

/// A Save All in a project folder that could not be bound writes nothing,
/// keeps the edits, and names the reason.
#[test]
fn save_all_in_an_unbound_folder_names_the_reason() {
    let mut s = unbound_scene();
    let refused = BindCompletion::for_tests(
        BindHolder::Project(s.project),
        folder_key(s.dir.path()).expect("a key"),
        BindOutcome::Refused(BindRefusal::NoStableIdentity),
    );
    let task = s.app.handle_root_bound(s.project, Ok(refused));
    settle(&mut s.app, task);
    edit(&mut s.app, &s.sheet, 1);
    let before = s.on_disk();
    let paths = [s.sheet.clone()];
    save_all(&mut s.app, &paths);

    assert_eq!(s.writes(), 0);
    assert_eq!(s.on_disk(), before);
    assert!(s.is_dirty());
    let failure = s.app.document_state.document_saves.failure(&s.sheet);
    let why = BindRefusal::NoStableIdentity.to_string();
    assert!(failure.is_some_and(|f| f.contains(&why)), "{failure:?}");
    assert!(s.app.document_view.error_notice.is_some(), "it is said");
}

/// A Save All whose write is lost does not report the sheet as saved.
#[test]
fn save_all_names_a_sheet_whose_answer_was_lost() {
    let mut s = scene();
    edit(&mut s.app, &s.sheet, 1);
    s.watch.drops.store(1, Ordering::SeqCst);
    let paths = [s.sheet.clone()];
    save_all(&mut s.app, &paths);

    assert!(s.is_dirty());
    assert!(s.app.document_view.error_notice.is_some(), "it is said");
}

/// An agent's Save All of a sheet of no project is refused as the agent's,
/// though its saves begin only after a probe of the sheet's folder.
#[test]
fn an_agents_save_all_stays_the_agents_after_the_probe() {
    let mut s = scene();
    let folder = tempfile::tempdir().expect("a temp folder");
    let loose = folder.path().join("loose.snxsch");
    open_sheet(&mut s.app, &loose);
    with_tab(&mut s.app, &loose);
    edit(&mut s.app, &loose, 1);
    let paths = [loose.clone()];
    let agent = crate::app::agent::Origin::agent(None);
    let task = (s.app).with_origin(agent, |app| {
        app.begin_save_all("Save All", &paths, &[], SaveAllNext::Nothing)
    });
    settle(&mut s.app, task);

    assert_eq!(s.writes(), 0);
    assert!(s.app.document_state.is_document_dirty(&loose));
    let failure = s.app.document_state.document_saves.failure(&loose);
    assert!(
        failure.is_some_and(|why| why.contains("no open project")),
        "{failure:?}"
    );
}

/// Save As into a folder of no project binds the picked folder, writes the
/// copy through the store over the file the dialog asked about, and leaves
/// the sheet's own file alone.
#[test]
fn save_as_binds_the_picked_folder_and_replaces_the_picked_file() {
    let mut s = scene();
    with_tab(&mut s.app, &s.sheet);
    edit(&mut s.app, &s.sheet, 1);
    let own = s.on_disk();
    let folder = tempfile::tempdir().expect("a temp folder");
    let target = folder.path().join("copy.snxsch");
    std::fs::write(&target, b"to be replaced").expect("the picked file");
    let from = s.sheet.clone();
    save_as(&mut s.app, &from, &target);

    assert_eq!(s.writes(), 1, "the store wrote it");
    assert_eq!(s.on_disk(), own, "the sheet's own file is untouched");
    let written = std::fs::read(&target).expect("the copy");
    assert_ne!(written, b"to be replaced");
    let state = &s.app.document_state;
    assert!(state.engines.contains_key(&target), "the copy is open");
    assert!(!state.is_document_dirty(&target));
    let baseline = state.document_saves.baseline(&target);
    assert_eq!(baseline, Some(ContentHash::of(&written)));
}

/// Save As whose picked folder cannot be bound writes nothing: the sheet
/// stays where it was, unsaved, and the card offers another pick.
#[test]
fn save_as_into_a_folder_that_cannot_be_bound_writes_nothing() {
    let mut s = scene();
    with_tab(&mut s.app, &s.sheet);
    edit(&mut s.app, &s.sheet, 1);
    let folder = tempfile::tempdir().expect("a temp folder");
    let target = folder.path().join("copy.snxsch");
    // Asked, and the bind it waits for answered with a refusal.
    let _bind = s.app.update(Message::File(FileMsg::SaveAs {
        from_path: s.sheet.clone(),
        to_path: target.clone(),
    }));
    let key = folder_key(folder.path()).expect("a key");
    let refused = BindCompletion::for_tests(
        BindHolder::Loose,
        key.clone(),
        BindOutcome::Refused(BindRefusal::NoStableIdentity),
    );
    let task = s.app.handle_loose_folder_bound(key, Ok(refused));
    settle(&mut s.app, task);

    assert_eq!(s.writes(), 0);
    assert!(!target.exists());
    assert!(s.is_dirty());
    let card = s.app.document_view.error_notice.as_ref().expect("a card");
    let offer = crate::app::state::NoticeAction::SaveAs {
        path: s.sheet.clone(),
    };
    assert_eq!(card.action, Some(offer));
}

/// Overwrite replaces the version its card was about.
#[test]
fn overwrite_replaces_what_the_card_was_about() {
    let mut s = conflicted(Some(b"theirs"));
    let ours = encoded(&s.app, &s.sheet);
    overwrite(&mut s);
    assert_eq!(s.on_disk(), ours);
    assert!(!s.is_dirty());
}

/// The file changed once more after the card came up: Overwrite does not
/// replace a version nobody was asked about. The card comes back, and its
/// Overwrite then replaces that version.
#[test]
fn overwrite_asks_again_when_the_file_changed_once_more() {
    let mut s = conflicted(Some(b"theirs"));
    let ours = encoded(&s.app, &s.sheet);
    std::fs::write(&s.sheet, b"theirs, later").expect("a second change");
    overwrite(&mut s);
    assert_eq!(s.on_disk(), b"theirs, later");
    assert!(s.is_dirty());
    assert!(s.app.document_view.error_notice.is_some(), "asked again");

    overwrite(&mut s);
    assert_eq!(s.on_disk(), ours);
    assert!(!s.is_dirty());
}

/// Re-create writes a deleted file again, but never over a file that
/// appeared there meanwhile.
#[test]
fn recreate_never_replaces_a_file_that_appeared() {
    let mut s = conflicted(None);
    let ours = encoded(&s.app, &s.sheet);
    overwrite(&mut s);
    assert_eq!(s.on_disk(), ours);

    let mut s = conflicted(None);
    std::fs::write(&s.sheet, b"appeared").expect("a new file");
    overwrite(&mut s);
    assert_eq!(s.on_disk(), b"appeared");
    assert!(s.is_dirty());
    assert!(s.app.document_view.error_notice.is_some(), "asked again");
}

/// The card the disk check raises with no save before it: its Overwrite
/// writes at once, without asking a second time.
#[test]
fn overwrite_from_the_disk_checks_card_writes_at_once() {
    let mut s = scene();
    with_tab(&mut s.app, &s.sheet);
    edit(&mut s.app, &s.sheet, 1);
    let ours = encoded(&s.app, &s.sheet);
    std::fs::write(&s.sheet, b"theirs").expect("an outside change");
    let poll = s.app.start_document_disk_poll();
    settle(&mut s.app, poll);
    assert!(s.app.document_view.error_notice.is_some(), "the card is up");
    overwrite(&mut s);
    assert_eq!(s.on_disk(), ours);
    assert!(!s.is_dirty());
}

/// A sheet with no recorded version never replaces a file it finds: the
/// card asks first.
#[test]
fn a_first_save_never_replaces_a_file_that_appeared() {
    let mut s = scene();
    let sheet = s.dir.path().join("new.snxsch");
    open_sheet(&mut s.app, &sheet);
    with_tab(&mut s.app, &sheet);
    (s.app.document_state.document_saves).forget_where(|path| path == sheet);
    std::fs::write(&sheet, b"appeared").expect("a file");
    edit(&mut s.app, &sheet, 1);
    let task = ctrl_s(&mut s.app);
    settle(&mut s.app, task);

    assert_eq!(std::fs::read(&sheet).expect("the file"), b"appeared");
    assert!(s.app.document_state.is_document_dirty(&sheet));
    assert!(s.app.document_view.error_notice.is_some(), "the card asks");
}
