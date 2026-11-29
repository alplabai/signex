//! #1843 — the Close Library prompt lists the library's dirty symbol and
//! footprint editors, and Save All / Discard All act on them.

use super::*;
use crate::app::{SymbolDocument, TabInfo, TabKind};
use crate::library::messages::CloseLibraryChoice;

pub(super) fn send(f: &mut Fixture, msg: LibraryMessage) {
    let task = f.app.update(Message::Library(msg));
    run_task(&mut f.app, task);
}

/// A dirty symbol editor (with its tab) at `path`.
pub(super) fn open_dirty_symbol(f: &mut Fixture, path: &std::path::Path) {
    let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("Sym1"));
    f.app.document_state.symbol_editors.insert(
        path.to_path_buf(),
        SymbolDocument::new(path.to_path_buf(), file),
    );
    f.app.document_state.tabs.push(TabInfo {
        title: "Sym1".into(),
        path: path.to_path_buf(),
        project_id: None,
        kind: TabKind::SymbolEditor(path.to_path_buf()),
    });
    f.app.document_state.mark_document_dirty(path);
}

pub(super) fn symbol_in_library(f: &Fixture, name: &str) -> PathBuf {
    f.file.parent().unwrap().join("symbols").join(name)
}

pub(super) fn request_close(f: &mut Fixture) {
    send(f, LibraryMessage::CloseLibrary(f.file.clone()));
}

#[test]
fn a_dirty_symbol_alone_raises_the_close_prompt() {
    let mut f = fixture();
    let symbol = symbol_in_library(&f, "s.snxsym");
    open_dirty_symbol(&mut f, &symbol);

    request_close(&mut f);

    let confirm = f.app.library.close_library_confirm.as_ref().expect("asked");
    assert_eq!(confirm.dirty_paths, vec![symbol]);
    assert!(f.app.library.library_at(&f.file).is_some(), "still mounted");
}

#[test]
fn the_prompt_lists_only_this_librarys_symbols() {
    let mut f = fixture();
    let mine = symbol_in_library(&f, "mine.snxsym");
    let other = f._dir.path().join("elsewhere").join("other.snxsym");
    open_dirty_symbol(&mut f, &mine);
    open_dirty_symbol(&mut f, &other);

    request_close(&mut f);

    let confirm = f.app.library.close_library_confirm.as_ref().expect("asked");
    assert_eq!(confirm.dirty_paths, vec![mine]);
}

#[test]
fn save_all_writes_the_dirty_symbol_and_closes_the_library() {
    let mut f = fixture();
    let symbol = symbol_in_library(&f, "s.snxsym");
    std::fs::create_dir_all(symbol.parent().unwrap()).unwrap();
    open_dirty_symbol(&mut f, &symbol);
    request_close(&mut f);

    send(
        &mut f,
        LibraryMessage::CloseLibraryConfirm(CloseLibraryChoice::SaveAll),
    );

    assert!(symbol.exists(), "Save All must write the .snxsym");
    assert!(!f.app.document_state.is_document_dirty(&symbol));
    assert!(f.app.library.library_at(&f.file).is_none(), "closed");
}

#[test]
fn discard_all_drops_the_dirty_symbol_and_its_tab() {
    let mut f = fixture();
    let symbol = symbol_in_library(&f, "s.snxsym");
    open_dirty_symbol(&mut f, &symbol);
    request_close(&mut f);

    send(
        &mut f,
        LibraryMessage::CloseLibraryConfirm(CloseLibraryChoice::DiscardAll),
    );

    assert!(!f.app.document_state.is_document_dirty(&symbol));
    assert!(!f.app.document_state.symbol_editors.contains_key(&symbol));
    assert!(f.app.document_state.tabs.iter().all(|t| t.path != symbol));
    assert!(!symbol.exists(), "nothing was written");
    assert!(f.app.library.library_at(&f.file).is_none(), "closed");
}

#[test]
fn a_symbol_and_a_row_are_both_listed_and_both_discarded() {
    let mut f = fixture();
    let symbol = symbol_in_library(&f, "s.snxsym");
    open_dirty_symbol(&mut f, &symbol);
    let open_row = LibraryMessage::OpenComponentRow {
        library_path: f.file.clone(),
        table: TABLE.into(),
        row_id: f.rows[0],
    };
    send(&mut f, open_row);
    let address = f.address(0);
    f.app.library.row_editor_mut(&address).unwrap().draft.dirty = true;

    request_close(&mut f);
    let confirm = f.app.library.close_library_confirm.as_ref().expect("asked");
    assert_eq!(confirm.dirty_editors, vec![address]);
    assert_eq!(confirm.dirty_paths, vec![symbol.clone()]);

    send(
        &mut f,
        LibraryMessage::CloseLibraryConfirm(CloseLibraryChoice::DiscardAll),
    );
    assert!(!f.app.document_state.is_document_dirty(&symbol));
    assert!(f.app.library.row_drafts.is_empty());
}

/// A second library mounted in a subfolder of the fixture's library folder
/// (display entry only; nothing is written through it).
fn mount_nested_library(f: &mut Fixture) -> PathBuf {
    let root = f.file.parent().unwrap().join("vendor").join("V.snxlib");
    mount_library_at(f, root)
}

/// A display-only mount of a library at `root`.
pub(super) fn mount_library_at(f: &mut Fixture, root: PathBuf) -> PathBuf {
    f.app.library.open_libraries.push(OpenLibrary {
        root: root.clone(),
        display_name: "V".into(),
        library_id: Uuid::now_v7(),
        tables: std::collections::HashMap::new(),
        cached_components: Vec::new(),
        cached_symbols: Vec::new(),
        cached_footprints: Vec::new(),
        cached_sims: Vec::new(),
        cached_classes: Vec::new(),
        observed_stamp: None,
        dangling: Default::default(),
        own_edit_stamp: None,
        display: LibraryDisplaySettings::default(),
        pricing: Default::default(),
        alternate_supply: Default::default(),
        provenance: Default::default(),
    });
    root
}

fn nested_symbol(f: &Fixture) -> PathBuf {
    f.file
        .parent()
        .unwrap()
        .join("vendor")
        .join("symbols")
        .join("x.snxsym")
}

#[test]
fn closing_the_nested_library_prompts_for_its_own_draft() {
    let mut f = fixture();
    let nested = mount_nested_library(&mut f);
    let symbol = nested_symbol(&f);
    open_dirty_symbol(&mut f, &symbol);

    send(&mut f, LibraryMessage::CloseLibrary(nested));

    let confirm = f
        .app
        .library
        .close_library_confirm
        .as_ref()
        .expect("the nested library owns the draft, so closing it asks");
    assert_eq!(confirm.dirty_paths, vec![symbol]);
}

#[test]
fn closing_the_outer_library_does_not_offer_the_nested_librarys_draft() {
    let mut f = fixture();
    let _nested = mount_nested_library(&mut f);
    let symbol = nested_symbol(&f);
    open_dirty_symbol(&mut f, &symbol);

    request_close(&mut f);

    assert!(
        f.app.library.close_library_confirm.is_none(),
        "the draft is the nested library's, not the outer one's"
    );
    assert!(
        f.app.document_state.is_document_dirty(&symbol),
        "the draft is untouched"
    );
}

#[test]
fn discard_all_asks_again_when_a_draft_became_dirty_behind_the_prompt() {
    let mut f = fixture();
    let first = symbol_in_library(&f, "first.snxsym");
    open_dirty_symbol(&mut f, &first);
    request_close(&mut f);
    let second = symbol_in_library(&f, "second.snxsym");
    open_dirty_symbol(&mut f, &second);

    send(
        &mut f,
        LibraryMessage::CloseLibraryConfirm(CloseLibraryChoice::DiscardAll),
    );

    assert!(
        f.app.document_state.is_document_dirty(&first),
        "nothing discarded"
    );
    assert!(f.app.document_state.is_document_dirty(&second));
    let confirm = f
        .app
        .library
        .close_library_confirm
        .as_ref()
        .expect("asked again");
    assert_eq!(confirm.dirty_paths, vec![first, second]);
    assert!(f.app.library.library_at(&f.file).is_some(), "still mounted");
}

#[test]
fn drafts_are_labelled_by_their_path_in_the_library() {
    use crate::library::close_prompt::dirty_path_label;
    let dir = std::path::Path::new("/w/Lib");
    let nested = dir.join("vendor").join("symbols").join("s.snxsym");
    let plain = dir.join("symbols").join("s.snxsym");
    assert_eq!(
        dirty_path_label(&nested, Some(dir)),
        "vendor/symbols/s.snxsym"
    );
    assert_eq!(dirty_path_label(&plain, Some(dir)), "symbols/s.snxsym");
    assert_eq!(dirty_path_label(&plain, None), "s.snxsym");
}

/// One library listed by an open project under another spelling of its path
/// (`<dir>/proj/../Lib.snxlib`) is still one library: Close Library asks.
#[test]
fn one_library_under_two_spellings_still_owns_its_draft() {
    use signex_types::project::{LibraryEntry, LibraryEntryKind};
    let mut f = fixture();
    let dir = f.file.parent().unwrap().to_path_buf();
    let mut workspace = crate::app::handlers::menu::export::tests::app_workspace(
        &dir.join("proj").to_string_lossy(),
        &[],
    );
    let mut project = workspace.document_state.projects.remove(0);
    project.data.libraries.push(LibraryEntry {
        path: PathBuf::from("..").join("Lib.snxlib"),
        kind: LibraryEntryKind::ProjectLocal,
        library_id: None,
        unknown: Default::default(),
    });
    f.app.document_state.projects.push(project);
    let symbol = symbol_in_library(&f, "s.snxsym");
    open_dirty_symbol(&mut f, &symbol);

    request_close(&mut f);

    let confirm = f.app.library.close_library_confirm.as_ref().expect("asked");
    assert_eq!(confirm.dirty_paths, vec![symbol]);
}

/// Two libraries in one folder: the draft in that folder is listed by Close
/// Library of EITHER one, so neither close drops it unseen.
#[test]
fn libraries_sharing_a_folder_each_list_the_shared_draft() {
    let mut f = fixture();
    let other = f.file.parent().unwrap().join("Other.snxlib");
    let sibling = mount_library_at(&mut f, other);
    let symbol = symbol_in_library(&f, "s.snxsym");
    open_dirty_symbol(&mut f, &symbol);

    request_close(&mut f);
    let confirm = f.app.library.close_library_confirm.take().expect("asked");
    assert_eq!(confirm.dirty_paths, vec![symbol.clone()]);

    send(&mut f, LibraryMessage::CloseLibrary(sibling));
    let confirm = f.app.library.close_library_confirm.as_ref().expect("asked");
    assert_eq!(confirm.dirty_paths, vec![symbol]);
}

/// #1916: a library mounted under a `..` spelling still saves a draft
/// opened under the plain spelling.
#[test]
fn a_draft_saves_when_its_library_is_mounted_under_another_spelling() {
    let mut f = fixture();
    let dir = f.file.parent().unwrap().to_path_buf();
    std::fs::create_dir_all(dir.join("proj")).unwrap();
    let spelled = dir
        .join("proj")
        .join("..")
        .join(f.file.file_name().unwrap());
    let file = f.file.clone();
    f.app
        .library
        .open_libraries
        .iter_mut()
        .find(|lib| lib.root == file)
        .unwrap()
        .root = spelled;
    let symbol = symbol_in_library(&f, "s.snxsym");
    std::fs::create_dir_all(symbol.parent().unwrap()).unwrap();
    open_dirty_symbol(&mut f, &symbol);

    let saved = f.app.save_primitive_tab_blocking(&symbol);
    assert!(saved.is_ok(), "save failed: {saved:?}");
    assert!(symbol.exists());
}

/// The Close Library prompt and the save must agree on a draft's library:
/// a draft the prompt lists as this library's is saved through it.
#[test]
fn the_close_prompt_and_the_save_agree_on_a_drafts_library() {
    let mut f = fixture();
    let dir = f.file.parent().unwrap().to_path_buf();
    let other_case = dir
        .parent()
        .unwrap()
        .join(dir.file_name().unwrap().to_string_lossy().to_uppercase());
    let symbol = other_case.join("symbols").join("s.snxsym");
    open_dirty_symbol(&mut f, &symbol);

    request_close(&mut f);

    let listed = f
        .app
        .library
        .close_library_confirm
        .as_ref()
        .is_some_and(|c| c.dirty_paths.contains(&symbol));
    let target = f
        .app
        .library
        .write_target_library(&symbol, f.app.identity_fold_for(&symbol))
        .map(|l| l.root.clone());
    assert_eq!(
        listed,
        target.is_some(),
        "Close Library lists the draft as this library's: {listed}; the save routes it through: {target:?}"
    );
}

/// Two distinct folders that differ only in case, with the volume's case
/// rule still undecided (identity assumes they are one): a draft in the
/// second must land in its own file, never in the library folder's file of
/// the same name.
#[cfg(unix)]
#[test]
fn a_case_variant_folder_keeps_its_own_file_when_the_volume_is_case_sensitive() {
    let mut f = fixture();
    let dir = f.file.parent().unwrap().to_path_buf();
    let other = dir
        .parent()
        .unwrap()
        .join(dir.file_name().unwrap().to_string_lossy().to_uppercase());
    std::fs::create_dir_all(other.join("symbols")).unwrap();
    if other.canonicalize().unwrap() == dir.canonicalize().unwrap() {
        return; // a case-insensitive volume: one folder, nothing to tell apart
    }
    let library_file = symbol_in_library(&f, "s.snxsym");
    std::fs::create_dir_all(library_file.parent().unwrap()).unwrap();
    std::fs::write(&library_file, "library original").unwrap();
    let symbol = other.join("symbols").join("s.snxsym");
    open_dirty_symbol(&mut f, &symbol);

    let saved = f.app.save_primitive_tab_blocking(&symbol);

    assert!(symbol.exists(), "the draft's own file was saved: {saved:?}");
    assert_eq!(
        std::fs::read_to_string(&library_file).unwrap(),
        "library original",
        "the other folder's file must not be touched"
    );
}

/// `link/..` after a symlink: the kernel resolves `..` from the link target,
/// so the lexical rebase names another folder than the draft's.
#[cfg(unix)]
#[test]
fn a_dotdot_after_a_symlink_keeps_the_drafts_own_file() {
    let mut f = fixture();
    let dir = f.file.parent().unwrap().to_path_buf();
    let elsewhere = dir.join("elsewhere").join("deep");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, dir.join("link")).unwrap();
    // Lexically `<dir>/link/..` is `<dir>`; on disk it is `<dir>/elsewhere`.
    let spelled = dir
        .join("link")
        .join("..")
        .join(f.file.file_name().unwrap());
    let file = f.file.clone();
    f.app
        .library
        .open_libraries
        .iter_mut()
        .find(|lib| lib.root == file)
        .unwrap()
        .root = spelled;
    let library_file = symbol_in_library(&f, "s.snxsym");
    std::fs::create_dir_all(library_file.parent().unwrap()).unwrap();
    std::fs::create_dir_all(dir.join("elsewhere").join("symbols")).unwrap();
    let wrong = dir.join("elsewhere").join("symbols").join("s.snxsym");
    std::fs::write(&wrong, "other library original").unwrap();
    open_dirty_symbol(&mut f, &library_file);

    let saved = f.app.save_primitive_tab_blocking(&library_file);

    assert!(
        library_file.exists(),
        "the draft's own file was saved: {saved:?}"
    );
    assert_eq!(
        std::fs::read_to_string(&wrong).unwrap(),
        "other library original"
    );
}

/// A project-listed `.snxsym` in a folder that two libraries share is held
/// by a library, so it is not offered as a loose symbol to copy.
#[test]
fn a_symbol_in_a_folder_two_libraries_share_is_not_loose() {
    use signex_types::project::{LibraryEntry, LibraryEntryKind};
    let mut f = fixture();
    let dir = f.file.parent().unwrap().to_path_buf();
    let other = dir.join("Other.snxlib");
    mount_library_at(&mut f, other);
    let mut workspace = crate::app::handlers::menu::export::tests::app_workspace(
        &dir.join("proj").to_string_lossy(),
        &[],
    );
    let mut project = workspace.document_state.projects.remove(0);
    let entry = |path: PathBuf| LibraryEntry {
        path,
        kind: LibraryEntryKind::ProjectLocal,
        library_id: None,
        unknown: Default::default(),
    };
    project
        .data
        .libraries
        .push(entry(dir.join("shared.snxsym")));
    project
        .data
        .libraries
        .push(entry(dir.join("..").join("loose.snxsym")));
    f.app.document_state.projects.push(project);

    let loose = f.app.loose_symbol_candidates();

    assert_eq!(loose.len(), 1, "{loose:?}");
    assert!(loose[0].ends_with("loose.snxsym"), "{loose:?}");
}
