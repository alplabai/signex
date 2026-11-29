//! #2326 slice 4a (R0): a row draft across the events that change where it
//! lives or bring it back (library rename, table rename, autosave restore),
//! pinned before the draft moves into the core. `_today` tests pin
//! behaviour believed wrong; their comments name the issue: #3260 (table
//! rename), #3262 (autosave restore of a staged-PDF pin). #3261 (a library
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

#[test]
fn a_table_rename_leaves_an_edited_draft_on_the_old_table_name_today() {
    // #3260: `table_renamed` re-keys the browser only. The draft stays
    // keyed under the old table name (its key is its identity, #2326 slice
    // 4a D2), though the message doc says "swaps every in-memory reference
    // to the table".
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &address);

    rename_table(&mut f, "Q");

    let renamed = EditorAddress::new(f.file.clone(), "Q".into(), f.rows[0]);
    assert!(!f.app.document_state.row_drafts.contains_key(&renamed));
    assert!(
        f.app.document_state.row_drafts.contains_key(&address),
        "keyed under the old table"
    );
    assert_eq!(seen(&mut f.app, &address), EDITED);
    assert_eq!(seen(&mut f.app, &renamed), GONE_HERE);
}

#[test]
fn saving_a_draft_after_its_table_was_renamed_is_refused_and_keeps_the_edit_today() {
    // #3260 (same root as above): the save targets the old table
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
    let logged = crate::diagnostics::logged_count(advice);
    let task = next.update(editor_event(&address, EditorMsg::SaveDraft));
    run_task(&mut next, task);

    let notice = next
        .document_view
        .error_notice
        .as_ref()
        .expect("the refused save raises the Save Failed card");
    let detail = signex_i18n::RenderTranslatable::render_en_us(&notice.detail);
    assert!(detail.contains(advice), "{detail}");
    assert!(
        crate::diagnostics::logged_count(advice) > logged,
        "Messages names the PDF"
    );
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
