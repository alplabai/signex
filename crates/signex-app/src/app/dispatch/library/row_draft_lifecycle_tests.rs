//! #2326 slice 4a (R0): what a Component row draft looks like to every
//! reader through each lifecycle event, pinned before the draft is split and
//! moved into the core. The readers: `Signex::document(DocumentKey::Row)`
//! (`is_dirty`, `has_unsaved_input`), the quit prompt's row list, Save All
//! enablement and Undo; plus where a save lands. A test named `_today` pins
//! behaviour believed wrong; its comment names the issue (#3262 autosave
//! restore of a staged-PDF pin, in `row_draft_rekey_tests` with the table
//! rename of #3260 and what was found for #3261).
//!
//! Not pinned here: SPICE model edits are never written, so a saved row's
//! `sim_ref` names a model that does not exist (#3259). A test would pin
//! the loss itself; it waits for the fix.

use signex_library::{ComponentRow, LifecycleState, ParamValue};

use super::*;
use crate::app::document::{Document, DocumentKey, UndoTarget};
use crate::library::messages::{CloseLibraryChoice, EditorMsg};
use crate::menu_bar::MenuMessage;
use crate::test_scope::OwnLines;

/// The numeric parameter the typed-text tests type into.
pub(super) const PARAM: &str = "tcr";
/// Text that parses: committed by a save.
pub(super) const VALID: &str = "2.5";
/// Text that does not parse: a save refuses and keeps it.
pub(super) const TYPO: &str = "1.2.3";
const EDITED_MPN: &str = "EDITED-MPN";

/// What the readers say about one row draft.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Seen {
    pub open: bool,
    pub dirty: bool,
    pub unsaved_input: bool,
    pub quit_listed: bool,
    pub save_all: bool,
    pub can_undo: bool,
}

/// A clean draft that was just opened.
pub(super) const CLEAN: Seen = Seen {
    open: true,
    dirty: false,
    unsaved_input: false,
    quit_listed: false,
    save_all: false,
    can_undo: false,
};

/// A draft holding an applied edit.
pub(super) const EDITED: Seen = Seen {
    open: true,
    dirty: true,
    unsaved_input: true,
    quit_listed: true,
    save_all: true,
    can_undo: true,
};

/// No draft at all for the address.
pub(super) const GONE: Seen = Seen {
    open: false,
    dirty: false,
    unsaved_input: false,
    quit_listed: false,
    save_all: false,
    can_undo: false,
};

pub(super) fn seen(app: &mut Signex, address: &EditorAddress) -> Seen {
    let key = DocumentKey::Row(address.clone());
    let (open, dirty, unsaved_input) = match app.document(&key) {
        Some(doc) => (true, doc.is_dirty(), doc.has_unsaved_input()),
        None => (false, false, false),
    };
    let can_undo = app.undo_availability(&UndoTarget::Document(key)).0;
    let save_all = app.command_context(None).has_dirty_documents;
    let quit_listed = quit_rows(app).contains(address);
    Seen {
        open,
        dirty,
        unsaved_input,
        quit_listed,
        save_all,
        can_undo,
    }
}

/// The rows the quit prompt lists, read from the prompt a quit request
/// raises; the prompt is closed again.
pub(super) fn quit_rows(app: &mut Signex) -> Vec<EditorAddress> {
    if app.unsaved_set().is_empty() {
        return Vec::new();
    }
    drop(app.handle_app_quit_requested());
    app.ui_state
        .app_quit_confirm
        .take()
        .map(|confirm| confirm.dirty_rows)
        .unwrap_or_default()
}

pub(super) fn send(f: &mut Fixture, msg: LibraryMessage) {
    let task = f.app.update(Message::Library(msg));
    run_task(&mut f.app, task);
}

pub(super) fn close_library(f: &mut Fixture) {
    let file = f.file.clone();
    send(f, LibraryMessage::CloseLibrary(file));
}

pub(super) fn editor_event(address: &EditorAddress, msg: EditorMsg) -> Message {
    Message::Library(LibraryMessage::EditorEvent {
        library_path: address.library_path.clone(),
        table: address.table.clone(),
        row_id: address.row_id,
        msg,
    })
}

pub(super) fn edit(f: &mut Fixture, address: &EditorAddress, msg: EditorMsg) {
    let task = f.app.update(editor_event(address, msg));
    run_task(&mut f.app, task);
}

/// Open row `row` the way a double click in the browser does: a tab and a
/// draft read from the library.
pub(super) fn open_from_browser(f: &mut Fixture, row: usize) -> EditorAddress {
    send(
        f,
        LibraryMessage::OpenComponentRow {
            library_path: f.file.clone(),
            table: TABLE.into(),
            row_id: f.rows[row],
        },
    );
    let address = f.address(row);
    assert!(
        f.app.document_state.row_drafts.contains_key(&address),
        "draft open"
    );
    address
}

pub(super) fn save(f: &mut Fixture, address: &EditorAddress) {
    edit(f, address, EditorMsg::SaveDraft);
}

pub(super) fn save_all(f: &mut Fixture) {
    let task = f.app.update(Message::Menu(MenuMessage::SaveAll));
    run_task(&mut f.app, task);
}

/// The row as the library file at `file` stores it.
pub(super) fn stored_at(file: &Path, table: &str, row: RowId) -> ComponentRow {
    LocalGitAdapter::open(file)
        .expect("open library")
        .read_row(table, row)
        .expect("row stored")
}

/// Give row `row` a stored numeric parameter, in the library and its cache.
pub(super) fn seed_number_param(f: &mut Fixture, row: usize) {
    let adapter = f.app.library.stored(f.library_id).expect("mounted");
    let mut stored = adapter.read_row(TABLE, f.rows[row]).unwrap();
    stored
        .parameters
        .insert(PARAM.into(), ParamValue::Number(1.0));
    adapter.update_row(TABLE, stored, "seed param").unwrap();
    let table = adapter.read_table(TABLE).unwrap();
    f.app.library.open_libraries[0]
        .tables
        .insert(TABLE.into(), table);
}

pub(super) fn type_param(f: &mut Fixture, address: &EditorAddress, text: &str) {
    edit(
        f,
        address,
        EditorMsg::ParamSetNumberBuf {
            name: PARAM.into(),
            buf: text.into(),
        },
    );
}

pub(super) fn typed(app: &Signex, address: &EditorAddress) -> Option<String> {
    app.row_editor(address)
        .and_then(|editor| editor.gui.params_edit_buf.get(PARAM).cloned())
}

pub(super) fn stored_param(file: &Path, row: RowId) -> Option<ParamValue> {
    stored_at(file, TABLE, row).parameters.get(PARAM).cloned()
}

pub(super) fn edit_mpn(f: &mut Fixture, address: &EditorAddress) {
    edit(
        f,
        address,
        EditorMsg::SupplyPrimarySetMpn(EDITED_MPN.into()),
    );
}

fn tab_open(app: &Signex, address: &EditorAddress) -> bool {
    let path = address.synthetic_tab_path();
    app.document_state.tabs.iter().any(|tab| tab.path == path)
}

// ── Open from the browser ───────────────────────────────────────────────

#[test]
fn opening_from_the_browser_gives_a_clean_draft_that_an_edit_dirties() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    assert!(tab_open(&f.app, &address));
    assert_eq!(seen(&mut f.app, &address), CLEAN);

    edit_mpn(&mut f, &address);

    assert_eq!(seen(&mut f.app, &address), EDITED);
}

#[test]
fn a_save_writes_the_draft_at_its_address_and_keeps_its_undo() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &address);

    save(&mut f, &address);

    assert_eq!(
        stored_at(&f.file, TABLE, f.rows[0]).primary_mpn.mpn,
        EDITED_MPN
    );
    assert_eq!(
        seen(&mut f.app, &address),
        Seen {
            can_undo: true,
            ..CLEAN
        },
        "a save keeps the history; Undo steps back past the saved point"
    );
}

// ── Confirmed reload ────────────────────────────────────────────────────

#[test]
fn a_reload_of_an_edited_draft_asks_first_and_keeps_the_edit_until_confirmed() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &address);

    edit(&mut f, &address, EditorMsg::ReloadRequested);

    assert!(f.app.library.editors[&address].reload_confirming);
    assert_eq!(seen(&mut f.app, &address), EDITED);
}

#[test]
fn a_confirmed_reload_replaces_the_draft_with_the_stored_row_and_drops_undo() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &address);
    edit(&mut f, &address, EditorMsg::ReloadRequested);

    edit(&mut f, &address, EditorMsg::ReloadConfirmed);

    let editor = f.app.row_editor(&address).unwrap();
    assert!(!editor.gui.reload_confirming);
    assert_ne!(editor.draft.row.primary_mpn.mpn, EDITED_MPN);
    assert_eq!(seen(&mut f.app, &address), CLEAN);
}

#[test]
fn a_cancelled_reload_keeps_the_edit() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &address);
    edit(&mut f, &address, EditorMsg::ReloadRequested);

    edit(&mut f, &address, EditorMsg::ReloadCancelled);

    let editor = f.app.row_editor(&address).unwrap();
    assert!(!editor.gui.reload_confirming);
    assert_eq!(editor.draft.row.primary_mpn.mpn, EDITED_MPN);
    assert_eq!(seen(&mut f.app, &address), EDITED);
}

// ── Same-key reload replace with typed text (preview_reads.rs) ─────────

#[test]
fn a_reload_confirmed_over_typed_text_drops_the_text() {
    let mut f = fixture();
    seed_number_param(&mut f, 0);
    let address = open_from_browser(&mut f, 0);
    type_param(&mut f, &address, VALID);
    assert_eq!(
        seen(&mut f.app, &address),
        Seen {
            dirty: false,
            can_undo: true,
            ..EDITED
        },
        "typed text is unsaved input, not a dirty row"
    );

    edit(&mut f, &address, EditorMsg::ReloadRequested);
    assert!(
        f.app.library.editors[&address].reload_confirming,
        "typed text alone makes the reload ask"
    );
    edit(&mut f, &address, EditorMsg::ReloadConfirmed);

    assert_eq!(typed(&f.app, &address), None);
    assert_eq!(seen(&mut f.app, &address), CLEAN);
}

#[test]
fn text_typed_while_a_reload_reads_is_kept_and_the_reload_refused() {
    let mut f = fixture();
    seed_number_param(&mut f, 0);
    let address = open_from_browser(&mut f, 0);
    // A clean draft reloads at once: the read is planned now, lands later.
    let read = f
        .app
        .update(editor_event(&address, EditorMsg::ReloadRequested));

    type_param(&mut f, &address, VALID);
    run_task(&mut f.app, read);

    assert_eq!(typed(&f.app, &address).as_deref(), Some(VALID));
    assert!(seen(&mut f.app, &address).unsaved_input);
}

#[test]
fn an_outside_write_leaves_a_draft_with_typed_text_on_its_old_row() {
    let mut f = fixture();
    seed_number_param(&mut f, 0);
    let address = open_from_browser(&mut f, 0);
    type_param(&mut f, &address, VALID);

    let write = start_cell_edit(&mut f);
    finish(&mut f.app, write);
    let task = f.app.land_pending_refresh(&f.file);
    run_task(&mut f.app, task);

    let editor = f.app.row_editor(&address).unwrap();
    assert_eq!(typed(&f.app, &address).as_deref(), Some(VALID));
    assert_ne!(
        editor.draft.row.internal_pn.as_str(),
        "CELL-EDIT",
        "a draft with unsaved input is not refreshed"
    );
    assert_eq!(f.stored_pn(0), "CELL-EDIT");
}

// ── Close tab ───────────────────────────────────────────────────────────

#[test]
fn closing_the_tab_of_a_clean_draft_drops_it() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);

    edit(&mut f, &address, EditorMsg::CloseEditor);

    assert!(!tab_open(&f.app, &address));
    assert_eq!(seen(&mut f.app, &address), GONE);
}

#[test]
fn closing_the_tab_parks_an_edited_draft_that_every_reader_still_sees() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &address);

    edit(&mut f, &address, EditorMsg::CloseEditor);

    assert!(!tab_open(&f.app, &address));
    assert_eq!(seen(&mut f.app, &address), EDITED);
}

/// #2326 slice 4a (R2b): the unsaved-work gate starts from the draft, so a
/// dirty row whose view went missing (a move that missed it) still parks.
#[test]
fn closing_the_tab_parks_an_edited_draft_whose_view_went_missing() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &address);
    f.app.library.editors.remove(&address);

    edit(&mut f, &address, EditorMsg::CloseEditor);

    assert!(!tab_open(&f.app, &address));
    assert_eq!(seen(&mut f.app, &address), EDITED);
}

#[test]
fn save_all_writes_a_parked_draft_at_its_address() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &address);
    edit(&mut f, &address, EditorMsg::CloseEditor);

    save_all(&mut f);

    assert_eq!(
        stored_at(&f.file, TABLE, f.rows[0]).primary_mpn.mpn,
        EDITED_MPN
    );
    let after = seen(&mut f.app, &address);
    assert!(!after.dirty && !after.save_all && !after.quit_listed);
}

// ── Reopen a parked draft from the browser (browser/mod.rs) ────────────

/// Close row 0's tab, then open it again from the browser.
fn park_and_reopen(f: &mut Fixture, address: &EditorAddress) {
    edit(f, address, EditorMsg::CloseEditor);
    assert!(!tab_open(&f.app, address));
    let reopened = open_from_browser(f, 0);
    assert_eq!(&reopened, address);
    assert!(tab_open(&f.app, address));
}

#[test]
fn reopening_a_parked_edited_draft_keeps_its_edit() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &address);

    park_and_reopen(&mut f, &address);

    assert_eq!(
        f.app.document_state.row_drafts[&address]
            .row
            .primary_mpn
            .mpn,
        EDITED_MPN
    );
    assert_eq!(seen(&mut f.app, &address), EDITED);
}

#[test]
fn reopening_a_parked_draft_holding_only_typed_text_keeps_the_text() {
    let mut f = fixture();
    seed_number_param(&mut f, 0);
    let address = open_from_browser(&mut f, 0);
    type_param(&mut f, &address, TYPO);

    park_and_reopen(&mut f, &address);

    assert_eq!(typed(&f.app, &address).as_deref(), Some(TYPO));
    assert!(seen(&mut f.app, &address).unsaved_input);
}

#[test]
fn reopening_a_clean_parked_draft_reads_the_newer_stored_row() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &address);
    edit(&mut f, &address, EditorMsg::CloseEditor);
    save_all(&mut f);
    assert!(
        f.app.document_state.row_drafts.contains_key(&address),
        "the saved draft stays parked, clean"
    );
    // Another writer moves the stored row on behind the parked draft.
    let adapter = f.app.library.stored(f.library_id).expect("mounted");
    let mut stored = adapter.read_row(TABLE, f.rows[0]).unwrap();
    stored.description = "WRITTEN-ELSEWHERE".into();
    adapter
        .update_row(TABLE, stored, "outside write")
        .expect("outside write");

    let reopened = open_from_browser(&mut f, 0);

    let editor = f.app.row_editor(&reopened).unwrap();
    assert_eq!(editor.draft.row.description, "WRITTEN-ELSEWHERE");
    assert_eq!(editor.draft.row.primary_mpn.mpn, EDITED_MPN);
    assert_eq!(seen(&mut f.app, &reopened), CLEAN);
}

/// Delete row 0 in the library behind the app, then ask to open it from a
/// browser that has not refreshed yet.
fn open_after_the_stored_row_went(f: &mut Fixture) {
    LocalGitAdapter::open(&f.file)
        .expect("open library")
        .delete_row(TABLE, f.rows[0], None, "outside delete")
        .expect("outside delete");
    let open = LibraryMessage::OpenComponentRow {
        library_path: f.file.clone(),
        table: TABLE.into(),
        row_id: f.rows[0],
    };
    send(f, open);
}

/// #4573: the quit prompt lists the edits, so the row must open to show them.
#[test]
fn a_parked_edited_draft_opens_and_says_so_when_its_stored_row_is_gone() {
    let caught = OwnLines::begin();
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &address);
    edit(&mut f, &address, EditorMsg::CloseEditor);
    assert!(!tab_open(&f.app, &address));

    open_after_the_stored_row_went(&mut f);

    assert!(tab_open(&f.app, &address), "the edits can be reached");
    assert_eq!(seen(&mut f.app, &address), EDITED);
    let draft = &f.app.document_state.row_drafts[&address];
    assert_eq!(draft.row.primary_mpn.mpn, EDITED_MPN);
    assert_eq!(caught.count("Its unsaved edits are shown."), 1);
}

/// #4573: the edits can be seen and copied, but Save does not bring back a row
/// that was deleted.
#[test]
fn saving_the_edits_of_a_deleted_row_is_refused_and_keeps_them() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &address);
    edit(&mut f, &address, EditorMsg::CloseEditor);
    open_after_the_stored_row_went(&mut f);
    assert!(tab_open(&f.app, &address));
    assert!(f.app.document_view.error_notice.is_none());

    save(&mut f, &address);

    assert!(
        f.app.document_view.error_notice.is_some(),
        "the refusal is shown"
    );
    let stored = LocalGitAdapter::open(&f.file)
        .expect("open library")
        .read_table(TABLE)
        .expect("table stored");
    assert!(stored.iter().all(|row| row.row_id != f.rows[0].as_uuid()));
    assert_eq!(seen(&mut f.app, &address), EDITED);
    let draft = &f.app.document_state.row_drafts[&address];
    assert_eq!(draft.row.primary_mpn.mpn, EDITED_MPN);
}

#[test]
fn a_clean_parked_draft_does_not_open_when_its_stored_row_is_gone() {
    let caught = OwnLines::begin();
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    edit(&mut f, &address, EditorMsg::CloseEditor);

    open_after_the_stored_row_went(&mut f);

    assert!(!tab_open(&f.app, &address), "there is nothing to show");
    assert!(!caught.said("Its unsaved edits are shown."));
}

// ── Close library ───────────────────────────────────────────────────────

#[test]
fn closing_the_library_asks_for_an_edited_draft_and_discard_drops_it() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &address);

    close_library(&mut f);

    let confirm = f
        .app
        .library
        .close_library_confirm
        .as_ref()
        .expect("prompted");
    assert_eq!(confirm.dirty_editors, vec![address.clone()]);
    assert_eq!(seen(&mut f.app, &address), EDITED, "nothing dropped yet");

    send(
        &mut f,
        LibraryMessage::CloseLibraryConfirm(CloseLibraryChoice::DiscardAll),
    );

    assert!(f.app.library.library_at(&f.file).is_none(), "closed");
    assert_eq!(seen(&mut f.app, &address), GONE);
    assert_ne!(
        stored_at(&f.file, TABLE, f.rows[0]).primary_mpn.mpn,
        EDITED_MPN
    );
}

#[test]
fn closing_the_library_asks_for_a_draft_holding_only_typed_text() {
    let mut f = fixture();
    seed_number_param(&mut f, 0);
    let address = open_from_browser(&mut f, 0);
    type_param(&mut f, &address, TYPO);

    close_library(&mut f);

    let confirm = f
        .app
        .library
        .close_library_confirm
        .as_ref()
        .expect("typed text is unsaved work");
    assert_eq!(confirm.dirty_editors, vec![address.clone()]);
    assert_eq!(typed(&f.app, &address).as_deref(), Some(TYPO));
}

#[test]
fn closing_the_library_drops_a_clean_draft_without_asking() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);

    close_library(&mut f);

    assert!(f.app.library.close_library_confirm.is_none());
    assert!(f.app.library.library_at(&f.file).is_none());
    assert_eq!(seen(&mut f.app, &address), GONE);
}

// ── Undo back to the opened row ─────────────────────────────────────────

#[test]
fn undoing_the_only_edit_makes_every_reader_clean_again() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    edit(
        &mut f,
        &address,
        EditorMsg::SetLifecycle(LifecycleState::Obsolete),
    );
    assert_eq!(seen(&mut f.app, &address), EDITED);

    let active = &f.app.document_state.tabs[f.app.document_state.active_tab];
    assert_eq!(active.path, address.synthetic_tab_path(), "row tab active");

    let task = f.app.update(Message::Edit(crate::app::EditMsg::Undo));
    run_task(&mut f.app, task);

    assert_eq!(
        f.app.document_state.row_drafts[&address].row.state,
        stored_at(&f.file, TABLE, f.rows[0]).state
    );
    assert_eq!(
        seen(&mut f.app, &address),
        Seen {
            can_undo: false,
            ..CLEAN
        }
    );
}
