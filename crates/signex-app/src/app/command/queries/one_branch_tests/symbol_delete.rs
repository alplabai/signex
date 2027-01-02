//! A symbol is deleted from its library only when every project whose sheets
//! are looked through for it was of one state (#4445). While one is not, or
//! when one changed since, the Delete is refused by the name of the project,
//! with no way to delete it all the same.

use std::path::PathBuf;

use iced::Task;
use signex_library::{Symbol, SymbolFile};

use super::{BOARD, PROJECT, Scene, brought_by};
use crate::app::Message;
use crate::app::handlers::menu::export::tests::add_project;
use crate::diagnostics::newest_entry_id;
use crate::dock::DockMessage;
use crate::panels::PanelMsg;

fn library(scene: &Scene) -> PathBuf {
    scene.folder.join("parts.snxsym")
}

/// The two pages and a file with two symbols in view. It is in no mounted
/// library, so a Delete that goes on asks first.
fn scene() -> Scene {
    let _ = crate::diagnostics::init_logging();
    let mut scene = Scene::new();
    let mut file = SymbolFile::from_symbol(Symbol::empty("R"));
    file.symbols.push(Symbol::empty("C"));
    let path = library(&scene);
    scene.app.open_symbol_editor_tab(path, file);
    scene
}

fn panel(scene: &mut Scene, message: PanelMsg) -> Task<Message> {
    let message = Message::Dock(DockMessage::Panel(message));
    scene.app.update(message)
}

fn delete(scene: &mut Scene) -> Task<Message> {
    panel(scene, PanelMsg::SchLibraryDeleteSymbol(0))
}

/// The user pressed "Delete anyway" in the warning.
fn delete_anyway(scene: &mut Scene) {
    let _ = panel(scene, PanelMsg::SchLibraryDeleteConfirmed(0));
}

fn symbols(scene: &Scene) -> usize {
    let editor = &scene.app.document_state.symbol_editors[&library(scene)];
    editor.draft.file.symbols.len()
}

fn is_asking(scene: &Scene) -> bool {
    scene.app.library.pending_symbol_delete.is_some()
}

/// Refused: both symbols are there and no warning offers to delete one.
fn assert_not_deleted(scene: &Scene) {
    assert!(!is_asking(scene), "the warning is still up");
    assert_eq!(symbols(scene), 2);
}

#[test]
fn a_delete_while_a_project_is_read_again_is_refused_by_its_name() {
    let mut scene = scene();
    let mark = newest_entry_id();
    let _reloads = scene.switch();

    let _ = delete(&mut scene);

    assert_not_deleted(&scene);
    assert!(scene.has_said_nothing_was_changed(mark, PROJECT));
}

/// The closed sheets were read on the branch before.
#[test]
fn a_delete_whose_scan_lands_after_a_switch_is_refused() {
    let mut scene = scene();
    let scan = delete(&mut scene);
    let read = brought_by(scan);
    assert!(is_asking(&scene), "the scan runs");
    let mark = newest_entry_id();
    let reloads = scene.switch();
    scene.settle(reloads);

    let left = scene.report(read);
    scene.settle(left);

    assert_not_deleted(&scene);
    assert!(scene.has_said_nothing_was_changed(mark, PROJECT));
}

/// The warning lists the use on the branch before.
#[test]
fn delete_anyway_after_a_switch_deletes_nothing() {
    let mut scene = scene();
    let scan = delete(&mut scene);
    scene.settle(scan);
    assert!(is_asking(&scene), "it asks first");
    let mark = newest_entry_id();
    let reloads = scene.switch();
    scene.settle(reloads);

    delete_anyway(&mut scene);

    assert_not_deleted(&scene);
    assert!(scene.has_said_nothing_was_changed(mark, PROJECT));
}

/// Open a second project whose files changed while it stayed open as it was.
fn add_project_behind_its_files(scene: &mut Scene, pages: &[&str]) -> tempfile::TempDir {
    let folder = tempfile::tempdir().expect("a folder");
    add_project(&mut scene.app, &folder.path().to_string_lossy(), pages);
    let added = scene.app.document_state.projects.last_mut();
    let added = added.expect("the project");
    added.data.pcb_file = Some(BOARD.to_string());
    let id = added.id;
    scene.app.document_state.projects_behind_disk.insert(id);
    folder
}

#[test]
fn a_delete_is_refused_while_another_project_with_sheets_is_behind_its_files() {
    let mut scene = scene();
    let _folder = add_project_behind_its_files(&mut scene, &["elsewhere.snxsch"]);

    let _ = delete(&mut scene);

    assert_not_deleted(&scene);
}

/// No sheet of it is looked through, so its state says nothing about the
/// symbol.
#[test]
fn a_project_without_sheets_does_not_hold_a_delete_back() {
    let mut scene = scene();
    let _folder = add_project_behind_its_files(&mut scene, &[]);

    let scan = delete(&mut scene);
    scene.settle(scan);
    assert!(is_asking(&scene), "it was refused");
    delete_anyway(&mut scene);

    assert_eq!(symbols(&scene), 1);
}
