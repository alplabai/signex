//! What a recovery copy outlives: a failed write of a newer one, a Save As
//! of its sheet and a quit that discards; and a quit that waits for a copy
//! still being written.

use std::sync::mpsc;
use std::time::Duration;

use super::*;

/// Long enough for a quit that does not wait to be over.
const QUIT_WOULD_BE_OVER: Duration = Duration::from_millis(300);
/// Shorter than the limit a quit waits at most, so a quit that ends in it
/// ended because the write did.
const BEFORE_THE_QUIT_LIMIT: Duration = Duration::from_secs(5);

/// One more wire in the sheet at `doc`, left unsaved.
fn edit(app: &mut Signex, doc: &Path) {
    let wire = signex_types::schematic::Wire {
        uuid: uuid::Uuid::now_v7(),
        ..Default::default()
    };
    let engine = app.document_state.engines.get_mut(doc).unwrap();
    engine
        .execute(signex_engine::Command::PlaceWireSegment { wire })
        .unwrap();
    app.document_state.mark_document_dirty(doc);
}

fn save_as(app: &mut Signex, from: &Path, to: &Path) {
    signex_app::test_adapter::saves_to_disk(app);
    let task = app.update(Message::File(FileMsg::SaveAs {
        from_path: from.to_path_buf(),
        to_path: to.to_path_buf(),
    }));
    complete(app, task);
}

fn discard_all(f: &mut Fixture) -> Task<Message> {
    quit_modal(f);
    f.app.update(Message::Project(ProjectMsg::AppQuitConfirm(
        ProjectCloseChoice::DiscardAll,
    )))
}

#[cfg(unix)]
#[test]
fn a_failed_write_keeps_the_older_copy_and_a_later_tick_replaces_it() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |f: &Fixture, mode: u32| {
        std::fs::set_permissions(&f.recovery, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    let mut f = fixture(true);
    let task = tick(&mut f);
    complete(&mut f.app, task);
    let older = std::fs::read(sidecar_of(&f)).unwrap();

    let doc = f.doc.clone();
    edit(&mut f.app, &doc);
    mode(&f, 0o555);
    let is_writable_anyway = std::fs::write(f.recovery.join("probe"), b"").is_ok();
    let task = tick(&mut f);
    complete(&mut f.app, task);
    mode(&f, 0o755);
    if is_writable_anyway {
        // Running as a user that ignores permissions (root): nothing to test.
        return;
    }
    assert!(
        std::fs::read(sidecar_of(&f)).unwrap() == older,
        "a write that failed must leave the older copy whole"
    );

    let task = tick(&mut f);
    complete(&mut f.app, task);
    assert!(
        std::fs::read(sidecar_of(&f)).unwrap() != older,
        "the edit is still owed a copy"
    );
}

#[test]
fn a_quit_does_not_end_before_a_copy_being_written_is_done() {
    let mut f = fixture(true);
    let write = tick(&mut f);
    let quit = discard_all(&mut f);
    let (tell, ended) = mpsc::channel();
    let quitting = std::thread::spawn(move || {
        drop(run(quit));
        tell.send(()).unwrap();
    });

    assert!(
        ended.recv_timeout(QUIT_WOULD_BE_OVER).is_err(),
        "the quit went on although a recovery write had not run"
    );
    drop(run(write));
    ended
        .recv_timeout(BEFORE_THE_QUIT_LIMIT)
        .expect("the quit goes on once the write is done");
    quitting.join().unwrap();
}

#[test]
fn a_quit_that_discards_keeps_an_earlier_runs_copy_nobody_answered() {
    let (mut f, next, _) = next_run_opens_with_a_newer_copy();
    let earlier = std::fs::read(sidecar_of(&f)).unwrap();
    f.app = next;
    f.app.document_state.mark_document_dirty(&f.doc);

    let quit = discard_all(&mut f);
    complete(&mut f.app, quit);

    assert!(
        std::fs::read(sidecar_of(&f)).unwrap() == earlier,
        "Discard All is about this run's edits, not the earlier run's copy"
    );
}

#[test]
fn after_a_save_as_the_copy_is_kept_under_the_new_path() {
    let mut f = fixture(true);
    let task = tick(&mut f);
    complete(&mut f.app, task);
    assert!(sidecar_of(&f).exists());
    let renamed = f.doc.with_file_name("renamed.snxsch");

    let doc = f.doc.clone();
    save_as(&mut f.app, &doc, &renamed);
    assert!(renamed.is_file());
    assert!(!sidecar_of(&f).exists(), "its edits are saved now");

    edit(&mut f.app, &renamed);
    let task = tick(&mut f);
    complete(&mut f.app, task);
    assert!(sidecar::sidecar_path(&f.recovery, &renamed).is_file());
    assert!(
        !sidecar_of(&f).exists(),
        "nothing is written for the source"
    );
}

/// The source file still differs from the copy the user put off, so the copy
/// is offered when the source opens again.
#[test]
fn a_save_as_keeps_the_copy_of_its_source_the_user_put_off() {
    let (f, mut next, _) = next_run_opens_with_a_newer_copy();
    let earlier = std::fs::read(sidecar_of(&f)).unwrap();
    answer(&mut next, signex_app::autosave::RecoveryChoice::Later);
    let renamed = f.doc.with_file_name("renamed.snxsch");
    save_as(&mut next, &f.doc, &renamed);
    assert!(renamed.is_file());
    edit_and_tick(&mut next, &renamed);

    assert!(std::fs::read(sidecar_of(&f)).unwrap() == earlier);
    let (mut third, _boot) = Signex::new();
    let autosave = &mut third.document_state.autosave;
    autosave.set_dir(Some(f.recovery.clone()));
    open_from_disk(&mut third, &f.doc);
    assert!(third.document_state.autosave.current_offer().is_some());
}

/// The replaced file has a copy an earlier run left and nobody has seen: it is
/// offered as when that file opens, and autosave leaves it alone until then.
#[test]
fn a_save_as_over_a_file_offers_that_files_earlier_copy() {
    let mut f = fixture(true);
    let taken = f.doc.with_file_name("taken.snxsch");
    std::fs::write(&taken, "the file to replace\n").unwrap();
    sidecar::write(&f.recovery, &taken, b"edits nobody has seen").unwrap();

    let doc = f.doc.clone();
    save_as(&mut f.app, &doc, &taken);
    edit(&mut f.app, &taken);
    edit_and_tick(&mut f.app, &taken);

    let kept = std::fs::read(sidecar::sidecar_path(&f.recovery, &taken)).unwrap();
    assert_eq!(kept, b"edits nobody has seen");
    let offer = f.app.document_state.autosave.current_offer();
    assert_eq!(offer.expect("an offer").path, taken);
}

#[test]
fn a_failed_save_as_keeps_the_copy_of_the_unsaved_sheet() {
    let mut f = fixture(true);
    let task = tick(&mut f);
    complete(&mut f.app, task);
    let copy = std::fs::read(sidecar_of(&f)).unwrap();
    // A folder sits at the target, so the file cannot be written.
    let taken = f.doc.with_file_name("taken.snxsch");
    std::fs::create_dir(&taken).unwrap();

    let doc = f.doc.clone();
    save_as(&mut f.app, &doc, &taken);

    assert!(taken.is_dir());
    assert!(f.app.document_state.is_document_dirty(&f.doc));
    assert!(std::fs::read(sidecar_of(&f)).unwrap() == copy);
    assert_eq!(std::fs::read_to_string(&f.doc).unwrap(), ORIGINAL);
}
