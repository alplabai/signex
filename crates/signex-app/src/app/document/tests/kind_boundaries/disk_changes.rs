//! Which open documents follow a change of their file from outside: the disk
//! poll reads the file of a sheet and a board again. Everything else held
//! from a file keeps a branch switch from changing that file. What a landed
//! switch reads again is in `project_git/switch_reload_tests.rs`.

use std::path::{Path, PathBuf};

use super::tab_files::on_each_tab;
use super::{ALL, Doc, World};
use crate::app::state::document_kinds::in_reverse_order;
use crate::app::{Signex, TabKind};
use crate::persist::ContentHash;

/// The files a poll that starts now reads.
fn polled(app: &mut Signex) -> Vec<PathBuf> {
    let checks = app.document_state.begin_disk_poll();
    let _told = app.document_state.disk_poll_ended(Vec::new(), false);
    checks.into_iter().map(|(path, _)| path).collect()
}

#[test]
fn a_poll_reads_the_file_of_a_sheet_and_a_board_tab_and_of_no_other() {
    on_each_tab(|app, tab, path| {
        app.record_disk_baseline(path, ContentHash::of(b"read"));
        let is_polled = matches!(tab, TabKind::Schematic | TabKind::Pcb);
        let want: Vec<PathBuf> = is_polled.then(|| path.to_path_buf()).into_iter().collect();
        assert_eq!(polled(app), want, "{tab:?}");
    });
}

#[test]
fn of_the_documents_without_a_tab_a_poll_reads_the_sheet_only() {
    let mut world = World::new();
    world.app.document_state.tabs.clear();
    for doc in ALL {
        let path = world.path(doc);
        (world.app).record_disk_baseline(&path, ContentHash::of(b"read"));
    }
    assert_eq!(polled(&mut world.app), [world.path(Doc::Sheet)]);
}

/// A page of a board shows its board, so it holds no file either. The Pin
/// table shows a symbol, which does.
#[test]
fn a_switch_may_not_change_the_file_of_a_tab_other_than_a_sheet_or_a_board() {
    on_each_tab(|app, tab, path| {
        let root = path.parent().expect("the file has a folder");
        let may_change = matches!(
            tab,
            TabKind::Schematic
                | TabKind::Pcb
                | TabKind::LayerStack
                | TabKind::PolygonManager
                | TabKind::LengthMatching
        );
        let want: Vec<PathBuf> = (!may_change)
            .then(|| PathBuf::from("shown"))
            .into_iter()
            .collect();
        assert_eq!(app.branch_switch_held_paths(root), want, "{tab:?}");
    });
}

/// The documents whose file a switch may not change.
fn held_over_a_switch(world: &World) -> Vec<Doc> {
    let root: &Path = world.dir.path();
    let held = world.app.branch_switch_held_paths(root);
    ALL.into_iter()
        .filter(|doc| {
            let path = world.path(*doc);
            path.strip_prefix(root)
                .is_ok_and(|file| held.iter().any(|held| held == file))
        })
        .collect()
}

#[test]
fn a_draft_a_diagram_and_a_project_hold_their_file_without_a_tab() {
    let mut world = World::new();
    world.app.document_state.tabs.clear();
    assert_eq!(
        held_over_a_switch(&world),
        [Doc::Symbol, Doc::Footprint, Doc::Diagram, Doc::Project]
    );
}

/// What a landed switch marks is what it reads again: until then the open
/// document holds the earlier branch.
#[test]
fn a_switch_marks_a_sheet_and_a_board_tab_behind_and_no_other() {
    on_each_tab(|app, tab, path| {
        let root = path.parent().expect("the file has a folder");
        let docs = &mut app.document_state;
        docs.note_documents_behind_switch(root, &[PathBuf::from("shown")]);
        let is_marked = docs.document_saves.behind_switch().any(|held| held == path);
        let want = matches!(tab, TabKind::Schematic | TabKind::Pcb);
        assert_eq!(is_marked, want, "{tab:?}");
    });
}

#[test]
fn of_the_documents_without_a_tab_a_switch_marks_the_sheet_only() {
    let mut world = World::new();
    world.app.document_state.tabs.clear();
    let root = world.dir.path();
    let changed: Vec<PathBuf> = (ALL.into_iter())
        .filter_map(|doc| Some(world.path(doc).strip_prefix(root).ok()?.to_path_buf()))
        .collect();
    let docs = &mut world.app.document_state;
    docs.note_documents_behind_switch(root, &changed);
    let marked: Vec<&Path> = docs.document_saves.behind_switch().collect();
    assert_eq!(marked, [world.dir.path().join("a.snxsch")]);
}

/// ADR-0006: "a test permutes the order of the kinds".
#[test]
fn a_change_on_disk_is_met_the_same_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 6] = [
        a_switch_marks_a_sheet_and_a_board_tab_behind_and_no_other,
        of_the_documents_without_a_tab_a_switch_marks_the_sheet_only,
        a_poll_reads_the_file_of_a_sheet_and_a_board_tab_and_of_no_other,
        of_the_documents_without_a_tab_a_poll_reads_the_sheet_only,
        a_switch_may_not_change_the_file_of_a_tab_other_than_a_sheet_or_a_board,
        a_draft_a_diagram_and_a_project_hold_their_file_without_a_tab,
    ];
    for check in checks {
        in_reverse_order(check);
    }
}
