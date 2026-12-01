//! #3262: no row save adds a datasheet pin (new or changed versus the stored
//! row) whose PDF the library does not hold; a pin the stored row already
//! has saves with a warning. The main case is a restored recovery copy,
//! which keeps the pin but not the staged bytes; its refusal is pinned in
//! `row_draft_rekey_tests::a_restored_row_pinning_a_staged_pdf_is_refused_and_stays_dirty`,
//! and a library with no files and an unchanged pin in
//! `edit_modal_tests::a_hash_pinned_datasheet_survives_editing_another_field_and_saving`.

use signex_i18n::RenderTranslatable as _;
use signex_library::{DatasheetRef, datasheet_asset_path, datasheet_hash};

use super::row_draft_lifecycle_tests::{edit, editor_event, open_from_browser, save, stored_at};
use super::*;
use crate::app::dispatch::library::datasheet_save::picked_file;
use crate::autosave::{AutosaveMsg, RecoveryChoice};
use crate::library::editor::datasheet_picker::DatasheetMode;
use crate::library::messages::{DatasheetMsg, EditorMsg, PickedPdf};
use crate::menu_bar::MenuMessage;

const PDF: &[u8] = b"%PDF-1.7 the guarded datasheet";
const BESIDE_MPN: &str = "SAVED-BESIDE";

/// Turn autosave on, writing recovery copies under `dir`.
fn autosave_into(app: &mut Signex, dir: &Path) {
    app.document_state.autosave.set_dir(Some(dir.to_path_buf()));
    app.ui_state.autosave_enabled = true;
}

fn tick(app: &mut Signex) {
    let task = app.update(Message::Autosave(AutosaveMsg::Ticked));
    run_task(app, task);
}

/// A second run: a fresh app mounting the same library, row 0 opened, and
/// the recovery offer answered with Restore.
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
    assert!(
        app.document_state.autosave.current_offer().is_some(),
        "offered"
    );
    let task = app.update(Message::Autosave(AutosaveMsg::Recovery(
        RecoveryChoice::Restore,
    )));
    run_task(&mut app, task);
    (app, f.address(0))
}

/// Pin `PDF` as `name` on the row's primary document, staged, the way the
/// dialog's mode pick and its finished upload arrive. Picking it again on a
/// row that already pins it is how the user attaches it again.
fn attach(app: &mut Signex, address: &EditorAddress, name: &str) -> String {
    let task = app.update(editor_event(
        address,
        EditorMsg::Datasheet(DatasheetMsg::SetMode(0, DatasheetMode::PinnedPdf)),
    ));
    run_task(app, task);
    let picked_for = app.document_state.row_drafts[address].row.documents()[0].clone();
    let file = picked_file(PDF.to_vec(), name.into());
    let task = app.update(editor_event(
        address,
        EditorMsg::Datasheet(DatasheetMsg::UploadResult(Box::new(PickedPdf {
            index: 0,
            picked_for,
            file: Some(file),
        }))),
    ));
    run_task(app, task);
    datasheet_hash(PDF)
}

/// Run 1 stages `name` on row 0 and leaves only its recovery copy; run 2
/// restores it. The returned app is run 2's.
fn restored_pin(f: &mut Fixture, name: &str) -> (Signex, EditorAddress) {
    let recovery = f._dir.path().join("recovery");
    autosave_into(&mut f.app, &recovery);
    let address = open_from_browser(f, 0);
    attach(&mut f.app, &address, name);
    tick(&mut f.app);
    let (next, address) = restore_in_next_run(f, &recovery);
    assert!(
        next.document_state.row_drafts[&address]
            .staged_datasheets
            .is_empty(),
        "the recovery copy brings the pin back without its PDF"
    );
    (next, address)
}

fn save_in(app: &mut Signex, address: &EditorAddress) {
    let task = app.update(editor_event(address, EditorMsg::SaveDraft));
    run_task(app, task);
}

fn pinned_hash(datasheet: &DatasheetRef) -> Option<&str> {
    match datasheet {
        DatasheetRef::HashPinned { hash, .. } => Some(hash),
        DatasheetRef::Url { .. } => None,
    }
}

fn notice_detail(app: &Signex) -> String {
    app.document_view
        .error_notice
        .as_ref()
        .map(|notice| notice.detail.render_en_us())
        .unwrap_or_default()
}

/// Run 2 also opens row 1 and edits it, so a Save All has two rows.
fn edit_row_beside(app: &mut Signex, f: &Fixture) -> EditorAddress {
    let task = app.update(Message::Library(LibraryMessage::OpenComponentRow {
        library_path: f.file.clone(),
        table: TABLE.into(),
        row_id: f.rows[1],
    }));
    run_task(app, task);
    let beside = f.address(1);
    let task = app.update(editor_event(
        &beside,
        EditorMsg::SupplyPrimarySetMpn(BESIDE_MPN.into()),
    ));
    run_task(app, task);
    beside
}

/// A Save All (from the menu or the `save_all` command) refuses only the
/// restored row: the other row is saved, the restored draft keeps its pin
/// and stays dirty, and the Save All names the PDF.
fn assert_only_the_restored_row_was_refused(
    app: &Signex,
    f: &Fixture,
    restored: &EditorAddress,
    beside: &EditorAddress,
    advice: &str,
) {
    assert_eq!(
        stored_at(&f.file, TABLE, f.rows[1]).primary_mpn.mpn,
        BESIDE_MPN,
        "the other row is saved"
    );
    assert!(!app.document_state.row_drafts[beside].dirty);
    assert!(pinned_hash(&stored_at(&f.file, TABLE, f.rows[0]).datasheet).is_none());
    let draft = &app.document_state.row_drafts[restored];
    assert!(draft.dirty, "the restored edit is kept");
    assert_eq!(
        pinned_hash(&draft.row.datasheet),
        Some(&*datasheet_hash(PDF))
    );
    let detail = notice_detail(app);
    assert!(detail.contains(advice), "{detail}");
}

#[test]
fn a_restored_row_saves_once_its_pdf_is_attached_again() {
    let mut f = fixture();
    let (mut next, address) = restored_pin(&mut f, "attach-again.pdf");
    save_in(&mut next, &address);
    assert!(next.document_state.row_drafts[&address].dirty, "refused");
    next.document_view.error_notice = None;

    let hash = attach(&mut next, &address, "attach-again.pdf");
    save_in(&mut next, &address);

    assert!(
        next.document_view.error_notice.is_none(),
        "{}",
        notice_detail(&next)
    );
    let stored = stored_at(&f.file, TABLE, f.rows[0]);
    assert_eq!(pinned_hash(&stored.datasheet), Some(hash.as_str()));
    assert!(datasheet_asset_path(&f.file, &hash).unwrap().is_file());
    assert!(!next.document_state.row_drafts[&address].dirty);
}

#[test]
fn a_restored_row_whose_pdf_the_library_already_holds_saves() {
    let mut f = fixture();
    let (mut next, address) = restored_pin(&mut f, "already-held.pdf");
    // Another row saved the same PDF meanwhile: the store is
    // content-addressed, so the restored pin resolves.
    let hash = signex_library::store_datasheet(&f.file, PDF).unwrap();

    save_in(&mut next, &address);

    assert!(
        next.document_view.error_notice.is_none(),
        "{}",
        notice_detail(&next)
    );
    let stored = stored_at(&f.file, TABLE, f.rows[0]);
    assert_eq!(pinned_hash(&stored.datasheet), Some(hash.as_str()));
    assert!(!next.document_state.row_drafts[&address].dirty);
}

#[test]
fn a_staged_pdf_still_saves_with_its_row() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    let hash = attach(&mut f.app, &address, "staged.pdf");

    save(&mut f, &address);

    assert!(
        f.app.document_view.error_notice.is_none(),
        "{}",
        notice_detail(&f.app)
    );
    let stored = stored_at(&f.file, TABLE, f.rows[0]);
    assert_eq!(pinned_hash(&stored.datasheet), Some(hash.as_str()));
    assert!(datasheet_asset_path(&f.file, &hash).unwrap().is_file());
    assert!(!f.app.document_state.row_drafts[&address].dirty);
}

#[test]
fn save_all_refuses_only_the_row_whose_pdf_is_missing() {
    let mut f = fixture();
    let (mut next, restored) = restored_pin(&mut f, "save-all-guard.pdf");
    let beside = edit_row_beside(&mut next, &f);

    let task = next.update(Message::Menu(MenuMessage::SaveAll));
    run_task(&mut next, task);

    assert_only_the_restored_row_was_refused(
        &next,
        &f,
        &restored,
        &beside,
        "save-all-guard.pdf again or clear its pin",
    );
}

#[test]
fn the_save_all_command_refuses_the_row_the_same_way() {
    let mut f = fixture();
    let (mut next, restored) = restored_pin(&mut f, "command-guard.pdf");
    let beside = edit_row_beside(&mut next, &f);

    let task = next.update(Message::Menu(MenuMessage::command("save_all")));
    run_task(&mut next, task);

    assert_only_the_restored_row_was_refused(
        &next,
        &f,
        &restored,
        &beside,
        "command-guard.pdf again or clear its pin",
    );
}

#[test]
fn a_stored_row_already_pinning_a_missing_pdf_saves_with_a_warning() {
    // A stored row already pinning a PDF the library lacks (written before
    // the guard) still saves: the pin is not new, so only a Messages warning
    // names the missing PDF, as the SPICE model guard lets an unchanged
    // model ref through.
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    let library_id = f.library_id;
    let mut dangling = stored_at(&f.file, TABLE, f.rows[0]);
    dangling.datasheet = DatasheetRef::hash_pinned(datasheet_hash(PDF), "stored-guard.pdf");
    f.app
        .library
        .set
        .get(library_id)
        .unwrap()
        .update_row(TABLE, dangling, "pin without its file")
        .unwrap();
    let warning = "stored-guard.pdf again or clear its pin: the row was saved";
    let logged = crate::diagnostics::logged_count(warning);
    // The editor reads the stored row again, pin included.
    let task = f.app.reload_editor_from_server(&address, false);
    crate::app::path_ops::settle_task(&mut f.app, task);
    assert!(pinned_hash(&f.app.document_state.row_drafts[&address].row.datasheet).is_some());
    edit(
        &mut f,
        &address,
        EditorMsg::SupplyPrimarySetMpn(BESIDE_MPN.into()),
    );

    save(&mut f, &address);

    assert!(
        f.app.document_view.error_notice.is_none(),
        "{}",
        notice_detail(&f.app)
    );
    assert!(crate::diagnostics::logged_count(warning) > logged);
    let stored = stored_at(&f.file, TABLE, f.rows[0]);
    assert_eq!(stored.primary_mpn.mpn, BESIDE_MPN);
    assert_eq!(
        pinned_hash(&stored.datasheet),
        Some(&*datasheet_hash(PDF)),
        "the pin is kept as it was"
    );
    assert!(!f.app.document_state.row_drafts[&address].dirty);
}

#[test]
fn a_changed_pin_to_a_missing_pdf_is_refused() {
    // A row whose stored pin is held, edited to pin another PDF the library
    // lacks (as a restored copy can), is refused: the pin changed.
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    attach(&mut f.app, &address, "held.pdf");
    save(&mut f, &address);
    assert!(!f.app.document_state.row_drafts[&address].dirty);
    let other = datasheet_hash(b"%PDF-1.7 another datasheet");
    let state = f.app.row_editor_mut(&address).unwrap();
    state.draft.row.datasheet = DatasheetRef::hash_pinned(other, "changed.pdf");
    state.draft.dirty = true;

    save(&mut f, &address);

    let detail = notice_detail(&f.app);
    assert!(
        detail.contains("changed.pdf again or clear its pin, then save"),
        "{detail}"
    );
    assert_eq!(
        pinned_hash(&stored_at(&f.file, TABLE, f.rows[0]).datasheet),
        Some(&*datasheet_hash(PDF)),
        "the stored pin is unchanged"
    );
    assert!(f.app.document_state.row_drafts[&address].dirty);
}
