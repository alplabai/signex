//! #2326 slice 4a (R0): a row draft across the events that change where it
//! lives or bring it back (library rename, table rename, autosave restore),
//! pinned before the draft moves into the core. A restored row whose
//! staged-PDF pin the library does not hold is refused on Save and stays
//! dirty (#3262). A table rename (#3260) moves
//! every open row of the table, and its recovery copy, to the new name,
//! and is refused while a row of the library is being saved. #3261 (a library
//! rename during a Save All PDF store) did not reproduce through the rename
//! gate, which refuses until the store's report is handled; the gate test
//! below pins that.

use signex_types::project::{LibraryEntry, ProjectData, write_project};

use super::row_draft_lifecycle_tests::{
    CLEAN, EDITED, GONE, Seen, edit_mpn, editor_event, open_from_browser, save, save_all, seen,
    send, stored_at,
};
use super::*;
use crate::app::dispatch::library::LIBRARY_BACKGROUND_WRITE_REFUSAL;
use crate::app::dispatch::library::datasheet_save::picked_file;
use crate::app::state::LoadedProject;
use crate::app::{FileMsg, RenameDialogState, RenameMsg, TabKind};
use crate::autosave::{AutosaveMsg, RecoveryChoice};
use crate::library::editor::datasheet_picker::DatasheetMode;
use crate::library::messages::{DatasheetMsg, EditorMsg, PickedPdf};
use crate::menu_bar::MenuMessage;
use crate::test_scope::OwnLines;

const PDF: &[u8] = b"%PDF-1.7 the datasheet";
const EDITED_MPN: &str = "EDITED-MPN";
const NEW_NAME: &str = "Moved.snxlib";
/// The rename refusal while a library write is queued (`library_rename_refusal`).
const PENDING_WRITE_REFUSAL: &str =
    "A library edit is still being written; rename the library once it has finished.";

/// Pin `PDF` on the row's primary document, staged, the way the dialog's
/// mode pick and its finished upload arrive.
fn pick(app: &mut Signex, address: &EditorAddress) -> String {
    let task = app.update(editor_event(
        address,
        EditorMsg::Datasheet(DatasheetMsg::SetMode(0, DatasheetMode::PinnedPdf)),
    ));
    run_task(app, task);
    let picked_for = app.document_state.row_drafts[address].row.documents()[0].clone();
    let file = picked_file(PDF.to_vec(), "ds.pdf".into());
    let task = app.update(editor_event(
        address,
        EditorMsg::Datasheet(DatasheetMsg::UploadResult(Box::new(PickedPdf {
            index: 0,
            picked_for,
            file: Some(file),
        }))),
    ));
    run_task(app, task);
    signex_library::datasheet_hash(PDF)
}

/// List `f`'s library as a project-local entry of a saved project, so the
/// project tree can rename it.
fn list_in_project(f: &mut Fixture) {
    let dir = f
        .file
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .to_path_buf();
    let prj = dir.join("proj.snxprj");
    let mut data: ProjectData = serde_json::from_value(serde_json::json!({
        "name": "proj",
        "dir": dir.to_string_lossy(),
        "schematic_root": null,
        "pcb_file": null,
    }))
    .unwrap();
    let entry: LibraryEntry = serde_json::from_value(serde_json::json!({
        "path": "Lib/Lib.snxlib",
        "kind": "project_local",
    }))
    .unwrap();
    data.libraries = vec![entry];
    write_project(&prj, &data).unwrap();
    let id = f.app.document_state.mint_project_id();
    f.app.document_state.projects.push(LoadedProject {
        id,
        path: prj,
        data,
        pending_libraries: Default::default(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
}

/// Press Rename in the project tree's rename dialog for `f`'s library; the
/// worker task is returned unrun.
fn submit_rename(f: &mut Fixture) -> Task<Message> {
    f.app.ui_state.rename_dialog = Some(Box::new(RenameDialogState {
        project_id: None,
        target_path: f.file.clone(),
        tree_path: vec![0, 0],
        buffer: NEW_NAME.into(),
        error: None,
        is_project_rename: false,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }));
    f.app.update(Message::Rename(RenameMsg::Submit))
}

fn rename_refusal(f: &Fixture) -> Option<String> {
    f.app
        .ui_state
        .rename_dialog
        .as_ref()
        .and_then(|dialog| dialog.error.clone())
}

/// Rename the library through the project tree, worker and completion
/// included (`apply_library_rename`).
fn relocate(f: &mut Fixture) -> PathBuf {
    list_in_project(f);
    crate::test_adapter::saves_to_disk(&mut f.app);
    let task = submit_rename(f);
    run_task(&mut f.app, task);
    assert!(
        f.app.ui_state.rename_dialog.is_none(),
        "{:?}",
        rename_refusal(f)
    );
    let new = f.file.with_file_name(NEW_NAME);
    assert!(f.app.library.library_at(&new).is_some(), "renamed");
    new
}

/// The row tab of `address`, and the library path its kind names.
fn row_tab_library(app: &Signex, address: &EditorAddress) -> Option<PathBuf> {
    let path = address.synthetic_tab_path();
    app.document_state
        .tabs
        .iter()
        .find(|tab| tab.path == path)
        .and_then(|tab| match &tab.kind {
            TabKind::ComponentEditor(editor) => Some(editor.library_path.clone()),
            _ => None,
        })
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

// ── Library rename (rename_library.rs → library/state/relocate.rs) ─────

/// An edited row 0, its library renamed through the project tree.
fn edited_then_renamed() -> (Fixture, EditorAddress, PathBuf) {
    let mut f = fixture();
    let old = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &old);
    let new = relocate(&mut f);
    let address = moved(&f, &new, 0);
    assert_eq!(seen(&mut f.app, &old), GONE_HERE);
    (f, address, new)
}

#[test]
fn a_library_rename_moves_the_draft_and_its_tab_to_the_new_path() {
    let (mut f, address, new) = edited_then_renamed();

    // The draft's identity is its key (#2326 slice 4a D2): it is keyed at
    // the new path.
    assert!(
        f.app.document_state.row_drafts.contains_key(&address),
        "keyed at the new path"
    );
    assert_eq!(row_tab_library(&f.app, &address), Some(new));
    assert_eq!(seen(&mut f.app, &address), EDITED);
}

#[test]
fn after_a_library_rename_save_from_the_row_tab_lands_in_the_renamed_file() {
    let (mut f, address, new) = edited_then_renamed();
    let active = &f.app.document_state.tabs[f.app.document_state.active_tab];
    assert_eq!(active.path, address.synthetic_tab_path(), "row tab active");
    let TabKind::ComponentEditor(tab) = active.kind.clone() else {
        panic!("not a row tab");
    };
    // File ▸ Save writes no row (save_routing.rs pins `Kind::Row → []`); the
    // row tab's own Save button does, addressed from the tab.
    let task = f.app.update(Message::File(FileMsg::Save));
    run_task(&mut f.app, task);
    assert_ne!(
        stored_at(&new, TABLE, f.rows[0]).primary_mpn.mpn,
        EDITED_MPN
    );

    let from_tab = EditorAddress::new(tab.library_path, tab.table, tab.row_id);
    let task = f.app.update(editor_event(&from_tab, EditorMsg::SaveDraft));
    run_task(&mut f.app, task);

    assert_eq!(
        stored_at(&new, TABLE, f.rows[0]).primary_mpn.mpn,
        EDITED_MPN
    );
    assert!(!f.file.exists(), "nothing written at the old path");
    assert!(!seen(&mut f.app, &address).dirty);
}

#[test]
fn after_a_library_rename_save_all_lands_in_the_renamed_file() {
    let (mut f, address, new) = edited_then_renamed();

    save_all(&mut f);

    assert_eq!(
        stored_at(&new, TABLE, f.rows[0]).primary_mpn.mpn,
        EDITED_MPN
    );
    assert!(!f.file.exists(), "nothing written at the old path");
    assert!(!seen(&mut f.app, &address).dirty);
}

#[test]
fn the_rename_gate_refuses_while_a_save_all_row_write_or_its_pdf_store_runs() {
    let mut f = fixture();
    list_in_project(&mut f);
    let plain = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &plain);
    let plain_batch = f.app.update(Message::Menu(MenuMessage::SaveAll));
    drop(submit_rename(&mut f));
    // The `writes.pending` check of `library_rename_refusal`.
    assert_eq!(
        rename_refusal(&f).as_deref(),
        Some(PENDING_WRITE_REFUSAL),
        "refused while the row writes"
    );
    run_task(&mut f.app, plain_batch);

    let staged = open_from_browser(&mut f, 1);
    pick(&mut f.app, &staged);
    let store = f.app.update(Message::Menu(MenuMessage::SaveAll));
    assert_eq!(batch_rows(&f.app), vec![staged.clone()]);
    drop(submit_rename(&mut f));

    // `library_background_write_running`: the library is saving.
    assert_eq!(
        rename_refusal(&f).as_deref(),
        Some(LIBRARY_BACKGROUND_WRITE_REFUSAL),
        "refused while the PDFs are stored"
    );
    assert!(f.app.document_state.pending_path_ops.is_empty());

    // The store's worker is done, its report not handled yet: the library
    // still counts as saving (`document_saves` is released by the report),
    // so the gate still refuses. The report then starts the row write.
    let reports = outputs(store);
    drop(submit_rename(&mut f));
    assert_eq!(
        rename_refusal(&f).as_deref(),
        Some(LIBRARY_BACKGROUND_WRITE_REFUSAL),
        "refused until the store's report is handled"
    );
    for report in reports {
        let task = f.app.update(report);
        run_task(&mut f.app, task);
    }
    assert!(f.app.library.batch_rows_in_flight.is_empty());
    assert!(!seen(&mut f.app, &staged).dirty, "the row was saved");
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

/// The new table name the table rename tests use.
const RENAMED_TABLE: &str = "Q";

/// Row `row` of `f`'s library, addressed under the renamed table.
fn retabled(f: &Fixture, row: usize) -> EditorAddress {
    EditorAddress::new(f.file.clone(), RENAMED_TABLE.into(), f.rows[row])
}

/// The address the row tab of `address` carries in its kind.
fn row_tab_address(app: &Signex, address: &EditorAddress) -> Option<EditorAddress> {
    let path = address.synthetic_tab_path();
    app.document_state
        .tabs
        .iter()
        .find(|tab| tab.path == path)
        .and_then(|tab| match &tab.kind {
            TabKind::ComponentEditor(editor) => Some(EditorAddress::new(
                editor.library_path.clone(),
                editor.table.clone(),
                editor.row_id,
            )),
            _ => None,
        })
}

/// An edited row 0, its table renamed through the browser.
fn edited_then_retabled() -> (Fixture, EditorAddress) {
    let mut f = fixture();
    let old = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &old);
    rename_table(&mut f, RENAMED_TABLE);
    let address = retabled(&f, 0);
    assert_eq!(seen(&mut f.app, &old), GONE_HERE);
    (f, address)
}

#[test]
fn a_table_rename_moves_an_edited_draft_and_its_tab_to_the_new_table_name() {
    // #3260: the draft's key is its identity (#2326 slice 4a D2), so it
    // moves to the new table name, still dirty, and nothing is left under
    // the old one.
    let (mut f, address) = edited_then_retabled();

    assert!(
        f.app.document_state.row_drafts.contains_key(&address),
        "keyed under the new table"
    );
    assert_eq!(row_tab_address(&f.app, &address), Some(address.clone()));
    assert_eq!(seen(&mut f.app, &address), EDITED);
}

/// The tab is titled by its part. Were it still at the old path when the rest
/// is re-keyed, it would be titled by the file stem of its new path.
#[test]
fn a_row_tab_keeps_its_title_when_its_table_is_renamed() {
    let titles = |app: &Signex| -> Vec<String> {
        let tabs = app.document_state.tabs.iter();
        tabs.filter(|tab| matches!(tab.kind, TabKind::ComponentEditor(_)))
            .map(|tab| tab.title.clone())
            .collect()
    };
    let mut f = fixture();
    let old = open_from_browser(&mut f, 0);
    let part = f.app.document_state.row_drafts[&old]
        .row
        .internal_pn
        .to_string();
    assert_eq!(titles(&f.app), std::slice::from_ref(&part));

    rename_table(&mut f, RENAMED_TABLE);

    let address = retabled(&f, 0);
    assert_eq!(row_tab_address(&f.app, &address), Some(address));
    assert_eq!(titles(&f.app), std::slice::from_ref(&part));
}

#[test]
fn saving_a_draft_after_its_table_was_renamed_lands_in_the_renamed_table() {
    // #3260: the save names the new table, so the edit is stored there and
    // the draft is clean.
    let (mut f, address) = edited_then_retabled();

    save(&mut f, &address);

    assert!(f.app.document_view.error_notice.is_none(), "no Save Failed");
    assert_eq!(
        stored_at(&f.file, RENAMED_TABLE, f.rows[0]).primary_mpn.mpn,
        EDITED_MPN
    );
    assert!(!seen(&mut f.app, &address).dirty);
}

#[test]
fn after_a_table_rename_save_from_the_row_tab_lands_in_the_renamed_table_on_disk() {
    let (mut f, address) = edited_then_retabled();
    // The row tab's own Save button, addressed from the tab.
    let from_tab = row_tab_address(&f.app, &address).expect("the row tab moved");
    let task = f.app.update(editor_event(&from_tab, EditorMsg::SaveDraft));
    run_task(&mut f.app, task);

    // Read back from the library file, not from the cache.
    assert_eq!(
        stored_at(&f.file, RENAMED_TABLE, f.rows[0]).primary_mpn.mpn,
        EDITED_MPN
    );
    assert_ne!(
        stored_at(&f.file, RENAMED_TABLE, f.rows[1]).primary_mpn.mpn,
        EDITED_MPN,
        "only the edited row changed"
    );
    assert!(!seen(&mut f.app, &address).dirty);
}

#[test]
fn after_a_table_rename_save_all_lands_in_the_renamed_table() {
    let (mut f, address) = edited_then_retabled();

    save_all(&mut f);

    assert_eq!(
        stored_at(&f.file, RENAMED_TABLE, f.rows[0]).primary_mpn.mpn,
        EDITED_MPN
    );
    assert!(!seen(&mut f.app, &address).dirty);
}

#[test]
fn an_open_draft_with_no_edit_also_follows_a_table_rename() {
    let mut f = fixture();
    let old = open_from_browser(&mut f, 0);

    rename_table(&mut f, RENAMED_TABLE);

    let address = retabled(&f, 0);
    assert!(f.app.document_state.row_drafts.contains_key(&address));
    assert!(!f.app.document_state.row_drafts.contains_key(&old));
    assert_eq!(row_tab_address(&f.app, &address), Some(address.clone()));
    assert_eq!(seen(&mut f.app, &address), CLEAN);
    // An edit made after the rename saves into the renamed table.
    edit_mpn(&mut f, &address);
    save(&mut f, &address);
    assert_eq!(
        stored_at(&f.file, RENAMED_TABLE, f.rows[0]).primary_mpn.mpn,
        EDITED_MPN
    );
}

#[test]
fn a_table_rename_is_refused_while_a_row_of_its_library_is_being_saved() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &address);
    // Save pressed; the row write has not run yet.
    let saving = f.app.update(editor_event(&address, EditorMsg::SaveDraft));
    let caught = OwnLines::begin();

    rename_table(&mut f, RENAMED_TABLE);

    // The rename UI names the reason, and so does Messages.
    let refusal = f
        .browser()
        .rename_error
        .clone()
        .expect("the rename field shows why");
    assert!(refusal.contains("still being saved"), "{refusal}");
    assert!(caught.said(&refusal), "Messages names the reason");
    assert!(f.browser().renaming_table.is_some(), "the field stays open");
    assert!(!f.browser().rename_saving);
    assert!(f.app.document_state.row_drafts.contains_key(&address));

    // The save lands in the table as it was named.
    run_task(&mut f.app, saving);
    assert_eq!(
        stored_at(&f.file, TABLE, f.rows[0]).primary_mpn.mpn,
        EDITED_MPN
    );
    assert!(!seen(&mut f.app, &address).dirty);

    // Once the save has finished, the same rename goes through.
    rename_table(&mut f, RENAMED_TABLE);
    assert!(
        f.app
            .document_state
            .row_drafts
            .contains_key(&retabled(&f, 0))
    );
}

#[test]
fn a_row_save_while_its_table_is_being_renamed_is_refused_and_keeps_the_edit() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &address);
    f.browser().renaming_table = Some((TABLE.into(), RENAMED_TABLE.into()));
    // The rename is written; its result has not landed yet.
    let renaming = f.app.update(Message::Library(
        LibraryMessage::BrowserConfirmRenameTable {
            library_path: f.file.clone(),
        },
    ));

    save(&mut f, &address);

    let notice = f.app.document_view.error_notice.clone().expect("a card");
    let detail = signex_i18n::RenderTranslatable::render_en_us(&notice.detail);
    assert!(detail.contains("is being renamed"), "{}", detail);
    let draft = &f.app.document_state.row_drafts[&address];
    assert!(
        draft.dirty && draft.saving_row.is_none(),
        "the edit is kept"
    );

    // The rename lands and the draft follows it; its save then goes through.
    run_task(&mut f.app, renaming);
    let renamed = retabled(&f, 0);
    assert_eq!(seen(&mut f.app, &renamed), EDITED);
    save(&mut f, &renamed);
    assert_eq!(
        stored_at(&f.file, RENAMED_TABLE, f.rows[0]).primary_mpn.mpn,
        EDITED_MPN
    );
}

/// #3351: a bind names its table and settles the draft by its address, so
/// one started under a rename in flight is refused up front, not left
/// holding `binding_primitive` for a result that finds no draft.
#[test]
fn a_primitive_bind_while_its_table_is_being_renamed_is_refused_and_the_draft_still_saves() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &address);
    f.browser().renaming_table = Some((TABLE.into(), RENAMED_TABLE.into()));
    let renaming = f.app.update(Message::Library(
        LibraryMessage::BrowserConfirmRenameTable {
            library_path: f.file.clone(),
        },
    ));
    let caught = OwnLines::begin();
    let footprint_before = f.app.document_state.row_drafts[&address].row.footprint_ref;

    let bind = f.app.apply_primitive_pick_to_preview(
        address.clone(),
        signex_library::PrimitiveKind::Footprint,
        signex_library::PrimitiveRef::new(uuid::Uuid::now_v7(), uuid::Uuid::now_v7()),
    );
    run_task(&mut f.app, bind);

    let draft = &f.app.document_state.row_drafts[&address];
    assert!(!draft.binding_primitive, "no bind was started");
    assert_eq!(
        draft.row.footprint_ref, footprint_before,
        "nothing was bound"
    );
    assert!(draft.dirty, "the edit is kept");
    let said: Vec<String> = caught
        .messages()
        .into_iter()
        .filter(|m| m.contains("is being renamed"))
        .collect();
    assert!(
        said.iter().any(|m| m.contains("nothing was bound")),
        "Messages says why, in the bind's own words: {said:?}"
    );
    assert!(
        !said.iter().any(|m| m.contains("was not saved")),
        "a bind is not a save: {said:?}"
    );

    // The rename lands, the draft follows it, and its save goes through.
    run_task(&mut f.app, renaming);
    let renamed = retabled(&f, 0);
    assert!(!f.app.document_state.row_drafts[&renamed].binding_primitive);
    save(&mut f, &renamed);
    assert_eq!(
        stored_at(&f.file, RENAMED_TABLE, f.rows[0]).primary_mpn.mpn,
        EDITED_MPN
    );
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
    restore_in_next_run_from(f, recovery, TABLE)
}

/// [`restore_in_next_run`] with row 0 opened from `table`.
fn restore_in_next_run_from(f: &Fixture, recovery: &Path, table: &str) -> (Signex, EditorAddress) {
    let (mut app, _boot) = Signex::new();
    autosave_into(&mut app, recovery);
    app.library.open_library(f.file.clone()).expect("mount");
    let task = app.update(Message::Library(LibraryMessage::OpenComponentRow {
        library_path: f.file.clone(),
        table: table.into(),
        row_id: f.rows[0],
    }));
    run_task(&mut app, task);
    let address = EditorAddress::new(f.file.clone(), table.into(), f.rows[0]);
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
        next.document_state.row_drafts[&address].row.primary_mpn.mpn,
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
fn a_table_rename_moves_an_open_rows_recovery_copy_to_the_new_table_name() {
    // #3260 with the row part of #2970: the copy is keyed by the row's tab
    // path, which names the table; it moves with the rename, so a crash
    // after it still offers the edit.
    let mut f = fixture();
    let recovery = f._dir.path().join("recovery");
    autosave_into(&mut f.app, &recovery);
    let old = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &old);
    tick(&mut f.app);

    rename_table(&mut f, RENAMED_TABLE);

    // The next run opens the row from the renamed table and is offered the
    // copy.
    let (mut next, address) = restore_in_next_run_from(&f, &recovery, RENAMED_TABLE);
    assert_eq!(address, retabled(&f, 0));
    assert_eq!(
        next.document_state.row_drafts[&address].row.primary_mpn.mpn,
        EDITED_MPN
    );
    assert_eq!(seen(&mut next, &address), EDITED);
    let task = next.update(editor_event(&address, EditorMsg::SaveDraft));
    run_task(&mut next, task);
    assert_eq!(
        stored_at(&f.file, RENAMED_TABLE, f.rows[0]).primary_mpn.mpn,
        EDITED_MPN
    );
}

#[test]
fn a_restored_row_pinning_a_staged_pdf_is_refused_and_stays_dirty() {
    // #3262, data loss: the recovery copy keeps the row's hash pin but
    // not the staged PDF bytes (autosave_row.rs). After Restore nothing is
    // staged, and the row write refuses the pin (`writes/datasheet_pin.rs`):
    // the draft keeps its pin and stays unsaved, and the refusal names the
    // PDF and the fix. Clearing the pin then saves.
    let mut f = fixture();
    let recovery = f._dir.path().join("recovery");
    autosave_into(&mut f.app, &recovery);
    let address = open_from_browser(&mut f, 0);
    let hash = pick(&mut f.app, &address);
    tick(&mut f.app);

    let (mut next, address) = restore_in_next_run(&f, &recovery);
    assert!(
        next.document_state.row_drafts[&address]
            .staged_datasheets
            .is_empty()
    );
    let advice = "ds.pdf again or clear its pin";
    let caught = OwnLines::begin();
    let task = next.update(editor_event(&address, EditorMsg::SaveDraft));
    run_task(&mut next, task);

    let notice = next
        .document_view
        .error_notice
        .as_ref()
        .expect("the refused save raises the Save Failed card");
    let detail = signex_i18n::RenderTranslatable::render_en_us(&notice.detail);
    assert!(detail.contains(advice), "{detail}");
    assert!(caught.count(advice) > 0, "Messages names the PDF");
    let stored = stored_at(&f.file, TABLE, f.rows[0]);
    assert!(
        !matches!(
            stored.datasheet,
            signex_library::DatasheetRef::HashPinned { .. }
        ),
        "no pin without its PDF was written"
    );
    assert_eq!(
        next.document_state.row_drafts[&address].row.datasheet,
        signex_library::DatasheetRef::hash_pinned(hash, "ds.pdf"),
        "the draft keeps its pin"
    );
    assert_eq!(seen(&mut next, &address), EDITED);

    let task = next.update(editor_event(
        &address,
        EditorMsg::Datasheet(DatasheetMsg::SetMode(0, DatasheetMode::Url)),
    ));
    run_task(&mut next, task);
    let task = next.update(editor_event(&address, EditorMsg::SaveDraft));
    run_task(&mut next, task);

    assert!(!matches!(
        stored_at(&f.file, TABLE, f.rows[0]).datasheet,
        signex_library::DatasheetRef::HashPinned { .. }
    ));
    assert_eq!(
        seen(&mut next, &address),
        Seen {
            can_undo: true,
            ..CLEAN
        }
    );
}
