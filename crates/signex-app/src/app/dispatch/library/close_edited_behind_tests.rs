//! #4561: Close Library's Discard All and an edit made behind its prompt to a
//! symbol or a Component row the prompt already lists: it is asked about, and
//! the edit and its recovery copy stay.

use super::close_primitives_tests::{open_dirty_symbol, request_close, symbol_in_library};
use super::row_draft_lifecycle_tests::{edit, edit_mpn, open_from_browser};
use super::*;
use crate::autosave::AutosaveMsg;
use crate::library::messages::{CloseLibraryChoice, EditorMsg};

fn send(f: &mut Fixture, message: Message) {
    let task = f.app.update(message);
    run_task(&mut f.app, task);
}

fn recovery(f: &Fixture) -> PathBuf {
    f._dir.path().join("recovery")
}

fn autosave_on(f: &mut Fixture) {
    let dir = recovery(f);
    f.app.document_state.autosave.set_dir(Some(dir));
    f.app.ui_state.autosave_enabled = true;
}

/// The contents of every recovery copy after an autosave tick.
fn copies_after_a_tick(f: &mut Fixture) -> Vec<Vec<u8>> {
    send(f, Message::Autosave(AutosaveMsg::Ticked));
    let copies = copies(f);
    assert!(!copies.is_empty(), "the unsaved work has a copy");
    copies
}

fn copies(f: &Fixture) -> Vec<Vec<u8>> {
    let mut copies: Vec<Vec<u8>> = std::fs::read_dir(recovery(f))
        .expect("the recovery folder")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.is_file())
        .map(|path| std::fs::read(path).expect("a copy"))
        .collect();
    copies.sort();
    copies
}

fn discard_all(f: &mut Fixture) {
    let choice = LibraryMessage::CloseLibraryConfirm(CloseLibraryChoice::DiscardAll);
    send(f, Message::Library(choice));
}

/// An edit of the symbol open at `path`, as its editor records one.
fn rename_symbol(f: &mut Fixture, path: &Path, name: &str) {
    let docs = &mut f.app.document_state;
    let editor = docs.symbol_editors.get_mut(path).expect("open");
    editor.primitive_mut().name = name.into();
    editor.mark_dirty();
    docs.mark_document_dirty(path);
}

fn symbol_name<'a>(f: &'a Fixture, path: &Path) -> Option<&'a str> {
    let editor = f.app.document_state.symbol_editors.get(path)?;
    Some(editor.primitive().name.as_str())
}

#[test]
fn a_symbol_edited_behind_the_close_library_prompt_is_asked_about_again() {
    let mut f = fixture();
    autosave_on(&mut f);
    let symbol = symbol_in_library(&f, "s.snxsym");
    open_dirty_symbol(&mut f, &symbol);
    rename_symbol(&mut f, &symbol, "First");
    request_close(&mut f);
    rename_symbol(&mut f, &symbol, "Second");
    let kept = copies_after_a_tick(&mut f);

    discard_all(&mut f);

    assert_eq!(symbol_name(&f, &symbol), Some("Second"));
    assert!(f.app.document_state.is_document_dirty(&symbol));
    assert_eq!(copies(&f), kept, "the recovery copy is there");
    let confirm = f.app.library.close_library_confirm.as_ref();
    assert_eq!(
        confirm.expect("asked again").dirty_paths,
        std::slice::from_ref(&symbol)
    );
    assert!(f.app.library.library_at(&f.file).is_some(), "still mounted");

    discard_all(&mut f);
    assert_eq!(symbol_name(&f, &symbol), None);
    assert!(f.app.library.library_at(&f.file).is_none(), "closed");
}

#[test]
fn a_component_row_edited_behind_the_close_library_prompt_is_asked_about_again() {
    const SECOND_MPN: &str = "SECOND-MPN";
    let mut f = fixture();
    autosave_on(&mut f);
    let address = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &address);
    request_close(&mut f);
    let again = EditorMsg::SupplyPrimarySetMpn(SECOND_MPN.into());
    edit(&mut f, &address, again);
    let kept = copies_after_a_tick(&mut f);

    discard_all(&mut f);

    let draft = (f.app.document_state.row_drafts.get(&address)).expect("the draft is there");
    assert_eq!(draft.row.primary_mpn.mpn, SECOND_MPN);
    assert!(draft.dirty);
    assert_eq!(copies(&f), kept, "the recovery copy is there");
    let confirm = f.app.library.close_library_confirm.as_ref();
    let confirm = confirm.expect("asked again");
    assert_eq!(confirm.dirty_editors, std::slice::from_ref(&address));

    discard_all(&mut f);
    assert!(f.app.document_state.row_drafts.is_empty());
    assert!(f.app.library.library_at(&f.file).is_none(), "closed");
}
