//! #2326 slice 4a (R0), decision D3: typed parameter text through every
//! save entry. Each entry settles the text before it writes
//! (`row_write_of` → `flush_edit_buffers`): text that parses is in the
//! written row; a typo refuses the save visibly (a card naming the row and
//! the field), leaves the stored row untouched and keeps the text.

use signex_i18n::RenderTranslatable;
use signex_library::{ComponentRow, ParamValue};

use super::row_draft_lifecycle_tests::{
    PARAM, TYPO, VALID, close_library, open_from_browser, save, save_all, seed_number_param, seen,
    send, stored_at, stored_param, type_param, typed,
};
use super::*;
use crate::library::messages::CloseLibraryChoice;

const SAVED: ParamValue = ParamValue::Number(2.5);
/// The Save All card's name for row 0 (`LibraryState::editor_label`).
const ROW_LABEL: &str = "R-1 (R)";

struct Typed {
    f: Fixture,
    address: EditorAddress,
    /// The stored row before any save was tried.
    stored: ComponentRow,
}

/// Row 0 open with `text` typed into its numeric parameter.
fn typed_draft(text: &str) -> Typed {
    let mut f = fixture();
    seed_number_param(&mut f, 0);
    let address = open_from_browser(&mut f, 0);
    type_param(&mut f, &address, text);
    let stored = stored_at(&f.file, TABLE, f.rows[0]);
    Typed { f, address, stored }
}

fn notice(app: &Signex) -> String {
    app.document_view
        .error_notice
        .as_ref()
        .map(|notice| notice.detail.render_en_us())
        .unwrap_or_default()
}

fn assert_written(t: &mut Typed) {
    assert_eq!(stored_param(&t.f.file, t.f.rows[0]), Some(SAVED));
    assert_eq!(typed(&t.f.app, &t.address), None, "the text was committed");
    let after = seen(&mut t.f.app, &t.address);
    assert!(!after.dirty && !after.unsaved_input, "{after:?}");
}

/// The save was refused where the user sees it, nothing was written, and
/// the text is still there to fix.
fn assert_refused_and_kept(t: &mut Typed, names_row: bool) {
    let card = notice(&t.f.app);
    assert!(card.contains(PARAM), "the card names the field: {card:?}");
    if names_row {
        assert!(card.contains(ROW_LABEL), "the card names the row: {card:?}");
    }
    assert_eq!(
        stored_at(&t.f.file, TABLE, t.f.rows[0]),
        t.stored,
        "the stored row was not rewritten"
    );
    assert_eq!(
        typed(&t.f.app, &t.address).as_deref(),
        Some(TYPO),
        "text kept"
    );
    let editor = t.f.app.library.row_editor(&t.address).unwrap();
    assert!(editor.draft.saving_row.is_none(), "not left saving");
    assert!(seen(&mut t.f.app, &t.address).unsaved_input);
}

// ── Single save ─────────────────────────────────────────────────────────

#[test]
fn a_single_save_writes_valid_typed_text() {
    let mut t = typed_draft(VALID);
    save(&mut t.f, &t.address);
    assert_written(&mut t);
}

#[test]
fn a_single_save_refuses_a_typo_and_keeps_the_text() {
    let mut t = typed_draft(TYPO);
    save(&mut t.f, &t.address);
    assert_refused_and_kept(&mut t, false);
}

// ── Save All (`SaveAllWrite::Row`) ──────────────────────────────────────

#[test]
fn save_all_writes_valid_typed_text() {
    let mut t = typed_draft(VALID);
    save_all(&mut t.f);
    assert_written(&mut t);
}

#[test]
fn save_all_refuses_a_typo_and_keeps_the_text() {
    let mut t = typed_draft(TYPO);
    save_all(&mut t.f);
    assert_refused_and_kept(&mut t, true);
}

// ── Close prompt (Close Library → Save All) ─────────────────────────────

fn close_and_save(f: &mut Fixture) {
    close_library(f);
    assert!(f.app.library.close_library_confirm.is_some(), "prompted");
    send(
        f,
        LibraryMessage::CloseLibraryConfirm(CloseLibraryChoice::SaveAll),
    );
}

#[test]
fn the_close_prompt_save_writes_valid_typed_text_and_closes() {
    let mut t = typed_draft(VALID);
    close_and_save(&mut t.f);
    assert_eq!(stored_param(&t.f.file, t.f.rows[0]), Some(SAVED));
    assert!(t.f.app.library.library_at(&t.f.file).is_none(), "closed");
    assert!(!t.f.app.library.row_drafts.contains_key(&t.address));
}

#[test]
fn the_close_prompt_save_refuses_a_typo_keeps_the_text_and_the_library() {
    let mut t = typed_draft(TYPO);
    close_and_save(&mut t.f);
    assert!(
        t.f.app.library.library_at(&t.f.file).is_some(),
        "stays open"
    );
    assert_refused_and_kept(&mut t, true);
}
