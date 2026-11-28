//! #2326 slice 4a (R0), decision D3: typed parameter text through every
//! save entry. Each entry settles the text before it writes
//! (`row_write_of` → `flush_edit_buffers`): text that parses is in the
//! written row, a typo refuses the save and keeps the text.

use signex_library::ParamValue;

use super::row_draft_lifecycle_tests::{
    TYPO, VALID, close_library, open_from_browser, save, save_all, seed_number_param, seen, send,
    stored_param, type_param, typed,
};
use super::*;
use crate::library::messages::CloseLibraryChoice;

const SEEDED: ParamValue = ParamValue::Number(1.0);
const SAVED: ParamValue = ParamValue::Number(2.5);

/// Row 0 open with `text` typed into its numeric parameter.
fn typed_draft(text: &str) -> (Fixture, EditorAddress) {
    let mut f = fixture();
    seed_number_param(&mut f, 0);
    let address = open_from_browser(&mut f, 0);
    type_param(&mut f, &address, text);
    (f, address)
}

fn assert_written(f: &mut Fixture, address: &EditorAddress) {
    assert_eq!(stored_param(&f.file, f.rows[0]), Some(SAVED));
    assert_eq!(typed(&f.app, address), None, "the text was committed");
    let after = seen(&mut f.app, address);
    assert!(!after.dirty && !after.unsaved_input, "{after:?}");
}

fn assert_refused_and_kept(f: &mut Fixture, address: &EditorAddress) {
    assert_eq!(
        stored_param(&f.file, f.rows[0]),
        Some(SEEDED),
        "not written"
    );
    assert_eq!(typed(&f.app, address).as_deref(), Some(TYPO), "text kept");
    let editor = &f.app.library.editors[address];
    assert!(editor.saving_row.is_none(), "not left saving");
    assert!(seen(&mut f.app, address).unsaved_input);
}

// ── Single save ─────────────────────────────────────────────────────────

#[test]
fn a_single_save_writes_valid_typed_text() {
    let (mut f, address) = typed_draft(VALID);
    save(&mut f, &address);
    assert_written(&mut f, &address);
}

#[test]
fn a_single_save_refuses_a_typo_and_keeps_the_text() {
    let (mut f, address) = typed_draft(TYPO);
    save(&mut f, &address);
    assert!(f.app.document_view.error_notice.is_some(), "Save Failed");
    assert_refused_and_kept(&mut f, &address);
}

// ── Save All (`SaveAllWrite::Row`) ──────────────────────────────────────

#[test]
fn save_all_writes_valid_typed_text() {
    let (mut f, address) = typed_draft(VALID);
    save_all(&mut f);
    assert_written(&mut f, &address);
}

#[test]
fn save_all_refuses_a_typo_and_keeps_the_text() {
    let (mut f, address) = typed_draft(TYPO);
    save_all(&mut f);
    assert_refused_and_kept(&mut f, &address);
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
    let (mut f, address) = typed_draft(VALID);
    close_and_save(&mut f);
    assert_eq!(stored_param(&f.file, f.rows[0]), Some(SAVED));
    assert!(f.app.library.library_at(&f.file).is_none(), "closed");
    assert!(!f.app.library.editors.contains_key(&address));
}

#[test]
fn the_close_prompt_save_refuses_a_typo_keeps_the_text_and_the_library() {
    let (mut f, address) = typed_draft(TYPO);
    close_and_save(&mut f);
    assert!(f.app.library.library_at(&f.file).is_some(), "stays open");
    assert_refused_and_kept(&mut f, &address);
}
