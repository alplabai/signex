//! #902 — a primitive editor's save merges its changes into the container
//! on disk instead of writing its whole in-memory copy back.
//!
//! Two Signex windows editing different symbols of one `.snxsym` each held
//! the whole container, so the second save wrote back a stale copy of the
//! first window's symbol and dropped that edit.

use signex_app::app::{
    FileMsg, FootprintDocument, Message, OverlayMsg, Signex, SymbolDocument, TabInfo, TabKind,
};
use signex_library::{Footprint, FootprintFile, Symbol, SymbolFile};
use std::path::Path;
use tempfile::TempDir;

fn two_symbol_file(path: &Path) -> SymbolFile {
    let mut file = SymbolFile::from_symbol(Symbol::empty("A"));
    file.symbols.push(Symbol::empty("B"));
    std::fs::write(path, file.to_toml_string().unwrap()).unwrap();
    file
}

/// A window with the container at `path` open in a symbol editor, read
/// off disk the way opening the tab reads it.
fn window_editing(path: &Path) -> Signex {
    let (mut app, _t) = Signex::new();
    let file = SymbolFile::from_toml_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    app.document_state.symbol_editors.insert(
        path.to_path_buf(),
        SymbolDocument::new(path.to_path_buf(), file),
    );
    open_tab(&mut app, path, TabKind::SymbolEditor(path.to_path_buf()));
    app
}

fn open_tab(app: &mut Signex, path: &Path, kind: TabKind) {
    app.document_state.tabs.push(TabInfo {
        title: "pair".into(),
        path: path.to_path_buf(),
        project_id: None,
        kind,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
}

/// Ctrl+S on the window's active primitive tab.
fn save(app: &mut Signex) {
    crate::settle_support::settle(app, Message::File(FileMsg::Save));
}

/// A Messages-panel line containing every needle. The panel cuts long
/// lines, and the file path comes last (#904 review: on macOS the temp path
/// alone pushed the reason out), so the needles name what only one test in
/// this file logs instead of matching the path.
fn logged(needles: &[&str]) -> bool {
    signex_app::diagnostics::recent_entries()
        .iter()
        .any(|e| needles.iter().all(|n| e.message.contains(n)))
}

fn edit_symbol(app: &mut Signex, path: &Path, index: usize, description: &str) {
    let editor = app.document_state.symbol_editors.get_mut(path).unwrap();
    editor.draft.file.symbols[index].description = description.into();
    editor.mark_dirty();
}

fn on_disk(path: &Path) -> SymbolFile {
    SymbolFile::from_toml_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn two_windows_saving_different_symbols_of_one_container_keep_both_edits() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("pair.snxsym");
    two_symbol_file(&path);
    let mut first = window_editing(&path);
    let mut second = window_editing(&path);

    edit_symbol(&mut first, &path, 0, "edited in the first window");
    edit_symbol(&mut second, &path, 1, "edited in the second window");
    save(&mut first);
    save(&mut second);

    let file = on_disk(&path);
    assert_eq!(file.symbols[0].description, "edited in the first window");
    assert_eq!(file.symbols[1].description, "edited in the second window");
}

/// The window keeps saving after the other one's save: its next save still
/// leaves the other window's symbol alone.
#[test]
fn a_second_save_from_the_same_window_still_keeps_the_other_windows_edit() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("pair.snxsym");
    two_symbol_file(&path);
    let mut first = window_editing(&path);
    let mut second = window_editing(&path);

    edit_symbol(&mut first, &path, 0, "first, once");
    save(&mut first);
    edit_symbol(&mut second, &path, 1, "second");
    save(&mut second);
    edit_symbol(&mut first, &path, 0, "first, twice");
    save(&mut first);

    let file = on_disk(&path);
    assert_eq!(file.symbols[0].description, "first, twice");
    assert_eq!(file.symbols[1].description, "second");
}

/// The disk-conflict card's Overwrite on the window that holds it.
fn overwrite(app: &mut Signex) {
    crate::settle_support::settle(
        app,
        Message::Overlay(OverlayMsg::DiskConflictOverwriteChosen),
    );
}

/// Both windows changed the same symbol. #3197 (was: the later save wins and
/// Messages names it): the later save writes nothing and shows the
/// disk-conflict card; its Overwrite writes the editor's version and the
/// user is told whose change it replaced.
#[test]
fn saving_a_symbol_another_window_also_changed_asks_and_overwrite_says_so() {
    let _ = signex_app::diagnostics::init_logging();
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("pair.snxsym");
    two_symbol_file(&path);
    let mut first = window_editing(&path);
    let mut second = window_editing(&path);

    edit_symbol(&mut first, &path, 0, "first");
    save(&mut first);
    edit_symbol(&mut second, &path, 0, "second");
    save(&mut second);

    assert_eq!(on_disk(&path).symbols[0].description, "first");
    assert!(second.document_view.error_notice.is_some(), "the card asks");
    assert!(second.document_state.is_document_dirty(&path));

    overwrite(&mut second);
    assert_eq!(on_disk(&path).symbols[0].description, "second");
    assert!(
        logged(&["this save replaced another window's change to A:"]),
        "the Messages panel must name the symbol whose other change was replaced"
    );
}

#[test]
fn two_windows_saving_different_footprints_of_one_container_keep_both_edits() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("pair.snxfpt");
    let mut file = FootprintFile::from_footprint(Footprint::empty("A"));
    file.footprints.push(Footprint::empty("B"));
    std::fs::write(&path, file.to_toml_string().unwrap()).unwrap();
    let open = || {
        let (mut app, _t) = Signex::new();
        let file = FootprintFile::from_toml_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        app.document_state
            .footprint_editors
            .insert(path.clone(), FootprintDocument::new(path.clone(), file));
        open_tab(&mut app, &path, TabKind::FootprintEditor(path.clone()));
        app
    };
    let (mut first, mut second) = (open(), open());

    for (app, index, text) in [(&mut first, 0, "first"), (&mut second, 1, "second")] {
        let editor = app.document_state.footprint_editors.get_mut(&path).unwrap();
        editor.file.footprints[index].description = text.into();
        editor.mark_dirty();
    }
    save(&mut first);
    save(&mut second);

    let file = FootprintFile::from_toml_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(file.footprints[0].description, "first");
    assert_eq!(file.footprints[1].description, "second");
}

/// A container another program left unparseable is not overwritten.
#[test]
fn a_container_that_no_longer_parses_on_disk_is_not_overwritten() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("pair.snxsym");
    two_symbol_file(&path);
    let mut window = window_editing(&path);
    std::fs::write(&path, b"not a symbol file").unwrap();

    let _ = signex_app::diagnostics::init_logging();
    edit_symbol(&mut window, &path, 0, "edited");
    save(&mut window);

    assert!(
        logged(&["the save was refused", "no longer parses"]),
        "the Messages panel must say the save was refused"
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"not a symbol file");
}

fn delete_symbol(app: &mut Signex, path: &Path, index: usize) {
    let editor = app.document_state.symbol_editors.get_mut(path).unwrap();
    editor.draft.file.symbols.remove(index);
    editor.draft.active_idx = 0;
    editor.mark_dirty();
}

/// #902 review: each window deletes a different symbol of a two-symbol
/// file. Together they would leave none, and a container with no symbol
/// cannot be opened again, so the second save is refused.
#[test]
fn deletes_from_two_windows_never_leave_the_container_empty() {
    let _ = signex_app::diagnostics::init_logging();
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("pair.snxsym");
    two_symbol_file(&path);
    let mut first = window_editing(&path);
    let mut second = window_editing(&path);

    delete_symbol(&mut first, &path, 0);
    save(&mut first);
    delete_symbol(&mut second, &path, 1);
    save(&mut second);

    let file = on_disk(&path);
    assert_eq!(file.symbols.len(), 1);
    assert_eq!(file.symbols[0].name, "B");
    assert!(logged(&[
        "the save was refused",
        "it would leave no symbol"
    ]));
}

/// #902 review: deleting a symbol another window has changed since says so.
/// #3197: the delete first stops at the disk-conflict card; its Overwrite
/// deletes the symbol.
#[test]
fn deleting_a_symbol_another_window_changed_asks_and_overwrite_says_so() {
    let _ = signex_app::diagnostics::init_logging();
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("pair.snxsym");
    two_symbol_file(&path);
    let mut first = window_editing(&path);
    let mut second = window_editing(&path);

    edit_symbol(&mut first, &path, 0, "edited in the first window");
    save(&mut first);
    delete_symbol(&mut second, &path, 0);
    save(&mut second);

    assert_eq!(on_disk(&path).symbols.len(), 2, "nothing was written");
    assert!(second.document_view.error_notice.is_some(), "the card asks");
    overwrite(&mut second);
    assert_eq!(on_disk(&path).symbols.len(), 1);
    assert!(
        logged(&["this save deleted another window's change to A:"]),
        "the Messages panel must name the deleted symbol another window had changed"
    );
}

/// #902 review: a symbol file opened on its own, inside a library this
/// window has not mounted, still waits for that library's write lock.
#[test]
fn a_lone_file_inside_a_library_waits_for_that_librarys_write_lock() {
    let tmp = TempDir::new().unwrap();
    let library = tmp.path().join("Lib").join("Lib.snxlib");
    std::fs::create_dir_all(library.parent().unwrap().join("symbols")).unwrap();
    std::fs::write(&library, b"").unwrap();
    let path = library
        .parent()
        .unwrap()
        .join("symbols")
        .join("pair.snxsym");
    two_symbol_file(&path);
    let mut window = window_editing(&path);

    let lock_path = signex_library::write_lock_path(&library);
    std::fs::create_dir_all(lock_path.parent().unwrap()).unwrap();
    let held = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .unwrap();
    held.lock().unwrap();
    // Another process, holding the lock, read the file before this save
    // and writes its own change to the other symbol after.
    let mut theirs = on_disk(&path);
    theirs.symbols[1].description = "written under the lock".into();
    let other = path.clone();
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        std::fs::write(&other, theirs.to_toml_string().unwrap()).unwrap();
        drop(held);
    });
    edit_symbol(&mut window, &path, 0, "edited here");
    save(&mut window);
    release.join().unwrap();

    let file = on_disk(&path);
    assert_eq!(file.symbols[0].description, "edited here");
    assert_eq!(file.symbols[1].description, "written under the lock");
}

/// File ▸ Save As of the editor at `from` onto `to`, run to completion.
fn save_as_onto(app: &mut Signex, from: &Path, to: &Path) {
    crate::settle_support::settle(
        app,
        Message::File(FileMsg::SavePrimitiveAs {
            from_path: from.to_path_buf(),
            to_path: to.to_path_buf(),
        }),
    );
}

/// #2676: Save As of a symbol onto its own file is Ctrl+S. It merges into
/// the file on disk, so another writer's change to the other symbol of the
/// container survives, and the editor's own edit lands.
#[test]
fn symbol_save_as_onto_its_own_file_keeps_another_writers_sibling_change() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("pair.snxsym");
    two_symbol_file(&path);
    let mut window = window_editing(&path);
    let mut theirs = on_disk(&path);
    theirs.symbols[1].description = "written by another program".into();
    std::fs::write(&path, theirs.to_toml_string().unwrap()).unwrap();

    edit_symbol(&mut window, &path, 0, "edited here");
    save_as_onto(&mut window, &path, &path);

    let file = on_disk(&path);
    assert_eq!(file.symbols[0].description, "edited here");
    assert_eq!(file.symbols[1].description, "written by another program");
    let ds = &window.document_state;
    assert!(ds.symbol_editors.contains_key(&path), "no re-key");
    assert_eq!(ds.tabs[0].path, path);
    assert!(!ds.is_document_dirty(&path));
}

/// #2676: the footprint twin of the symbol case above.
#[test]
fn footprint_save_as_onto_its_own_file_keeps_another_writers_sibling_change() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("pair.snxfpt");
    let mut file = FootprintFile::from_footprint(Footprint::empty("A"));
    file.footprints.push(Footprint::empty("B"));
    std::fs::write(&path, file.to_toml_string().unwrap()).unwrap();
    let (mut window, _t) = Signex::new();
    window.document_state.footprint_editors.insert(
        path.clone(),
        FootprintDocument::new(path.clone(), file.clone()),
    );
    open_tab(&mut window, &path, TabKind::FootprintEditor(path.clone()));
    let mut theirs = file;
    theirs.footprints[1].description = "written by another program".into();
    std::fs::write(&path, theirs.to_toml_string().unwrap()).unwrap();

    let editor = window
        .document_state
        .footprint_editors
        .get_mut(&path)
        .unwrap();
    editor.file.footprints[0].description = "edited here".into();
    editor.mark_dirty();
    save_as_onto(&mut window, &path, &path);

    let written = FootprintFile::from_toml_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(written.footprints[0].description, "edited here");
    assert_eq!(
        written.footprints[1].description,
        "written by another program"
    );
    assert!(window.document_state.footprint_editors.contains_key(&path));
    assert!(!window.document_state.is_document_dirty(&path));
}

/// #2676: with the file on disk unchanged, Save As onto the same path still
/// writes the edit.
#[test]
fn save_as_onto_its_own_unchanged_file_writes_the_edit() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("pair.snxsym");
    two_symbol_file(&path);
    let mut window = window_editing(&path);

    edit_symbol(&mut window, &path, 1, "edited here");
    save_as_onto(&mut window, &path, &path);

    let file = on_disk(&path);
    assert_eq!(file.symbols[0].name, "A");
    assert_eq!(file.symbols[1].description, "edited here");
    assert!(!window.document_state.is_document_dirty(&path));
}

/// #2676, pending the maintainer's choice between merge and refusal: when
/// another writer changed the very symbol the editor edited, Save As onto
/// its own file does what Ctrl+S does. The editor's version replaces theirs,
/// no conflict card is shown, and the Messages panel names the symbol.
#[test]
fn save_as_onto_its_own_file_replaces_another_writers_change_to_the_same_symbol_and_says_so() {
    let _ = signex_app::diagnostics::init_logging();
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("pair.snxsym");
    let mut file = SymbolFile::from_symbol(Symbol::empty("Same2676"));
    file.symbols.push(Symbol::empty("Sibling2676"));
    std::fs::write(&path, file.to_toml_string().unwrap()).unwrap();
    let mut window = window_editing(&path);
    let mut theirs = on_disk(&path);
    theirs.symbols[0].description = "written by another program".into();
    std::fs::write(&path, theirs.to_toml_string().unwrap()).unwrap();

    edit_symbol(&mut window, &path, 0, "edited here");
    save_as_onto(&mut window, &path, &path);

    assert_eq!(on_disk(&path).symbols[0].description, "edited here");
    assert!(window.document_view.error_notice.is_none(), "no card");
    assert!(
        logged(&["this save replaced another window's change to Same2676:"]),
        "the Messages panel must name the symbol whose other change was replaced"
    );
}

/// While the folder's rule is undecided, a case variant may be a separate
/// file the user picked: Save As writes it and leaves the editor's own file
/// alone. A host whose temp folder folds case cannot hold both, so it skips.
#[test]
fn save_as_onto_a_separate_case_variant_on_an_undecided_volume_writes_the_pick() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("Pair2676.snxsym");
    let variant = tmp.path().join("pair2676.snxsym");
    two_symbol_file(&path);
    let own_bytes = std::fs::read(&path).unwrap();
    let other = SymbolFile::from_symbol(Symbol::empty("Other2676"));
    std::fs::write(&variant, other.to_toml_string().unwrap()).unwrap();
    if std::fs::read(&path).unwrap() != own_bytes {
        return;
    }
    let mut window = window_editing(&path);

    edit_symbol(&mut window, &path, 0, "edited here");
    save_as_onto(&mut window, &path, &variant);

    assert_eq!(on_disk(&variant).symbols[0].description, "edited here");
    assert_eq!(std::fs::read(&path).unwrap(), own_bytes);
}
