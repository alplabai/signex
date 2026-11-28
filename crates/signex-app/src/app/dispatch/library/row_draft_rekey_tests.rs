//! #2326 slice 4a (R0): a row draft across the events that change where it
//! lives or bring it back (relocate, table rename, autosave restore), pinned
//! before the draft moves into the core. `_today` tests pin behaviour
//! believed wrong; their comments name the suspected bug.

use super::row_draft_lifecycle_tests::{
    CLEAN, EDITED, GONE, Seen, edit_mpn, editor_event, open_from_browser, save, seen, send,
    stored_at,
};
use super::*;
use crate::app::dispatch::library::datasheet_save::picked_file;
use crate::autosave::{AutosaveMsg, RecoveryChoice};
use crate::library::component_preview::apply_inline_edit;
use crate::library::editor::datasheet_picker::DatasheetMode;
use crate::library::messages::{DatasheetMsg, EditorMsg, PickedPdf};
use crate::menu_bar::MenuMessage;

const PDF: &[u8] = b"%PDF-1.7 the datasheet";
const EDITED_MPN: &str = "EDITED-MPN";

/// Pin `PDF` on the row's primary document, staged, as a finished pick does.
fn pick(app: &mut Signex, address: &EditorAddress) -> String {
    let state = app.library.editors.get_mut(address).unwrap();
    apply_inline_edit(
        state,
        EditorMsg::Datasheet(DatasheetMsg::SetMode(0, DatasheetMode::PinnedPdf)),
    );
    let picked_for = state.row.documents()[0].clone();
    let file = picked_file(PDF.to_vec(), "ds.pdf".into());
    apply_inline_edit(
        state,
        EditorMsg::Datasheet(DatasheetMsg::UploadResult(Box::new(PickedPdf {
            index: 0,
            picked_for,
            file: Some(file),
        }))),
    );
    signex_library::datasheet_hash(PDF)
}

/// Rename the `.snxlib` on disk, as the rename worker does, and move the
/// mounted library after it (`LibraryState::relocate_library`).
fn relocate(f: &mut Fixture) -> PathBuf {
    let new = f.file.with_file_name("Moved.snxlib");
    std::fs::rename(&f.file, &new).unwrap();
    let old = f.file.clone();
    f.app
        .library
        .relocate_library(&old, &new)
        .expect("relocate");
    new
}

fn moved(f: &Fixture, new: &Path, row: usize) -> EditorAddress {
    EditorAddress::new(new.to_path_buf(), TABLE.into(), f.rows[row])
}

fn batch_rows(app: &Signex) -> Vec<EditorAddress> {
    app.library
        .batch_rows_in_flight
        .values()
        .map(|(_, address)| address.clone())
        .collect()
}

/// No draft at this key, while the draft under another key keeps Save All
/// enabled.
const GONE_HERE: Seen = Seen {
    save_all: true,
    ..GONE
};

// ── Relocate (library/state/relocate.rs) ────────────────────────────────

#[test]
fn relocate_moves_an_edited_draft_to_the_new_key_and_its_save_lands_there() {
    let mut f = fixture();
    let old = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &old);

    let new = relocate(&mut f);
    let address = moved(&f, &new, 0);

    assert_eq!(f.app.library.editors[&address].library_path, new);
    assert_eq!(seen(&mut f.app, &old), GONE_HERE);
    assert_eq!(seen(&mut f.app, &address), EDITED);

    save(&mut f, &address);

    assert_eq!(
        stored_at(&new, TABLE, f.rows[0]).primary_mpn.mpn,
        EDITED_MPN
    );
    assert!(!seen(&mut f.app, &address).dirty);
}

#[test]
fn the_rename_gate_counts_a_save_all_row_write_but_not_its_pdf_store_today() {
    // Suspected gap: the rename gate (`library_rename_refusal`, the
    // `writes.pending` check) does not see a Save All row whose staged PDFs
    // are still being stored; only the rename worker's save barrier waits.
    let mut f = fixture();
    let plain = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &plain);
    let plain_batch = f.app.update(Message::Menu(MenuMessage::SaveAll));
    assert!(
        f.app.library.writes.pending(&f.file) > 0,
        "row write counted"
    );
    assert!(batch_rows(&f.app).is_empty(), "a plain row is not tracked");
    run_task(&mut f.app, plain_batch);

    let staged = open_from_browser(&mut f, 1);
    pick(&mut f.app, &staged);
    let store = f.app.update(Message::Menu(MenuMessage::SaveAll));

    assert_eq!(batch_rows(&f.app), vec![staged.clone()]);
    assert_eq!(
        f.app.library.writes.pending(&f.file),
        0,
        "the PDF store is not a counted write"
    );
    run_task(&mut f.app, store);
    assert!(f.app.library.batch_rows_in_flight.is_empty());
}

#[test]
fn relocating_while_a_save_all_pdf_store_runs_abandons_the_row_save_today() {
    // Suspected bug: `batch_rows_in_flight` / `batch_row_failures` keep the
    // old address through a relocate, and the store's completion names the
    // old address, finds no editor there and abandons the save. Save All
    // then settles as if the row were written; the moved draft stays dirty
    // and unsaved. Reachable when the rename completes before the store's
    // completion message is handled.
    let mut f = fixture();
    let old = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &old);
    let hash = pick(&mut f.app, &old);
    let store = f.app.update(Message::Menu(MenuMessage::SaveAll));
    assert_eq!(batch_rows(&f.app), vec![old.clone()]);

    let new = relocate(&mut f);
    let address = moved(&f, &new, 0);
    assert_eq!(batch_rows(&f.app), vec![old.clone()], "not rebased");

    run_task(&mut f.app, store);

    let editor = &f.app.library.editors[&address];
    assert!(
        editor.saving_row.is_some(),
        "the moved draft still looks saving"
    );
    assert!(f.app.library.batch_rows_in_flight.is_empty());
    assert!(
        f.app.library.batch_row_failures.is_empty(),
        "no failure kept"
    );
    assert_ne!(
        stored_at(&new, TABLE, f.rows[0]).primary_mpn.mpn,
        EDITED_MPN
    );
    assert!(
        signex_library::datasheet_asset_path(&new, &hash)
            .unwrap()
            .exists(),
        "the PDF was stored, the row that pins it was not"
    );
    assert_eq!(seen(&mut f.app, &address), EDITED);
}

// ── Table rename (browser/tables.rs, write_done.rs) ────────────────────

fn rename_table(f: &mut Fixture, to: &str) {
    f.browser().renaming_table = Some((TABLE.into(), to.into()));
    send(
        f,
        LibraryMessage::BrowserConfirmRenameTable {
            library_path: f.file.clone(),
        },
    );
}

#[test]
fn a_table_rename_leaves_an_edited_draft_on_the_old_table_name_today() {
    // Suspected bug: `table_renamed` re-keys the browser only. The draft's
    // key and its `table` copy keep the old name, though the message doc
    // says "swaps every in-memory reference to the table".
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &address);

    rename_table(&mut f, "Q");

    let renamed = EditorAddress::new(f.file.clone(), "Q".into(), f.rows[0]);
    assert!(!f.app.library.editors.contains_key(&renamed));
    assert_eq!(f.app.library.editors[&address].table, TABLE);
    assert_eq!(seen(&mut f.app, &address), EDITED);
    assert_eq!(seen(&mut f.app, &renamed), GONE_HERE);
}

#[test]
fn saving_a_draft_after_its_table_was_renamed_is_refused_and_keeps_the_edit_today() {
    // Suspected bug (same root as above): the save targets the old table
    // name, which no longer exists, so the draft cannot be saved at all
    // until it is closed and reopened, which discards the edit.
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &address);
    rename_table(&mut f, "Q");

    save(&mut f, &address);

    assert!(f.app.document_view.error_notice.is_some(), "Save Failed");
    assert_ne!(
        stored_at(&f.file, "Q", f.rows[0]).primary_mpn.mpn,
        EDITED_MPN
    );
    assert_eq!(seen(&mut f.app, &address), EDITED);
}

// ── Autosave restore (handlers/autosave_row.rs) ────────────────────────

/// Turn autosave on, writing recovery copies under `dir`.
fn autosave_into(app: &mut Signex, dir: &Path) {
    app.document_state.autosave.set_dir(Some(dir.to_path_buf()));
    app.ui_state.autosave_enabled = true;
}

fn tick(app: &mut Signex) {
    let task = app.update(Message::Autosave(AutosaveMsg::Ticked));
    run_task(app, task);
}

/// A second run: a fresh app mounting the same library, the row opened,
/// and the recovery offer answered with Restore.
fn restore_in_next_run(f: &Fixture, recovery: &Path) -> (Signex, EditorAddress) {
    let (mut app, _boot) = Signex::new();
    autosave_into(&mut app, recovery);
    app.library.open_library(f.file.clone()).expect("mount");
    let task = app.update(Message::Library(LibraryMessage::OpenComponentRow {
        library_path: f.file.clone(),
        table: TABLE.into(),
        row_id: f.rows[0],
    }));
    run_task(&mut app, task);
    let address = f.address(0);
    assert!(
        app.document_state.autosave.current_offer().is_some(),
        "offered"
    );
    let task = app.update(Message::Autosave(AutosaveMsg::Recovery(
        RecoveryChoice::Restore,
    )));
    run_task(&mut app, task);
    (app, address)
}

#[test]
fn a_restored_row_is_an_unsaved_edit_that_undo_can_step_and_save_writes() {
    let mut f = fixture();
    let recovery = f._dir.path().join("recovery");
    autosave_into(&mut f.app, &recovery);
    let address = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &address);
    tick(&mut f.app);

    let (mut next, address) = restore_in_next_run(&f, &recovery);

    assert_eq!(
        next.library.editors[&address].row.primary_mpn.mpn,
        EDITED_MPN
    );
    assert_eq!(seen(&mut next, &address), EDITED);
    let task = next.update(editor_event(&address, EditorMsg::SaveDraft));
    run_task(&mut next, task);
    assert_eq!(
        stored_at(&f.file, TABLE, f.rows[0]).primary_mpn.mpn,
        EDITED_MPN
    );
    assert!(!seen(&mut next, &address).dirty);
}

#[test]
fn a_restored_row_pinning_a_staged_pdf_saves_a_pin_with_no_pdf_today() {
    // Suspected data loss: the recovery copy keeps the row's hash pin but
    // not the staged PDF bytes (autosave_row.rs). After Restore nothing is
    // staged, so the save's missing-asset check (`row_write_of`) has nothing
    // to compare and writes a row whose datasheet points at no file.
    let mut f = fixture();
    let recovery = f._dir.path().join("recovery");
    autosave_into(&mut f.app, &recovery);
    let address = open_from_browser(&mut f, 0);
    let hash = pick(&mut f.app, &address);
    tick(&mut f.app);

    let (mut next, address) = restore_in_next_run(&f, &recovery);
    assert!(next.library.editors[&address].staged_datasheets.is_empty());
    let task = next.update(editor_event(&address, EditorMsg::SaveDraft));
    run_task(&mut next, task);

    assert!(
        next.document_view.error_notice.is_none(),
        "saved, no warning"
    );
    let stored = stored_at(&f.file, TABLE, f.rows[0]);
    let signex_library::DatasheetRef::HashPinned { hash: pinned, .. } = stored.datasheet else {
        panic!("the pin was not saved");
    };
    assert_eq!(pinned, hash);
    assert!(
        !signex_library::datasheet_asset_path(&f.file, &hash)
            .unwrap()
            .exists(),
        "the pinned PDF is not in the library"
    );
    assert_eq!(
        seen(&mut next, &address),
        Seen {
            can_undo: true,
            ..CLEAN
        }
    );
}
