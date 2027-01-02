//! A History restore by kind of file: a sheet, a board and a block diagram go
//! through the document store and move the baseline their saves compare with;
//! a symbol, a footprint and a library keep the library's own writer, which
//! is admitted, claimed and committed for the subject that asked and records
//! no baseline (write-ledger.md, B8). Every kind parses the version first and
//! replaces only what the app knows the file to hold.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};
use signex_library::{
    FORMAT_TOKEN, FootprintFile, FpGrid, LibraryFile, LibrarySection, SnxlibManifest,
};

use super::restore_commit_tests::{
    commit_revision, finish_restore, footprint_text, open_editor, symbol_text,
};
use super::save_async_tests::empty_board;
use super::save_port_tests::{Scene, open_sheet, scene, with_tab};
use super::save_unbound_tests::refused_scene;
use crate::app::handlers::menu::export::settle;
use crate::app::state::NoticeAction;
use crate::app::state::document_kinds::in_reverse_order;
use crate::app::{Message, OverlayMsg, Signex, TabInfo, TabKind};
use crate::library::messages::LibraryMessage;
use crate::persist::ContentHash;

const DCDC: &str =
    include_str!("../../../../../signex-types/tests/corpus/block_diagram/dcdc-buck.snxblk");

/// Two committed versions of `name` in the scene's project: the sha of the
/// first, and the file that holds the second.
fn two_versions(s: &mut Scene, name: &str, first: &str, second: &str) -> (String, PathBuf) {
    s.app.document_state.projects[0].data.enable_git = true;
    let path = s.dir.path().join(name);
    let sha = commit_revision(s.dir.path(), &path, first);
    commit_revision(s.dir.path(), &path, second);
    (sha, path)
}

fn on_disk(path: &PathBuf) -> String {
    std::fs::read_to_string(path).expect("the file")
}

/// The diagram's scene: `first` and the diagram now open.
fn diagram_scene(first: &str) -> (Scene, String, PathBuf) {
    let mut s = scene();
    let (sha, path) = two_versions(&mut s, "dcdc.snxblk", first, DCDC);
    let task = s.app.open_block_diagram_file(path.clone());
    settle(&mut s.app, task);
    let tab = (s.app.document_state.tabs.iter()).position(|tab| tab.path == path);
    s.app.document_state.active_tab = tab.expect("the diagram has a tab");
    (s, sha, path)
}

#[test]
fn a_block_diagrams_restore_goes_through_the_store() {
    let first = DCDC.replacen("name = \"Power In\"", "name = \"Power Input\"", 1);
    let (mut s, sha, path) = diagram_scene(&first);
    let task = s.app.click_restore_on_listed_history(&sha);
    settle(&mut s.app, task);

    assert_eq!(s.writes(), 1, "the store wrote it");
    assert_eq!(on_disk(&path), first);
    let editor = &s.app.document_state.block_diagrams.editors[&path];
    let shown = editor
        .diagram
        .blocks
        .iter()
        .any(|b| b.name == "Power Input");
    assert!(shown, "the diagram follows its file");
    assert!(!s.app.document_state.is_document_dirty(&path));
}

/// A version that is no block diagram replaces neither the file nor the open
/// diagram.
#[test]
fn a_diagram_version_that_does_not_parse_is_not_restored() {
    let (mut s, sha, path) = diagram_scene("not a block diagram\n");
    let task = s.app.click_restore_on_listed_history(&sha);
    settle(&mut s.app, task);

    assert_eq!(on_disk(&path), DCDC);
    let open = &s.app.document_state.block_diagrams.editors;
    assert!(open.contains_key(&path), "the diagram stays open");
    assert!(s.app.document_view.error_notice.is_some(), "it is said");
}

/// The diagram's text with its first block named `name`.
fn named(name: &str) -> String {
    DCDC.replacen("name = \"Power In\"", &format!("name = \"{name}\""), 1)
}

/// A restore over a file another program changed, up to the card it raises.
fn restore_over_an_outside_change() -> (Scene, PathBuf) {
    let (mut s, sha, path) = diagram_scene(&named("Restored"));
    std::fs::write(&path, named("Theirs")).expect("an outside change");
    let task = s.app.click_restore_on_listed_history(&sha);
    settle(&mut s.app, task);

    assert_eq!(on_disk(&path), named("Theirs"), "nothing was restored");
    let card = s.app.document_view.error_notice.as_ref().expect("a card");
    let asks =
        matches!(&card.action, Some(NoticeAction::DiskChanged { path: p, .. }) if *p == path);
    assert!(asks, "{card:?}");
    (s, path)
}

fn choose(s: &mut Scene, choice: OverlayMsg) {
    let task = s.app.update(Message::Overlay(choice));
    settle(&mut s.app, task);
}

/// Whether the open diagram at `path` has a block named `name`.
fn shows(app: &Signex, path: &PathBuf, name: &str) -> bool {
    let editor = &app.document_state.block_diagrams.editors[path];
    editor.diagram.blocks.iter().any(|block| block.name == name)
}

/// The card's Overwrite writes the open diagram over the version it asked
/// about.
#[test]
fn overwrite_after_a_refused_diagram_restore_keeps_the_open_diagram() {
    let (mut s, path) = restore_over_an_outside_change();
    choose(&mut s, OverlayMsg::DiskConflictOverwriteChosen);

    assert!(on_disk(&path).contains("\"Power In\""));
    assert!(!on_disk(&path).contains("\"Theirs\""));
    assert!(shows(&s.app, &path, "Power In"));
    assert!(!s.app.document_state.is_document_dirty(&path));
    assert!(s.app.document_view.error_notice.is_none());
}

/// The card's Reload takes the file as it is, and the next save of it lands.
#[test]
fn reload_after_a_refused_diagram_restore_takes_the_file() {
    let (mut s, path) = restore_over_an_outside_change();
    choose(&mut s, OverlayMsg::DiskConflictReloadChosen);

    assert_eq!(on_disk(&path), named("Theirs"));
    assert!(shows(&s.app, &path, "Theirs"));
    assert!(!s.app.document_state.is_document_dirty(&path));
    let save = s.app.begin_block_diagram_save(&path);
    settle(&mut s.app, save.expect("the save starts"));
    assert!(s.app.document_view.error_notice.is_none());
}

/// The store's answer is lost: the open diagram is kept as unsaved, a close
/// of its tab keeps it for the quit prompt, and a save of it lands.
#[test]
fn a_lost_restore_keeps_the_open_diagram_as_unsaved() {
    let (mut s, sha, path) = diagram_scene(&named("Restored"));
    s.watch.lands_then_drops.store(1, Ordering::SeqCst);
    let task = s.app.click_restore_on_listed_history(&sha);
    settle(&mut s.app, task);

    assert_eq!(on_disk(&path), named("Restored"), "unknown to the app");
    assert!(shows(&s.app, &path, "Power In"));
    assert!(s.app.document_state.is_document_dirty(&path));
    assert!(s.app.document_view.error_notice.is_some(), "it is said");

    let close = s
        .app
        .close_tab_parking_dirty(s.app.document_state.active_tab);
    settle(&mut s.app, close);
    assert!(s.app.document_state.has_dirty_documents(), "a quit asks");

    let save = s.app.begin_block_diagram_save(&path);
    settle(&mut s.app, save.expect("the save starts"));
    assert!(on_disk(&path).contains("\"Power In\""));
    assert!(!s.app.document_state.has_dirty_documents());
}

/// A symbol file of the scene's project, its second version open in a tab:
/// the sha of the first, the file, and what the first held.
fn with_symbol(s: &mut Scene) -> (String, PathBuf, String) {
    let first = symbol_text("old");
    let (sha, path) = library_file(s, "part.snxsym", &first, &symbol_text("new"));
    (sha, path, first)
}

/// Counted as saving while it runs, and committed for the agent that asked.
#[test]
fn a_symbols_restore_is_claimed_and_committed_for_the_subject_that_asked() {
    let mut s = scene();
    let (sha, path, first) = with_symbol(&mut s);
    let agent = crate::app::agent::Origin::agent(None);
    let restore = |app: &mut Signex| app.click_restore_on_listed_history(&sha);
    let task = s.app.with_origin(agent, restore);
    let is_saving = |app: &Signex| app.document_state.document_saves.is_saving(&path);
    assert!(is_saving(&s.app), "a folder rename sees it");
    finish_restore(&mut s.app, crate::persist::run_task::outputs(task));

    assert!(!is_saving(&s.app));
    assert_eq!(on_disk(&path), first);
    let commits = &s.app.document_state.version_queue.queued();
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].asked_by, Some(s.app.agent_subject()));
}

fn hash(text: &str) -> ContentHash {
    ContentHash::of(text.as_bytes())
}

fn baseline(app: &Signex, path: &Path) -> Option<ContentHash> {
    app.document_state.document_saves.baseline(path)
}

/// A version of the file `name`, one of [`LIBRARY`], that says `version`.
fn library_text(name: &str, version: &str) -> String {
    match name {
        "part.snxsym" => symbol_text(version),
        "part.snxfpt" => footprint_text(version),
        _ => {
            let library = LibrarySection {
                name: "parts".into(),
                description: Some(version.into()),
                ..Default::default()
            };
            let manifest = SnxlibManifest {
                format: FORMAT_TOKEN.into(),
                library_id: uuid::Uuid::from_u128(0x11B),
                library,
                mode: LibraryMode::default(),
                workflow: WorkflowConfig::default(),
                users: UsersConfig::default(),
                classes: Vec::new(),
            };
            let file = LibraryFile {
                manifest,
                tables: Default::default(),
                layout: Default::default(),
            };
            file.write().expect("encode")
        }
    }
}

/// The file `name`, which the library's own writer restores, opened in a tab
/// in view: the app has read what it holds.
fn open_library_file(s: &mut Scene, name: &str, path: &Path) {
    let kind = match name {
        "part.snxsym" => TabKind::SymbolEditor(path.to_path_buf()),
        "part.snxfpt" => TabKind::FootprintEditor(path.to_path_buf()),
        _ => TabKind::LibraryBrowser(path.to_path_buf()),
    };
    open_editor(&mut s.app, path, &kind);
    if matches!(kind, TabKind::LibraryBrowser(_)) {
        let opened = s.app.library.open_library(path.to_path_buf());
        opened.expect("the library opens");
        let library = s.app.library.library_at(path).expect("it is open");
        assert!(library.observed_stamp.is_some(), "its tables were read");
    }
    s.app.document_state.tabs.push(TabInfo {
        title: name.into(),
        path: path.to_path_buf(),
        project_id: None,
        kind,
    });
    s.app.document_state.active_tab = s.app.document_state.tabs.len() - 1;
}

/// The file `name`, with `first` and `second` committed and the second open:
/// the sha of `first`, and the file.
fn library_file(s: &mut Scene, name: &str, first: &str, second: &str) -> (String, PathBuf) {
    let (sha, path) = two_versions(s, name, first, second);
    open_library_file(s, name, &path);
    (sha, path)
}

/// Restore `sha` of the file in view, up to its end.
fn restore_shown(s: &mut Scene, sha: &str) {
    let task = s.app.click_restore_on_listed_history(sha);
    settle(&mut s.app, task);
}

/// What the card in view says.
fn said(app: &Signex) -> String {
    let card = app.document_view.error_notice.as_ref().expect("a card");
    card.detail_line_en_us()
}

/// Claimed while it runs, not written through the document store, and no
/// baseline is recorded: a save of these files merges with what is on disk.
#[test]
fn a_library_files_restore_is_claimed_and_records_no_baseline() {
    for name in LIBRARY {
        let mut s = scene();
        let first = library_text(name, "old");
        let (sha, path) = library_file(&mut s, name, &first, &library_text(name, "new"));
        let task = s.app.click_restore_on_listed_history(&sha);
        let is_saving = |app: &Signex| app.document_state.document_saves.is_saving(&path);
        assert!(is_saving(&s.app), "{name}: a folder rename sees it");
        finish_restore(&mut s.app, crate::persist::run_task::outputs(task));

        assert!(!is_saving(&s.app), "{name}");
        assert_eq!(on_disk(&path), first, "{name}");
        assert_eq!(s.writes(), 0, "{name}: not through the store");
        assert_eq!(baseline(&s.app, &path), None, "{name}");
    }
}

/// The version is parsed before anything is written (#4566).
#[test]
fn a_library_files_version_that_does_not_parse_is_not_restored() {
    for name in LIBRARY {
        let mut s = scene();
        let second = library_text(name, "new");
        let (sha, path) = library_file(&mut s, name, "not a library file\n", &second);
        restore_shown(&mut s, &sha);

        assert_eq!(on_disk(&path), second, "{name}");
        assert_eq!(baseline(&s.app, &path), None, "{name}");
        let said = said(&s.app);
        assert!(said.contains("could not be parsed"), "{name}: {said}");
        assert!(said.contains("left as it is"), "{name}: {said}");
    }
}

/// A file another program changed since the app read it is not the version
/// the app knows: nothing is written, and the person is told as for a sheet
/// (#4566).
#[test]
fn a_library_files_restore_over_an_outside_change_is_refused() {
    for name in LIBRARY {
        let mut s = scene();
        let (first, second) = (library_text(name, "old"), library_text(name, "new"));
        let (sha, path) = library_file(&mut s, name, &first, &second);
        let theirs = library_text(name, "theirs");
        std::fs::write(&path, &theirs).expect("an outside change");
        restore_shown(&mut s, &sha);

        assert_eq!(on_disk(&path), theirs, "{name}");
        let said = said(&s.app);
        let why = "changed on disk since it was opened or last saved";
        assert!(said.contains(why), "{name}: {said}");
        let card = s.app.document_view.error_notice.as_ref().expect("a card");
        let asks =
            matches!(&card.action, Some(NoticeAction::DiskChanged { path: p, .. }) if *p == path);
        // A library is no document, so there is nothing to overwrite with.
        let is_document = name != "parts.snxlib";
        assert_eq!(asks, is_document, "{name}: {card:?}");
        let way_on = if is_document {
            "It was not restored. Reload, then restore again."
        } else {
            "so it was not restored. Restore again once its tab shows"
        };
        assert!(said.contains(way_on), "{name}: {said}");
        let is_saving = s.app.document_state.document_saves.is_saving(&path);
        assert!(!is_saving, "{name}: nothing is held");
    }
}

/// The file holds content no commit holds, and the app knows it: it was
/// saved with automatic commits off. It is restored over, as a sheet is.
#[test]
fn a_library_file_saved_with_no_commit_is_restored_over() {
    for name in LIBRARY {
        let mut s = scene();
        let (first, second) = (library_text(name, "old"), library_text(name, "new"));
        let (sha, path) = two_versions(&mut s, name, &first, &second);
        std::fs::write(&path, library_text(name, "not committed")).expect("a save");
        open_library_file(&mut s, name, &path);
        restore_shown(&mut s, &sha);

        assert_eq!(on_disk(&path), first, "{name}");
        assert!(s.app.document_view.error_notice.is_none(), "{name}");
    }
}

/// What the first restore wrote is known to the app: the next one is not
/// taken for an outside change, and asks about no unsaved edits.
#[test]
fn a_library_file_is_restored_twice_in_a_row() {
    for name in LIBRARY {
        let mut s = scene();
        let (first, second) = (library_text(name, "old"), library_text(name, "newer"));
        let (sha, path) = two_versions(&mut s, name, &first, "in between\n");
        let newer = commit_revision(s.dir.path(), &path, &second);
        open_library_file(&mut s, name, &path);

        restore_shown(&mut s, &sha);
        assert_eq!(on_disk(&path), first, "{name}");
        let is_unsaved = s.app.document_state.is_document_dirty(&path);
        assert!(!is_unsaved, "{name}: the restored version is in the file");
        restore_shown(&mut s, &newer);
        assert_eq!(on_disk(&path), second, "{name}");
        assert!(s.app.document_view.error_notice.is_none(), "{name}");
    }
}

#[test]
fn a_library_file_that_is_gone_is_written_again() {
    for name in LIBRARY {
        let mut s = scene();
        let (first, second) = (library_text(name, "old"), library_text(name, "new"));
        let (sha, path) = library_file(&mut s, name, &first, &second);
        std::fs::remove_file(&path).expect("an outside delete");
        restore_shown(&mut s, &sha);

        assert_eq!(on_disk(&path), first, "{name}");
    }
}

/// With no open editor, or a library whose file gave no stamp when it was
/// read, the app does not know what the file holds: it does not write over it.
#[test]
fn a_library_file_the_app_has_not_read_is_not_restored() {
    for name in LIBRARY {
        let mut s = scene();
        let (first, second) = (library_text(name, "old"), library_text(name, "new"));
        let (sha, path) = library_file(&mut s, name, &first, &second);
        s.app.document_state.symbol_editors.remove(&path);
        s.app.document_state.footprint_editors.remove(&path);
        if let Some(library) = s.app.library.library_at_mut(&path) {
            library.observed_stamp = None;
        }
        restore_shown(&mut s, &sha);

        assert_eq!(on_disk(&path), second, "{name}");
        let said = said(&s.app);
        assert!(said.contains("was not read"), "{name}: {said}");
    }
}

/// What a merge by another program leaves in a file: no kind reads it.
const MARKERS: &str = "<<<<<<< ours\n=======\n>>>>>>> theirs\n";

/// The restore was refused because the file cannot be read, and the card
/// names the way on.
fn assert_asks_over_unreadable(s: &Scene, name: &str) {
    let said = said(&s.app);
    for part in [
        "could not be read as it is on disk, so it was not restored",
        "Restoring this version again replaces the file",
    ] {
        assert!(said.contains(part), "{name}: {said}");
    }
}

/// A file that cannot be read is replaced by the same restore asked again
/// (#4566).
#[test]
fn a_library_file_broken_on_disk_is_restored_by_the_second_click() {
    for name in LIBRARY {
        let mut s = scene();
        let (first, second) = (library_text(name, "old"), library_text(name, "new"));
        let (sha, path) = library_file(&mut s, name, &first, &second);
        std::fs::write(&path, MARKERS).expect("another program's merge");

        restore_shown(&mut s, &sha);
        assert_eq!(on_disk(&path), MARKERS, "{name}");
        assert_asks_over_unreadable(&s, name);

        s.app.document_view.close_error_notice();
        restore_shown(&mut s, &sha);
        assert_eq!(on_disk(&path), first, "{name}");
        assert!(s.app.document_view.error_notice.is_none(), "{name}");
    }
}

/// The second click answers for the bytes the first one met, and for the
/// version it picked.
#[test]
fn a_library_file_broken_another_way_asks_again() {
    for name in LIBRARY {
        let mut s = scene();
        let (first, second) = (library_text(name, "old"), library_text(name, "new"));
        let (sha, path) = two_versions(&mut s, name, &first, &library_text(name, "other"));
        let other = commit_revision(s.dir.path(), &path, &library_text(name, "newest"));
        std::fs::write(&path, &second).expect("a save");
        open_library_file(&mut s, name, &path);
        std::fs::write(&path, MARKERS).expect("another program's merge");
        restore_shown(&mut s, &sha);
        assert_asks_over_unreadable(&s, name);

        let again = format!("{MARKERS}{MARKERS}");
        std::fs::write(&path, &again).expect("another program's merge");
        for picked in [&sha, &other] {
            s.app.document_view.close_error_notice();
            restore_shown(&mut s, picked);
            assert_eq!(on_disk(&path), again, "{name}");
            assert_asks_over_unreadable(&s, name);
        }
    }
}

/// Over unsaved edits the restore is confirmed once: the click that answers
/// for the broken file is not taken for a new question.
#[test]
fn a_dirty_symbols_restore_over_a_broken_file_asks_each_question_once() {
    let mut s = scene();
    let (sha, path, first) = with_symbol(&mut s);
    let editor = s.app.document_state.symbol_editors.get_mut(&path);
    editor.expect("it is open").mark_dirty();
    s.app.document_state.mark_document_dirty(&path);
    std::fs::write(&path, MARKERS).expect("another program's merge");

    restore_shown(&mut s, &sha);
    assert!(s.app.document_view.error_notice.is_none(), "the row asks");
    restore_shown(&mut s, &sha);
    assert_asks_over_unreadable(&s, "part.snxsym");
    assert!(s.app.document_state.is_document_dirty(&path), "it is kept");
    restore_shown(&mut s, &sha);
    assert_eq!(on_disk(&path), first);
}

/// What the poll of the open libraries finds, up to its end.
fn poll_libraries(s: &mut Scene) {
    use crate::library::external_poll::{PollOutcome, libraries_changed};
    let changed = libraries_changed(&s.app.library.watched_libraries());
    assert!(!changed.is_empty(), "the poll sees the outside change");
    let polled = LibraryMessage::ExternalEditsPolled(PollOutcome::Changed(changed));
    let task = s.app.update(Message::Library(polled));
    settle(&mut s.app, task);
}

/// The poll takes note of a library file it cannot read and keeps the older
/// tables: what the file holds is still not known, so the restore asks.
#[test]
fn a_broken_library_the_poll_has_passed_is_not_taken_as_known() {
    let name = "parts.snxlib";
    let mut s = scene();
    let (first, second) = (library_text(name, "old"), library_text(name, "new"));
    let (sha, path) = library_file(&mut s, name, &first, &second);
    let opened_as = s
        .app
        .library
        .library_at(&path)
        .expect("open")
        .observed_stamp;
    std::fs::write(&path, MARKERS).expect("another program's merge");
    poll_libraries(&mut s);
    let seen = s
        .app
        .library
        .library_at(&path)
        .expect("open")
        .observed_stamp;
    assert_ne!(seen, opened_as, "the poll is done with it");

    restore_shown(&mut s, &sha);
    assert_eq!(on_disk(&path), MARKERS);
    assert_asks_over_unreadable(&s, name);
    s.app.document_view.close_error_notice();
    restore_shown(&mut s, &sha);
    assert_eq!(on_disk(&path), first);
}

/// An outside change the poll read is known, as the tab shows it.
#[test]
fn a_changed_library_the_poll_has_read_is_restored_over() {
    let name = "parts.snxlib";
    let mut s = scene();
    let (first, second) = (library_text(name, "old"), library_text(name, "new"));
    let (sha, path) = library_file(&mut s, name, &first, &second);
    std::fs::write(&path, library_text(name, "theirs")).expect("an outside change");
    poll_libraries(&mut s);

    restore_shown(&mut s, &sha);
    assert_eq!(on_disk(&path), first);
}

/// A library whose file moved on and is being read again, as after a write of
/// the app itself, is not told to have changed on disk.
#[test]
fn a_library_being_read_again_says_to_try_in_a_moment() {
    use crate::library::refresh::RefreshFollowUp;
    let name = "parts.snxlib";
    let mut s = scene();
    let (first, second) = (library_text(name, "old"), library_text(name, "new"));
    let (sha, path) = library_file(&mut s, name, &first, &second);
    let written = library_text(name, "just written");
    std::fs::write(&path, &written).expect("a write");
    let started = s.app.library.begin_refresh(&path, RefreshFollowUp::Nothing);
    started.expect("it is read again");

    restore_shown(&mut s, &sha);
    assert_eq!(on_disk(&path), written);
    let said = said(&s.app);
    assert!(said.contains("is being read again"), "{said}");
    assert!(said.contains("Try again in a moment"), "{said}");
    assert!(!said.contains("changed on disk"), "{said}");
}

/// The footprint file `second`, open with its first version committed, and
/// `theirs` written over it by another program: the restore is refused.
fn refuse_over_footprint_change(second: &str, theirs: &str) {
    let name = "part.snxfpt";
    let mut s = scene();
    let (sha, path) = library_file(&mut s, name, &library_text(name, "old"), second);
    std::fs::write(&path, theirs).expect("an outside change");
    restore_shown(&mut s, &sha);

    assert_eq!(on_disk(&path), theirs);
    let said = said(&s.app);
    assert!(said.contains("It was not restored"), "{said}");
}

/// Another program changed only the snap grids, or only an embedded model.
#[test]
fn a_footprint_restore_over_changed_grids_or_models_is_refused() {
    let read = |text: &str| FootprintFile::from_bytes(text.as_bytes()).expect("a footprint file");
    let text = |file: &FootprintFile| file.to_toml_string().expect("encode");
    let plain = read(&library_text("part.snxfpt", "new"));
    let mut with_grid = plain.clone();
    with_grid.grids = vec![FpGrid::base(), FpGrid::base()];
    refuse_over_footprint_change(&text(&plain), &text(&with_grid));

    let mut with_model = plain;
    let uuid = with_model.footprints[0].uuid;
    (with_model.attach_step_model(uuid, "part.step", b"ISO-10303-21;")).expect("attached");
    let mut without = with_model.clone();
    without.models = Default::default();
    refuse_over_footprint_change(&text(&with_model), &text(&without));
}

/// The footprint file at `path` rewritten with `grids`, by another program.
fn write_grids(path: &Path, grids: Vec<FpGrid>) {
    let bytes = std::fs::read(path).expect("the file");
    let mut file = FootprintFile::from_bytes(&bytes).expect("a footprint file");
    file.grids = grids;
    std::fs::write(path, file.to_toml_string().expect("encode")).expect("an outside change");
}

/// A footprint file open with its first version committed, given `theirs` as
/// its snap grids by another window, then saved here with `description`: the
/// save kept those grids. Also gives the text of that first version.
fn footprint_saved_here(theirs: &[FpGrid], description: &str) -> (Scene, String, PathBuf, String) {
    let name = "part.snxfpt";
    let mut s = scene();
    let (first, second) = (library_text(name, "old"), library_text(name, "new"));
    let (sha, path) = library_file(&mut s, name, &first, &second);
    // Version control is off, so no commit of the save is waited for.
    s.app.document_state.projects[0].data.enable_git = false;
    write_grids(&path, theirs.to_vec());
    let editor = s.app.document_state.footprint_editors.get_mut(&path);
    let editor = editor.expect("open");
    assert!(editor.draft.baseline.grids.is_empty(), "it read none");
    editor.draft.file.footprints[0].description = description.into();
    editor.mark_dirty();
    s.app.save_primitive_tab_blocking(&path).expect("saved");

    let saved = FootprintFile::from_bytes(on_disk(&path).as_bytes()).expect("it reads");
    assert_eq!(saved.grids, theirs);
    assert_eq!(saved.footprints[0].description, description);
    assert!(!s.app.document_state.is_document_dirty(&path));
    (s, sha, path, first)
}

/// Another program changed only the snap grids after a save here (#4566): to
/// some of its own, or back to those the editor here shows.
#[test]
fn a_footprint_restore_over_grids_changed_after_a_save_is_refused() {
    let two = vec![FpGrid::base(), FpGrid::base()];
    for (kept, changed) in [(Vec::new(), two.clone()), (two, Vec::new())] {
        let (mut s, sha, path, _) = footprint_saved_here(&kept, "edited here");
        write_grids(&path, changed);
        let theirs = on_disk(&path);
        restore_shown(&mut s, &sha);

        assert_eq!(on_disk(&path), theirs);
        let said = said(&s.app);
        assert!(said.contains("It was not restored"), "{said}");
    }
}

/// The grids of another window that a save here kept are known, also when
/// that save had nothing to write.
#[test]
fn a_footprint_restore_over_grids_a_save_kept_goes_ahead() {
    let theirs = [FpGrid::base(), FpGrid::base()];
    for description in ["edited here", ""] {
        let (mut s, sha, path, first) = footprint_saved_here(&theirs, description);
        restore_shown(&mut s, &sha);

        assert_eq!(on_disk(&path), first);
    }
}

/// The files the document store restores. No kind claims `.txt`, so no sheet
/// is opened from such a file; one that is held is restored as what it is.
const STORED: [&str; 4] = ["flow.snxsch", "flow.txt", "flow.snxpcb", "flow.snxblk"];

/// A version of the file `name` its reader takes.
pub(super) fn stored_text(s: &Scene, name: &str) -> String {
    match name {
        "flow.snxsch" | "flow.txt" => String::from_utf8(s.on_disk()).expect("text"),
        "flow.snxpcb" => {
            let board = signex_types::format::SnxPcb::new(empty_board());
            board.write_string().expect("encode")
        }
        _ => DCDC.to_owned(),
    }
}

/// The document `name` open and clean over `second`, with `first` committed
/// before it: the sha of `first`, and the file.
pub(super) fn stored_file(
    s: &mut Scene,
    name: &str,
    first: &str,
    second: &str,
) -> (String, PathBuf) {
    let (sha, path) = two_versions(s, name, first, second);
    match name {
        "flow.snxsch" | "flow.txt" => {
            open_sheet(&mut s.app, &path);
            with_tab(&mut s.app, &path);
        }
        "flow.snxpcb" => {
            s.app
                .open_pcb_tab(path.clone(), "flow".into(), empty_board());
            s.app.record_disk_baseline(&path, hash(second));
            s.app.document_state.mark_document_clean(&path);
        }
        _ => {
            let task = s.app.open_block_diagram_file(path.clone());
            settle(&mut s.app, task);
            let tab = (s.app.document_state.tabs.iter()).position(|tab| tab.path == path);
            s.app.document_state.active_tab = tab.expect("the diagram has a tab");
        }
    }
    assert_eq!(baseline(&s.app, &path), Some(hash(second)), "{name}");
    (sha, path)
}

/// What the store restored is what the next save compares with.
#[test]
fn a_restore_through_the_store_records_what_it_wrote() {
    for name in STORED {
        let mut s = scene();
        let first = stored_text(&s, name);
        let second = format!("{first}\n");
        let (sha, path) = stored_file(&mut s, name, &first, &second);
        let task = s.app.click_restore_on_listed_history(&sha);
        settle(&mut s.app, task);

        assert_eq!(s.writes(), 1, "{name}: the store wrote it");
        assert_eq!(on_disk(&path), first, "{name}");
        assert_eq!(baseline(&s.app, &path), Some(hash(&first)), "{name}");
    }
}

/// How a restore through the store ends without an answer that it wrote.
#[derive(Debug, Clone, Copy)]
enum Fails {
    /// The version is no file of its kind.
    Unparsable,
    /// Another program changed the file.
    ChangedOutside,
    /// The store drops the write and its answer.
    Lost,
    /// The store writes the file, and only its answer is dropped.
    LostAfterLanding,
}

/// The baseline moves only with an answer that the file was written; every
/// other ending is said, and leaves the baseline at the version opened.
#[test]
fn a_store_restore_that_fails_leaves_the_baseline_and_is_said() {
    let endings = [
        Fails::Unparsable,
        Fails::ChangedOutside,
        Fails::Lost,
        Fails::LostAfterLanding,
    ];
    for (name, ends) in STORED
        .into_iter()
        .flat_map(|name| endings.map(|ends| (name, ends)))
    {
        let mut s = scene();
        let text = stored_text(&s, name);
        let second = format!("{text}\n");
        let first = match ends {
            Fails::Unparsable => "no such document\n".to_owned(),
            _ => text,
        };
        let (sha, path) = stored_file(&mut s, name, &first, &second);
        let left = match ends {
            Fails::Unparsable => second.as_str(),
            Fails::ChangedOutside => {
                std::fs::write(&path, "theirs").expect("an outside change");
                "theirs"
            }
            Fails::Lost => {
                s.watch.drops.store(1, Ordering::SeqCst);
                second.as_str()
            }
            Fails::LostAfterLanding => {
                s.watch.lands_then_drops.store(1, Ordering::SeqCst);
                first.as_str()
            }
        };
        let task = s.app.click_restore_on_listed_history(&sha);
        settle(&mut s.app, task);

        assert_eq!(on_disk(&path), left, "{name}, {ends:?}");
        let recorded = baseline(&s.app, &path);
        assert_eq!(recorded, Some(hash(&second)), "{name}, {ends:?}");
        let card = &s.app.document_view.error_notice;
        assert!(card.is_some(), "{name}, {ends:?}: it is said");
    }
}

/// The files the library's own writer restores.
const LIBRARY: [&str; 3] = ["part.snxsym", "part.snxfpt", "parts.snxlib"];

/// A restore of `name` in `s` is refused: the file and its record stay, and
/// a card says so.
fn refuse_restore(s: &mut Scene, name: &str) {
    let (sha, path, second) = if STORED.contains(&name) {
        let first = stored_text(s, name);
        let second = format!("{first}\n");
        let (sha, path) = stored_file(s, name, &first, &second);
        (sha, path, second)
    } else {
        let second = library_text(name, "new");
        let (sha, path) = library_file(s, name, &library_text(name, "old"), &second);
        (sha, path, second)
    };
    let recorded = baseline(&s.app, &path);
    let task = s.app.click_restore_on_listed_history(&sha);
    settle(&mut s.app, task);

    assert_eq!(s.writes(), 0, "{name}");
    assert_eq!(on_disk(&path), second, "{name}");
    assert_eq!(baseline(&s.app, &path), recorded, "{name}");
    let is_saving = s.app.document_state.document_saves.is_saving(&path);
    assert!(!is_saving, "{name}: nothing is held");
    let card = s.app.document_view.error_notice.as_ref().expect("a card");
    let said = card.detail_line_en_us();
    let sentence = format!("{name} was not restored");
    assert!(said.starts_with(&sentence), "{said}");
}

/// In a project whose folder is not bound no kind of file is restored, and
/// Save Project As is offered.
#[test]
fn no_kind_is_restored_in_an_unbound_folder() {
    for name in STORED.into_iter().chain(LIBRARY) {
        let mut s = refused_scene();
        refuse_restore(&mut s, name);
        let card = s.app.document_view.error_notice.as_ref().expect("a card");
        let offer = NoticeAction::SaveProjectAs { project: s.project };
        assert_eq!(card.action, Some(offer), "{name}");
    }
}

/// While the project's folder is being bound no kind of file is restored.
#[test]
fn no_kind_is_restored_while_the_folder_is_being_bound() {
    for name in STORED.into_iter().chain(LIBRARY) {
        let mut s = scene();
        s.app.agent.journal_binds_running.insert(s.project);
        refuse_restore(&mut s, name);
    }
}

/// ADR-0006: "a test permutes the order of the kinds".
#[test]
fn every_restore_answers_the_same_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 15] = [
        a_library_file_broken_on_disk_is_restored_by_the_second_click,
        a_library_file_broken_another_way_asks_again,
        a_broken_library_the_poll_has_passed_is_not_taken_as_known,
        a_footprint_restore_over_changed_grids_or_models_is_refused,
        a_library_files_restore_is_claimed_and_records_no_baseline,
        a_library_files_version_that_does_not_parse_is_not_restored,
        a_library_files_restore_over_an_outside_change_is_refused,
        a_library_file_saved_with_no_commit_is_restored_over,
        a_library_file_is_restored_twice_in_a_row,
        a_library_file_that_is_gone_is_written_again,
        a_library_file_the_app_has_not_read_is_not_restored,
        a_restore_through_the_store_records_what_it_wrote,
        a_store_restore_that_fails_leaves_the_baseline_and_is_said,
        no_kind_is_restored_in_an_unbound_folder,
        no_kind_is_restored_while_the_folder_is_being_bound,
    ];
    for check in checks {
        in_reverse_order(check);
    }
}

/// In a project whose folder is not bound a symbol is not restored either,
/// and Save Project As is offered.
#[test]
fn a_symbols_restore_in_an_unbound_folder_is_refused() {
    let mut s = refused_scene();
    let (sha, path, _) = with_symbol(&mut s);
    let before = on_disk(&path);
    let task = s.app.click_restore_on_listed_history(&sha);
    settle(&mut s.app, task);

    assert_eq!(on_disk(&path), before);
    let card = s.app.document_view.error_notice.as_ref().expect("a card");
    let offer = NoticeAction::SaveProjectAs { project: s.project };
    assert_eq!(card.action, Some(offer));
}
