//! A History restore of a block diagram goes through the document store; one
//! of a symbol keeps the library's own writer and is admitted, claimed and
//! committed for the subject that asked (write-ledger.md, B8).

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use super::restore_commit_tests::{commit_revision, finish_restore, symbol_text};
use super::save_port_tests::{Scene, scene};
use super::save_unbound_tests::refused_scene;
use crate::app::handlers::menu::export::settle;
use crate::app::state::NoticeAction;
use crate::app::{Message, OverlayMsg, Signex, TabInfo, TabKind};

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
