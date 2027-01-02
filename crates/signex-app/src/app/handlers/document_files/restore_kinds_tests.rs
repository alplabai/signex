//! A History restore by kind of file: a sheet, a board and a block diagram go
//! through the document store and move the baseline their saves compare with;
//! a symbol, a footprint and a library keep the library's own writer, which
//! is admitted, claimed and committed for the subject that asked and records
//! no baseline (write-ledger.md, B8).

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use super::restore_commit_tests::{commit_revision, finish_restore, footprint_text, symbol_text};
use super::save_async_tests::empty_board;
use super::save_port_tests::{Scene, open_sheet, scene, with_tab};
use super::save_unbound_tests::refused_scene;
use crate::app::handlers::menu::export::settle;
use crate::app::state::NoticeAction;
use crate::app::state::document_kinds::in_reverse_order;
use crate::app::{Message, OverlayMsg, Signex, TabInfo, TabKind};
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

/// A symbol file of the scene's project, its second version in a tab: the sha
/// of the first, the file, and what the first held.
fn with_symbol(s: &mut Scene) -> (String, PathBuf, String) {
    let first = symbol_text("old");
    let (sha, path) = two_versions(s, "part.snxsym", &first, &symbol_text("new"));
    s.app.document_state.tabs.push(TabInfo {
        title: "part".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::SymbolEditor(path.clone()),
    });
    s.app.document_state.active_tab = s.app.document_state.tabs.len() - 1;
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

/// The file `name`, which the library's own writer restores, with `first`
/// and `second` committed and its tab in view: the sha of `first`, and the
/// file.
fn library_file(s: &mut Scene, name: &str, first: &str, second: &str) -> (String, PathBuf) {
    let (sha, path) = two_versions(s, name, first, second);
    let kind = match name {
        "part.snxsym" => TabKind::SymbolEditor(path.clone()),
        "part.snxfpt" => TabKind::FootprintEditor(path.clone()),
        _ => TabKind::LibraryBrowser(path.clone()),
    };
    s.app.document_state.tabs.push(TabInfo {
        title: name.into(),
        path: path.clone(),
        project_id: None,
        kind,
    });
    s.app.document_state.active_tab = s.app.document_state.tabs.len() - 1;
    (sha, path)
}

/// Claimed while it runs, not written through the document store, and no
/// baseline is recorded: a save of these files merges with what is on disk.
#[test]
fn a_library_files_restore_is_claimed_and_records_no_baseline() {
    let first = |name: &str| match name {
        "part.snxsym" => symbol_text("old"),
        "part.snxfpt" => footprint_text("old"),
        _ => "an older library\n".to_owned(),
    };
    for name in ["part.snxsym", "part.snxfpt", "parts.snxlib"] {
        let mut s = scene();
        let first = first(name);
        let (sha, path) = library_file(&mut s, name, &first, "newer\n");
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

/// The library's own writer writes before anything is parsed, so a version
/// that is no library file is on disk; the card says it could not be read,
/// and no baseline is recorded.
#[test]
fn a_library_draft_version_that_does_not_parse_is_written_and_said() {
    for name in ["part.snxsym", "part.snxfpt"] {
        let mut s = scene();
        let first = "not a library file\n";
        let (sha, path) = library_file(&mut s, name, first, "newer\n");
        let task = s.app.click_restore_on_listed_history(&sha);
        finish_restore(&mut s.app, crate::persist::run_task::outputs(task));

        assert_eq!(on_disk(&path), first, "{name}");
        assert_eq!(baseline(&s.app, &path), None, "{name}");
        let card = s.app.document_view.error_notice.as_ref().expect("a card");
        let said = card.detail_line_en_us();
        assert!(said.contains("could not be parsed"), "{name}: {said}");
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
    let first = stored_text(s, name);
    let second = format!("{first}\n");
    let (sha, path) = if STORED.contains(&name) {
        stored_file(s, name, &first, &second)
    } else {
        library_file(s, name, &first, &second)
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
    let checks: [fn(); 6] = [
        a_library_files_restore_is_claimed_and_records_no_baseline,
        a_library_draft_version_that_does_not_parse_is_written_and_said,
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
