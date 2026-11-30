//! #3197 — a symbol or footprint save (Ctrl+S, or Save As onto its own file)
//! that finds another program changed the same primitive on disk writes
//! nothing and shows the sheet's File Changed on Disk card. Overwrite keeps
//! the editor's version and still merges the siblings, Reload from disk takes
//! the file into the editor, Save As… writes a new file. A sibling changed
//! only on disk still merges with no card.

use signex_app::app::{
    FileMsg, FootprintDocument, Message, OverlayMsg, Signex, SymbolDocument, TabInfo, TabKind,
};
use signex_library::{Footprint, FootprintFile, Symbol, SymbolFile};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn two_symbol_file(path: &Path) {
    let mut file = SymbolFile::from_symbol(Symbol::empty("Amp3197"));
    file.symbols.push(Symbol::empty("Buf3197"));
    std::fs::write(path, file.to_toml_string().unwrap()).unwrap();
}

fn two_footprint_file(path: &Path) {
    let mut file = FootprintFile::from_footprint(Footprint::empty("Pad3197"));
    file.footprints.push(Footprint::empty("Via3197"));
    std::fs::write(path, file.to_toml_string().unwrap()).unwrap();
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

/// The symbol file at `path` opened in a symbol editor tab of `app`, read
/// off disk the way opening the tab reads it.
fn open_symbol(app: &mut Signex, path: &Path) {
    let file = on_disk_symbols(path);
    app.document_state.symbol_editors.insert(
        path.to_path_buf(),
        SymbolDocument::new(path.to_path_buf(), file),
    );
    open_tab(app, path, TabKind::SymbolEditor(path.to_path_buf()));
}

fn open_footprint(app: &mut Signex, path: &Path) {
    let file = on_disk_footprints(path);
    app.document_state.footprint_editors.insert(
        path.to_path_buf(),
        FootprintDocument::new(path.to_path_buf(), file),
    );
    open_tab(app, path, TabKind::FootprintEditor(path.to_path_buf()));
}

fn on_disk_symbols(path: &Path) -> SymbolFile {
    SymbolFile::from_toml_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn on_disk_footprints(path: &Path) -> FootprintFile {
    FootprintFile::from_toml_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn edit_symbol(app: &mut Signex, path: &Path, index: usize, description: &str) {
    let editor = app.document_state.symbol_editors.get_mut(path).unwrap();
    editor.draft.file.symbols[index].description = description.into();
    editor.mark_dirty();
}

fn edit_footprint(app: &mut Signex, path: &Path, index: usize, description: &str) {
    let editor = app.document_state.footprint_editors.get_mut(path).unwrap();
    editor.draft.file.footprints[index].description = description.into();
    editor.mark_dirty();
}

/// Another program rewrites the symbols at `indices` on disk; returns the
/// bytes it left there.
fn another_program_changes_symbols(path: &Path, indices: &[usize]) -> Vec<u8> {
    let mut theirs = on_disk_symbols(path);
    for &index in indices {
        theirs.symbols[index].description = "written by another program".into();
    }
    std::fs::write(path, theirs.to_toml_string().unwrap()).unwrap();
    std::fs::read(path).unwrap()
}

fn another_program_changes_footprints(path: &Path, indices: &[usize]) -> Vec<u8> {
    let mut theirs = on_disk_footprints(path);
    for &index in indices {
        theirs.footprints[index].description = "written by another program".into();
    }
    std::fs::write(path, theirs.to_toml_string().unwrap()).unwrap();
    std::fs::read(path).unwrap()
}

fn settle(app: &mut Signex, message: Message) {
    crate::settle_support::settle(app, message);
}

/// Ctrl+S on the active tab.
fn save(app: &mut Signex) {
    settle(app, Message::File(FileMsg::Save));
}

/// File ▸ Save As of the editor at `path` onto `path` itself.
fn save_as_onto_own_file(app: &mut Signex, path: &Path) {
    save_as_onto(app, path, path);
}

fn save_as_onto(app: &mut Signex, from: &Path, to: &Path) {
    settle(
        app,
        Message::File(FileMsg::SavePrimitiveAs {
            from_path: from.to_path_buf(),
            to_path: to.to_path_buf(),
        }),
    );
}

/// The File Changed on Disk card, as one en-US line, when it is up.
fn conflict_card(app: &Signex) -> Option<String> {
    let notice = app.document_view.error_notice.as_ref()?;
    notice.action.as_ref()?;
    Some(notice.detail_line_en_us())
}

fn logged(needles: &[&str]) -> bool {
    signex_app::diagnostics::recent_entries()
        .iter()
        .any(|e| needles.iter().all(|n| e.message.contains(n)))
}

/// A symbol file with its first symbol changed both in the editor and by
/// another program, saved once with Ctrl+S: the card is up.
fn symbol_conflict(tmp: &TempDir) -> (Signex, PathBuf, Vec<u8>) {
    let path = tmp.path().join("pair.snxsym");
    two_symbol_file(&path);
    let (mut app, _t) = Signex::new();
    open_symbol(&mut app, &path);
    let theirs = another_program_changes_symbols(&path, &[0, 1]);
    edit_symbol(&mut app, &path, 0, "edited here");
    save(&mut app);
    (app, path, theirs)
}

fn footprint_conflict(tmp: &TempDir) -> (Signex, PathBuf, Vec<u8>) {
    let path = tmp.path().join("pair.snxfpt");
    two_footprint_file(&path);
    let (mut app, _t) = Signex::new();
    open_footprint(&mut app, &path);
    let theirs = another_program_changes_footprints(&path, &[0, 1]);
    edit_footprint(&mut app, &path, 0, "edited here");
    save(&mut app);
    (app, path, theirs)
}

#[test]
fn ctrl_s_over_a_symbol_another_program_changed_writes_nothing_and_shows_the_card() {
    let _ = signex_app::diagnostics::init_logging();
    let tmp = TempDir::new().unwrap();
    let (mut app, path, theirs) = symbol_conflict(&tmp);

    assert_eq!(std::fs::read(&path).unwrap(), theirs, "nothing was written");
    let card = conflict_card(&app).expect("the card is up");
    assert!(
        card.contains("Amp3197 in pair.snxsym changed on disk"),
        "{card}"
    );
    assert!(app.document_state.is_document_dirty(&path));
    let editor = &app.document_state.symbol_editors[&path];
    assert_eq!(editor.draft.file.symbols[0].description, "edited here");
    assert!(logged(&["[save] Amp3197 in pair.snxsym changed on disk"]));

    // While the card is open a second Ctrl+S still writes nothing.
    save(&mut app);
    assert_eq!(std::fs::read(&path).unwrap(), theirs);
    assert!(app.document_state.is_document_dirty(&path));
}

#[test]
fn save_as_onto_its_own_file_over_a_changed_symbol_writes_nothing_and_shows_the_card() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("pair.snxsym");
    two_symbol_file(&path);
    let (mut app, _t) = Signex::new();
    open_symbol(&mut app, &path);
    let theirs = another_program_changes_symbols(&path, &[0]);
    edit_symbol(&mut app, &path, 0, "edited here");

    save_as_onto_own_file(&mut app, &path);

    assert_eq!(std::fs::read(&path).unwrap(), theirs, "nothing was written");
    assert!(conflict_card(&app).is_some_and(|card| card.contains("Amp3197")));
    let ds = &app.document_state;
    assert!(ds.symbol_editors.contains_key(&path), "no re-key");
    assert_eq!(ds.tabs[0].path, path);
    assert!(ds.is_document_dirty(&path));
}

/// Save As onto another spelling of the editor's own file (letter case, or
/// a `.` segment) is still its own file: the merge path runs and the card
/// shows; the whole container is never replaced (#3197).
#[test]
fn save_as_onto_its_own_file_spelled_otherwise_writes_nothing_and_shows_the_card() {
    for spelling in ["PAIR.snxsym", "./pair.snxsym"] {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("pair.snxsym");
        two_symbol_file(&path);
        let (mut app, _t) = Signex::new();
        open_symbol(&mut app, &path);
        let theirs = another_program_changes_symbols(&path, &[1]);
        edit_symbol(&mut app, &path, 0, "edited here");
        let other = tmp.path().join(spelling);

        save_as_onto(&mut app, &path, &other);

        let file = on_disk_symbols(&path);
        assert_eq!(
            file.symbols[1].description, "written by another program",
            "{spelling}: the sibling change survives"
        );
        assert_ne!(std::fs::read(&path).unwrap(), theirs, "{spelling}: merged");
        assert!(
            app.document_state.symbol_editors.contains_key(&path),
            "{spelling}: no re-key"
        );
    }
}

/// Caner (2026-11-29): every spelling of the editor's own file counts as it,
/// on any volume, decided or not: a `.` segment, a `..` back out of a
/// subfolder, and the NFD spelling of an NFC name. Each Save As over a symbol
/// another program also changed writes nothing and shows the card naming it.
#[test]
fn save_as_onto_any_spelling_of_its_own_file_over_a_changed_symbol_shows_the_card() {
    let nfc = "Par\u{e9}.snxsym";
    let nfd = "Pare\u{301}.snxsym";
    for (name, spelling) in [
        ("pair.snxsym", "./pair.snxsym"),
        ("pair.snxsym", "sub/../pair.snxsym"),
        (nfc, nfd),
    ] {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir(tmp.path().join("sub")).unwrap();
        let path = tmp.path().join(name);
        two_symbol_file(&path);
        let (mut app, _t) = Signex::new();
        open_symbol(&mut app, &path);
        let theirs = another_program_changes_symbols(&path, &[0]);
        edit_symbol(&mut app, &path, 0, "edited here");

        save_as_onto(&mut app, &path, &tmp.path().join(spelling));

        assert_eq!(
            std::fs::read(&path).unwrap(),
            theirs,
            "{spelling}: nothing was written"
        );
        assert!(
            conflict_card(&app).is_some_and(|card| card.contains("Amp3197")),
            "{spelling}: the card names the symbol"
        );
        let ds = &app.document_state;
        assert!(
            ds.symbol_editors.contains_key(&path),
            "{spelling}: no re-key"
        );
        assert!(ds.is_document_dirty(&path), "{spelling}: still modified");
    }
}

#[test]
fn overwrite_writes_the_editors_symbol_and_keeps_the_other_programs_sibling_change() {
    let _ = signex_app::diagnostics::init_logging();
    let tmp = TempDir::new().unwrap();
    let (mut app, path, _theirs) = symbol_conflict(&tmp);

    settle(
        &mut app,
        Message::Overlay(OverlayMsg::DiskConflictOverwriteChosen),
    );

    let file = on_disk_symbols(&path);
    assert_eq!(file.symbols[0].description, "edited here");
    assert_eq!(file.symbols[1].description, "written by another program");
    assert!(!app.document_state.is_document_dirty(&path));
    assert!(conflict_card(&app).is_none());
    assert!(logged(&[
        "this save replaced another window's change to Amp3197:"
    ]));
}

#[test]
fn reload_takes_the_symbol_file_into_the_editor_and_leaves_the_disk_alone() {
    let tmp = TempDir::new().unwrap();
    let (mut app, path, theirs) = symbol_conflict(&tmp);

    settle(
        &mut app,
        Message::Overlay(OverlayMsg::DiskConflictReloadChosen),
    );

    assert_eq!(std::fs::read(&path).unwrap(), theirs);
    let editor = &app.document_state.symbol_editors[&path];
    let descriptions: Vec<&str> = editor
        .draft
        .file
        .symbols
        .iter()
        .map(|symbol| symbol.description.as_str())
        .collect();
    assert_eq!(descriptions, ["written by another program"; 2]);
    assert_eq!(editor.draft.history.undo_len(), 0, "a fresh history");
    assert!(!app.document_state.is_document_dirty(&path));
    assert!(conflict_card(&app).is_none());
    // The next save of an edit compares with the reloaded file.
    edit_symbol(&mut app, &path, 1, "after the reload");
    save(&mut app);
    assert_eq!(
        on_disk_symbols(&path).symbols[1].description,
        "after the reload"
    );
    assert!(conflict_card(&app).is_none());
}

/// The card's third choice: Save As… to a new file writes the editor there
/// and leaves the changed file as it is.
#[test]
fn save_as_from_the_card_writes_a_new_file_and_leaves_the_changed_one() {
    let tmp = TempDir::new().unwrap();
    let (mut app, path, theirs) = symbol_conflict(&tmp);
    let copy = tmp.path().join("mine.snxsym");

    settle(
        &mut app,
        Message::File(FileMsg::DiskConflictSaveAsPicked {
            conflicted: path.clone(),
            picked: Box::new(FileMsg::SavePrimitiveAs {
                from_path: path.clone(),
                to_path: copy.clone(),
            }),
            same_on_disk: false,
        }),
    );

    assert_eq!(std::fs::read(&path).unwrap(), theirs);
    assert_eq!(on_disk_symbols(&copy).symbols[0].description, "edited here");
}

/// A pick of the changed file itself from the card's Save As… writes nothing
/// and brings the card back, as for a sheet.
#[test]
fn save_as_from_the_card_onto_the_changed_symbol_file_writes_nothing() {
    let tmp = TempDir::new().unwrap();
    let (mut app, path, theirs) = symbol_conflict(&tmp);
    app.document_view.error_notice = None;

    settle(
        &mut app,
        Message::File(FileMsg::DiskConflictSaveAsPicked {
            conflicted: path.clone(),
            picked: Box::new(FileMsg::SavePrimitiveAs {
                from_path: path.clone(),
                to_path: path.clone(),
            }),
            same_on_disk: true,
        }),
    );

    assert_eq!(std::fs::read(&path).unwrap(), theirs);
    assert!(conflict_card(&app).is_some());
}

#[test]
fn a_sibling_symbol_changed_on_disk_still_merges_with_no_card() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("pair.snxsym");
    two_symbol_file(&path);
    let (mut app, _t) = Signex::new();
    open_symbol(&mut app, &path);
    another_program_changes_symbols(&path, &[1]);
    edit_symbol(&mut app, &path, 0, "edited here");

    save(&mut app);

    let file = on_disk_symbols(&path);
    assert_eq!(file.symbols[0].description, "edited here");
    assert_eq!(file.symbols[1].description, "written by another program");
    assert!(conflict_card(&app).is_none());
    assert!(!app.document_state.is_document_dirty(&path));
}

#[test]
fn another_documents_save_writes_while_the_card_is_open() {
    let tmp = TempDir::new().unwrap();
    let (mut app, path, theirs) = symbol_conflict(&tmp);
    let other = tmp.path().join("other.snxsym");
    two_symbol_file(&other);
    open_symbol(&mut app, &other);
    edit_symbol(&mut app, &other, 0, "saved beside the card");

    save(&mut app);

    assert_eq!(
        on_disk_symbols(&other).symbols[0].description,
        "saved beside the card"
    );
    assert!(!app.document_state.is_document_dirty(&other));
    assert_eq!(std::fs::read(&path).unwrap(), theirs);
    assert!(conflict_card(&app).is_some(), "the card stays");
}

#[test]
fn ctrl_s_over_a_footprint_another_program_changed_writes_nothing_and_shows_the_card() {
    let tmp = TempDir::new().unwrap();
    let (mut app, path, theirs) = footprint_conflict(&tmp);

    assert_eq!(std::fs::read(&path).unwrap(), theirs, "nothing was written");
    let card = conflict_card(&app).expect("the card is up");
    assert!(
        card.contains("Pad3197 in pair.snxfpt changed on disk"),
        "{card}"
    );
    assert!(app.document_state.is_document_dirty(&path));
    save(&mut app);
    assert_eq!(std::fs::read(&path).unwrap(), theirs);
}

#[test]
fn save_as_onto_its_own_file_over_a_changed_footprint_writes_nothing_and_shows_the_card() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("pair.snxfpt");
    two_footprint_file(&path);
    let (mut app, _t) = Signex::new();
    open_footprint(&mut app, &path);
    let theirs = another_program_changes_footprints(&path, &[0]);
    edit_footprint(&mut app, &path, 0, "edited here");

    save_as_onto_own_file(&mut app, &path);

    assert_eq!(std::fs::read(&path).unwrap(), theirs);
    assert!(conflict_card(&app).is_some_and(|card| card.contains("Pad3197")));
    assert!(app.document_state.footprint_editors.contains_key(&path));
    assert!(app.document_state.is_document_dirty(&path));
}

/// The footprint half of the other-spelling Save As (#3197): the editor's
/// own file in another letter case still merges and raises the card.
#[test]
fn save_as_onto_its_own_footprint_file_in_another_case_writes_nothing_and_shows_the_card() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("pair.snxfpt");
    two_footprint_file(&path);
    let (mut app, _t) = Signex::new();
    open_footprint(&mut app, &path);
    let theirs = another_program_changes_footprints(&path, &[0]);
    edit_footprint(&mut app, &path, 0, "edited here");

    save_as_onto(&mut app, &path, &tmp.path().join("PAIR.SNXFPT"));

    assert_eq!(std::fs::read(&path).unwrap(), theirs, "nothing was written");
    assert!(conflict_card(&app).is_some_and(|card| card.contains("Pad3197")));
    assert!(app.document_state.footprint_editors.contains_key(&path));
}

#[test]
fn overwrite_writes_the_editors_footprint_and_keeps_the_other_programs_sibling_change() {
    let tmp = TempDir::new().unwrap();
    let (mut app, path, _theirs) = footprint_conflict(&tmp);

    settle(
        &mut app,
        Message::Overlay(OverlayMsg::DiskConflictOverwriteChosen),
    );

    let file = on_disk_footprints(&path);
    assert_eq!(file.footprints[0].description, "edited here");
    assert_eq!(file.footprints[1].description, "written by another program");
    assert!(!app.document_state.is_document_dirty(&path));
}

#[test]
fn reload_takes_the_footprint_file_into_the_editor_and_leaves_the_disk_alone() {
    let tmp = TempDir::new().unwrap();
    let (mut app, path, theirs) = footprint_conflict(&tmp);

    settle(
        &mut app,
        Message::Overlay(OverlayMsg::DiskConflictReloadChosen),
    );

    assert_eq!(std::fs::read(&path).unwrap(), theirs);
    let editor = &app.document_state.footprint_editors[&path];
    assert_eq!(
        editor.draft.file.footprints[0].description,
        "written by another program"
    );
    assert_eq!(editor.draft.history.undo_len(), 0, "a fresh history");
    assert!(!app.document_state.is_document_dirty(&path));
}

#[test]
fn a_sibling_footprint_changed_on_disk_still_merges_with_no_card() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("pair.snxfpt");
    two_footprint_file(&path);
    let (mut app, _t) = Signex::new();
    open_footprint(&mut app, &path);
    another_program_changes_footprints(&path, &[1]);
    edit_footprint(&mut app, &path, 0, "edited here");

    save_as_onto_own_file(&mut app, &path);

    let file = on_disk_footprints(&path);
    assert_eq!(file.footprints[0].description, "edited here");
    assert_eq!(file.footprints[1].description, "written by another program");
    assert!(conflict_card(&app).is_none());
}
