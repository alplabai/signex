//! #1185 — autosave and recovery for the symbol and footprint editors.
//!
//! Real files, the real sidecar writer and the real recovery prompt: a draft
//! autosaved by one run is offered, restored or discarded by the next.

use std::path::{Path, PathBuf};

use signex_app::app::{FileMsg, Message, Signex};
use signex_app::autosave::{AutosaveMsg, RecoveryChoice, sidecar};
use signex_app::library::messages::{LibraryMessage, PrimitiveEdit};

use super::complete;

#[derive(Clone, Copy)]
enum Kind {
    Symbol,
    Footprint,
}

impl Kind {
    fn file_name(self) -> &'static str {
        match self {
            Kind::Symbol => "Part.snxsym",
            Kind::Footprint => "Part.snxfpt",
        }
    }

    fn write_original(self, path: &Path) {
        let text = match self {
            Kind::Symbol => {
                signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("Original"))
                    .to_toml_string()
                    .unwrap()
            }
            Kind::Footprint => signex_library::FootprintFile::from_footprint(
                signex_library::Footprint::empty("Original"),
            )
            .to_toml_string()
            .unwrap(),
        };
        std::fs::write(path, text).unwrap();
    }
}

struct Fixture {
    app: Signex,
    kind: Kind,
    doc: PathBuf,
    recovery: PathBuf,
    _tmp: tempfile::TempDir,
}

fn open(app: &mut Signex, doc: &Path) {
    let task = app.update(Message::File(FileMsg::Opened(Some(doc.to_path_buf()))));
    complete(app, task);
}

fn fresh_run(recovery: &Path, doc: &Path) -> Signex {
    let (mut app, _boot) = Signex::new();
    app.document_state
        .autosave
        .set_dir(Some(recovery.to_path_buf()));
    app.ui_state.autosave_enabled = true;
    open(&mut app, doc);
    app
}

fn name_in_editor(app: &Signex, kind: Kind, doc: &Path) -> String {
    match kind {
        Kind::Symbol => app.document_state.symbol_editors[doc]
            .primitive()
            .name
            .clone(),
        Kind::Footprint => app.document_state.footprint_editors[doc]
            .primitive()
            .name
            .clone(),
    }
}

fn is_dirty(app: &Signex, kind: Kind, doc: &Path) -> bool {
    match kind {
        Kind::Symbol => app.document_state.symbol_editors[doc].is_dirty(),
        Kind::Footprint => app.document_state.footprint_editors[doc].is_dirty(),
    }
}

/// Rename the open primitive and mark the editor dirty, as an edit would.
fn edit(app: &mut Signex, kind: Kind, doc: &Path, name: &str) {
    match kind {
        Kind::Symbol => {
            let editor = app.document_state.symbol_editors.get_mut(doc).unwrap();
            editor.primitive_mut().name = name.to_string();
            editor.mark_dirty();
        }
        Kind::Footprint => {
            let editor = app.document_state.footprint_editors.get_mut(doc).unwrap();
            editor.primitive_mut().name = name.to_string();
            editor.mark_dirty();
        }
    }
}

fn tick(app: &mut Signex) {
    let task = app.update(Message::Autosave(AutosaveMsg::Ticked));
    complete(app, task);
}

fn answer(app: &mut Signex, choice: RecoveryChoice) {
    let task = app.update(Message::Autosave(AutosaveMsg::Recovery(choice)));
    complete(app, task);
}

fn fixture(kind: Kind) -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let doc = tmp.path().join(kind.file_name());
    let recovery = tmp.path().join("recovery");
    kind.write_original(&doc);
    let app = fresh_run(&recovery, &doc);
    Fixture {
        app,
        kind,
        doc,
        recovery,
        _tmp: tmp,
    }
}

fn sidecar_of(f: &Fixture) -> PathBuf {
    sidecar::sidecar_path(&f.recovery, &f.doc)
}

/// The first run edited and autosaved; a second run then opens the file.
fn next_run(kind: Kind) -> (Fixture, Signex, Vec<u8>) {
    let mut f = fixture(kind);
    edit(&mut f.app, kind, &f.doc, "Edited");
    tick(&mut f.app);
    assert!(sidecar_of(&f).exists(), "the tick wrote a recovery copy");
    let on_disk = std::fs::read(&f.doc).unwrap();
    let next = fresh_run(&f.recovery, &f.doc);
    (f, next, on_disk)
}

fn each_kind(check: impl Fn(Kind)) {
    check(Kind::Symbol);
    check(Kind::Footprint);
}

#[test]
fn a_dirty_editor_gets_a_sidecar_and_the_real_file_is_untouched() {
    each_kind(|kind| {
        let mut f = fixture(kind);
        let before = std::fs::read(&f.doc).unwrap();
        edit(&mut f.app, kind, &f.doc, "Edited");
        tick(&mut f.app);
        assert!(sidecar_of(&f).exists());
        assert_eq!(std::fs::read(&f.doc).unwrap(), before);
        assert!(is_dirty(&f.app, f.kind, &f.doc), "a copy is not a save");
    });
}

/// A placed footprint pad reaches the recovery copy and the real file is
/// untouched (#3314). The recovery copy syncs the editor's pads into a copy
/// of the file first; that sync is defensive, as no GUI path leaves a pad
/// edit unsynced.
#[test]
fn a_footprint_recovery_copy_carries_a_placed_pad() {
    use signex_app::library::messages::FootprintEditorMsg;

    let mut f = fixture(Kind::Footprint);
    let before = std::fs::read(&f.doc).unwrap();
    let task = f
        .app
        .update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
            path: f.doc.clone(),
            msg: PrimitiveEdit::Footprint(FootprintEditorMsg::AddPad {
                x_mm: 1.5,
                y_mm: 0.0,
            }),
        }));
    complete(&mut f.app, task);
    tick(&mut f.app);

    let copy = std::fs::read_to_string(sidecar_of(&f)).unwrap();
    let copy = signex_library::FootprintFile::from_toml_str(&copy).unwrap();
    assert_eq!(copy.footprints[0].pads.len(), 1, "the copy has the pad");
    assert_eq!(copy.footprints[0].pads[0].position[0], 1.5);
    assert_eq!(
        std::fs::read(&f.doc).unwrap(),
        before,
        "the real file is untouched"
    );
}

/// #3400: the recovery copy holds a pad where the view holds it, when the
/// view is ahead of the editor's file, as a solve leaves it until the next
/// sync (#3341). The copy syncs into a copy of the file; the editor's own
/// file stays behind.
#[test]
fn a_footprint_recovery_copy_carries_a_pad_the_file_has_not_caught_up_with() {
    use signex_app::library::messages::FootprintEditorMsg;

    let mut f = fixture(Kind::Footprint);
    let task = f
        .app
        .update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
            path: f.doc.clone(),
            msg: PrimitiveEdit::Footprint(FootprintEditorMsg::AddPad {
                x_mm: 1.5,
                y_mm: 0.0,
            }),
        }));
    complete(&mut f.app, task);
    let file_pad_x = |app: &Signex, doc: &Path| {
        let editor = &app.document_state.footprint_editors[doc];
        editor.draft.file.footprints[0].pads[0].position[0]
    };
    // The view moves the pad; the editor's file is not synced.
    let editor = f
        .app
        .document_state
        .footprint_editors
        .get_mut(&f.doc)
        .unwrap();
    editor.draft.content.pads[0].position_mm = (4.0, 0.0);
    assert_eq!(file_pad_x(&f.app, &f.doc), 1.5, "the file is behind");

    tick(&mut f.app);

    let copy = std::fs::read_to_string(sidecar_of(&f)).unwrap();
    let copy = signex_library::FootprintFile::from_toml_str(&copy).unwrap();
    assert_eq!(copy.footprints[0].pads.len(), 1);
    assert_eq!(
        copy.footprints[0].pads[0].position[0], 4.0,
        "the copy has the view's pad"
    );
    assert_eq!(
        file_pad_x(&f.app, &f.doc),
        1.5,
        "a recovery copy leaves the editor's file as it was"
    );
}

#[test]
fn a_clean_editor_gets_no_sidecar() {
    each_kind(|kind| {
        let mut f = fixture(kind);
        tick(&mut f.app);
        assert!(!sidecar_of(&f).exists());
    });
}

#[test]
fn autosave_off_writes_no_editor_sidecar() {
    each_kind(|kind| {
        let mut f = fixture(kind);
        f.app.ui_state.autosave_enabled = false;
        edit(&mut f.app, kind, &f.doc, "Edited");
        tick(&mut f.app);
        assert!(!sidecar_of(&f).exists());
    });
}

#[test]
fn saving_the_editor_removes_the_sidecar() {
    each_kind(|kind| {
        let mut f = fixture(kind);
        edit(&mut f.app, kind, &f.doc, "Edited");
        tick(&mut f.app);
        assert!(sidecar_of(&f).exists());

        let task = f
            .app
            .update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
                path: f.doc.clone(),
                msg: PrimitiveEdit::Save,
            }));
        complete(&mut f.app, task);

        assert!(!is_dirty(&f.app, kind, &f.doc));
        assert!(!sidecar_of(&f).exists(), "a save drops the recovery copy");
    });
}

#[test]
fn opening_a_file_with_an_earlier_copy_offers_it() {
    each_kind(|kind| {
        let (f, next, _) = next_run(kind);
        let offer = next.document_state.autosave.current_offer().expect("offer");
        assert_eq!(offer.path, f.doc);
        assert!(sidecar_of(&f).exists(), "offering deletes nothing");
    });
}

#[test]
fn restore_loads_the_copy_as_unsaved_edits_and_never_writes_the_file() {
    each_kind(|kind| {
        let (f, mut next, on_disk) = next_run(kind);
        assert_eq!(name_in_editor(&next, kind, &f.doc), "Original");
        answer(&mut next, RecoveryChoice::Restore);

        assert_eq!(name_in_editor(&next, kind, &f.doc), "Edited");
        assert!(is_dirty(&next, kind, &f.doc), "restored content is unsaved");
        assert!(next.document_state.is_document_dirty(&f.doc));
        assert_eq!(std::fs::read(&f.doc).unwrap(), on_disk);
        assert!(sidecar_of(&f).exists(), "the copy stays until a save");

        let task = next.update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
            path: f.doc.clone(),
            msg: PrimitiveEdit::Save,
        }));
        complete(&mut next, task);
        assert!(!sidecar_of(&f).exists());
        assert_ne!(std::fs::read(&f.doc).unwrap(), on_disk);
    });
}

#[test]
fn discard_deletes_the_copy_and_leaves_the_editor_clean() {
    each_kind(|kind| {
        let (f, mut next, on_disk) = next_run(kind);
        answer(&mut next, RecoveryChoice::Discard);
        assert!(!sidecar_of(&f).exists());
        assert!(!is_dirty(&next, kind, &f.doc));
        assert_eq!(name_in_editor(&next, kind, &f.doc), "Original");
        assert_eq!(std::fs::read(&f.doc).unwrap(), on_disk);
    });
}

#[test]
fn decide_later_keeps_the_copy_and_autosave_does_not_overwrite_it() {
    each_kind(|kind| {
        let (f, mut next, _) = next_run(kind);
        let copy = std::fs::read(sidecar_of(&f)).unwrap();
        answer(&mut next, RecoveryChoice::Later);
        edit(&mut next, kind, &f.doc, "Edited again");
        tick(&mut next);
        assert_eq!(std::fs::read(sidecar_of(&f)).unwrap(), copy);
    });
}

/// The replaced file has a copy an earlier run left and nobody has seen.
#[test]
fn a_save_as_over_a_file_offers_that_files_earlier_copy() {
    each_kind(|kind| {
        let mut f = fixture(kind);
        let taken = f.doc.with_file_name(format!("Taken{}", kind.file_name()));
        kind.write_original(&taken);
        sidecar::write(&f.recovery, &taken, b"edits nobody has seen").unwrap();

        edit(&mut f.app, kind, &f.doc, "Edited");
        let task = f.app.update(Message::File(FileMsg::SavePrimitiveAs {
            from_path: f.doc.clone(),
            to_path: taken.clone(),
        }));
        complete(&mut f.app, task);
        edit(&mut f.app, kind, &taken, "Edited again");
        tick(&mut f.app);

        let kept = std::fs::read(sidecar::sidecar_path(&f.recovery, &taken)).unwrap();
        assert_eq!(kept, b"edits nobody has seen");
        let offer = f.app.document_state.autosave.current_offer();
        assert_eq!(offer.expect("an offer").path, taken);
    });
}

const UNSEEN: &[u8] = b"edits nobody has seen";

/// An edited editor and a second file with a copy an earlier run left.
fn beside_an_unseen_copy(kind: Kind) -> (Fixture, PathBuf) {
    let mut f = fixture(kind);
    let taken = f.doc.with_file_name(format!("Taken{}", kind.file_name()));
    kind.write_original(&taken);
    sidecar::write(&f.recovery, &taken, UNSEEN).unwrap();
    edit(&mut f.app, kind, &f.doc, "Edited");
    (f, taken)
}

/// Start the Save As of the open editor over `taken`; its write runs with the
/// task.
fn start_save_as(f: &mut Fixture, taken: &Path) -> iced::Task<Message> {
    f.app.update(Message::File(FileMsg::SavePrimitiveAs {
        from_path: f.doc.clone(),
        to_path: taken.to_path_buf(),
    }))
}

fn assert_unseen_copy_kept_and_autosave_free(f: &Fixture, taken: &Path) {
    let kept = std::fs::read(sidecar::sidecar_path(&f.recovery, taken)).unwrap();
    assert_eq!(kept, UNSEEN);
    let held = f.app.document_state.autosave.checking_paths().count();
    assert_eq!(held, 0, "autosave is held for good");
}

#[test]
fn an_edit_and_a_tick_during_a_save_as_leave_the_unseen_copy() {
    each_kind(|kind| {
        let (mut f, taken) = beside_an_unseen_copy(kind);
        let write = start_save_as(&mut f, &taken);
        edit(&mut f.app, kind, &taken, "Edited while writing");
        tick(&mut f.app);
        complete(&mut f.app, write);

        assert_unseen_copy_kept_and_autosave_free(&f, &taken);
        let offer = f.app.document_state.autosave.current_offer();
        assert_eq!(offer.expect("an offer").path, taken);

        answer(&mut f.app, RecoveryChoice::Discard);
        tick(&mut f.app);
        let copy = std::fs::read(sidecar::sidecar_path(&f.recovery, &taken)).unwrap();
        assert_ne!(copy, UNSEEN, "the edit gets its copy once answered");
    });
}

#[test]
fn a_save_as_whose_write_fails_leaves_the_unseen_copy() {
    each_kind(|kind| {
        let (mut f, taken) = beside_an_unseen_copy(kind);
        let write = start_save_as(&mut f, &taken);
        edit(&mut f.app, kind, &taken, "Edited while writing");
        tick(&mut f.app);
        // A folder sits at the target now, so the file cannot be written.
        std::fs::remove_file(&taken).unwrap();
        std::fs::create_dir(&taken).unwrap();
        complete(&mut f.app, write);

        assert!(is_dirty(&f.app, kind, &f.doc), "back at its own file");
        assert_unseen_copy_kept_and_autosave_free(&f, &taken);
    });
}

#[test]
fn a_save_as_refused_before_its_write_leaves_autosave_free() {
    each_kind(|kind| {
        let (mut f, taken) = beside_an_unseen_copy(kind);
        let docs = &mut f.app.document_state;
        let _running = docs.document_saves.begin_work(taken.clone());
        let refused = start_save_as(&mut f, &taken);
        complete(&mut f.app, refused);

        assert!(is_dirty(&f.app, kind, &f.doc), "back at its own file");
        assert_unseen_copy_kept_and_autosave_free(&f, &taken);
    });
}

#[test]
fn an_editor_closed_during_its_save_as_leaves_the_unseen_copy() {
    each_kind(|kind| {
        let (mut f, taken) = beside_an_unseen_copy(kind);
        let write = start_save_as(&mut f, &taken);
        edit(&mut f.app, kind, &taken, "Edited while writing");
        tick(&mut f.app);
        let docs = &mut f.app.document_state;
        docs.tabs.clear();
        docs.symbol_editors.remove(&taken);
        docs.footprint_editors.remove(&taken);
        complete(&mut f.app, write);

        assert_unseen_copy_kept_and_autosave_free(&f, &taken);
    });
}

/// The original file is opened again during the write, so the draft stays at
/// the target whether the write lands or fails.
#[test]
fn a_save_as_whose_original_was_reopened_offers_the_unseen_copy() {
    for fails in [false, true] {
        each_kind(|kind| {
            let (mut f, taken) = beside_an_unseen_copy(kind);
            let write = start_save_as(&mut f, &taken);
            open(&mut f.app, &f.doc);
            if fails {
                std::fs::remove_file(&taken).unwrap();
                std::fs::create_dir(&taken).unwrap();
            }
            let messages = super::run(write);
            if fails {
                std::fs::remove_dir(&taken).unwrap();
                kind.write_original(&taken);
            }
            for message in messages {
                let next = f.app.update(message);
                complete(&mut f.app, next);
            }
            edit(&mut f.app, kind, &taken, "Edited again");
            tick(&mut f.app);

            assert_unseen_copy_kept_and_autosave_free(&f, &taken);
            let offer = f.app.document_state.autosave.current_offer();
            assert_eq!(offer.expect("an offer").path, taken);
        });
    }
}

#[test]
fn a_copy_identical_to_the_file_is_removed_at_open_and_never_offered() {
    each_kind(|kind| {
        let tmp = tempfile::tempdir().unwrap();
        let doc = tmp.path().join(kind.file_name());
        let recovery = tmp.path().join("recovery");
        kind.write_original(&doc);
        sidecar::write(&recovery, &doc, &std::fs::read(&doc).unwrap()).unwrap();

        let app = fresh_run(&recovery, &doc);
        assert!(app.document_state.autosave.current_offer().is_none());
        assert!(!sidecar::sidecar_path(&recovery, &doc).exists());
    });
}

#[test]
fn a_copy_that_is_not_a_readable_primitive_is_refused_and_kept() {
    each_kind(|kind| {
        let tmp = tempfile::tempdir().unwrap();
        let doc = tmp.path().join(kind.file_name());
        let recovery = tmp.path().join("recovery");
        kind.write_original(&doc);
        sidecar::write(&recovery, &doc, b"not a primitive").unwrap();

        let mut app = fresh_run(&recovery, &doc);
        assert!(app.document_state.autosave.current_offer().is_some());
        answer(&mut app, RecoveryChoice::Restore);
        assert!(app.document_view.error_notice.is_some());
        assert!(sidecar::sidecar_path(&recovery, &doc).exists());
        assert_eq!(name_in_editor(&app, kind, &doc), "Original");
    });
}

#[test]
fn a_tick_during_an_in_flight_save_that_then_fails_keeps_the_sidecar() {
    each_kind(|kind| {
        let mut f = fixture(kind);
        edit(&mut f.app, kind, &f.doc, "Edited");
        tick(&mut f.app);
        assert!(sidecar_of(&f).exists());

        // The save starts: the editor reads clean, but nothing is on disk.
        let save = f
            .app
            .update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
                path: f.doc.clone(),
                msg: PrimitiveEdit::Save,
            }));
        assert!(!is_dirty(&f.app, kind, &f.doc));

        // A tick lands before the write completes.
        tick(&mut f.app);
        assert!(sidecar_of(&f).exists(), "a save in flight is not a save");

        // The write fails: a directory sits where the file belongs.
        std::fs::remove_file(&f.doc).unwrap();
        std::fs::create_dir(&f.doc).unwrap();
        for message in super::run(save) {
            let task = f.app.update(message);
            complete(&mut f.app, task);
        }

        assert!(is_dirty(&f.app, kind, &f.doc), "the failed draft is dirty");
        tick(&mut f.app);
        assert!(sidecar_of(&f).exists(), "the recovery copy survives");
    });
}

fn file_id(app: &Signex, kind: Kind, doc: &Path) -> uuid::Uuid {
    match kind {
        Kind::Symbol => app.document_state.symbol_editors[doc].draft.file.file_uuid,
        Kind::Footprint => {
            app.document_state.footprint_editors[doc]
                .draft
                .file
                .file_uuid
        }
    }
}

fn set_file_id(app: &mut Signex, kind: Kind, doc: &Path, id: uuid::Uuid) {
    match kind {
        Kind::Symbol => {
            app.document_state
                .symbol_editors
                .get_mut(doc)
                .expect("editor")
                .draft
                .file
                .file_uuid = id
        }
        Kind::Footprint => {
            app.document_state
                .footprint_editors
                .get_mut(doc)
                .expect("editor")
                .draft
                .file
                .file_uuid = id
        }
    }
}

/// #2172: a restore brings back the copy's content, not its identity.
#[test]
fn restore_keeps_the_id_of_the_open_editor() {
    each_kind(|kind| {
        let (f, mut next, _) = next_run(kind);
        let live = uuid::Uuid::now_v7();
        set_file_id(&mut next, kind, &f.doc, live);
        answer(&mut next, RecoveryChoice::Restore);
        assert_eq!(name_in_editor(&next, kind, &f.doc), "Edited");
        assert_eq!(file_id(&next, kind, &f.doc), live);
    });
}
