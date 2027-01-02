//! Each question a save asks before it starts, with both answers, and that
//! the first of its order is named.

use std::path::{Path, PathBuf};

use signex_types::block_diagram::parse_block_diagram;

use super::{Check, FolderMoves, NotNow, SaveStart, save_order};
use crate::app::core::block_diagram_editor::BlockDiagramEditor;
use crate::app::core::block_diagram_refusal::Refusal;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::path_ops::{PathOpId, PathOpKind};
use crate::app::state::{CaseFold, DocumentState, MovedProjectDir};

const DCDC: &str =
    include_str!("../../../../signex-types/tests/corpus/block_diagram/dcdc-buck.snxblk");

fn docs() -> DocumentState {
    app_workspace("/w/foo", &[]).document_state
}

fn file() -> PathBuf {
    PathBuf::from("/w/foo/a.snxsch")
}

fn start<'a>(path: &'a Path, order: &'static [Check]) -> SaveStart<'a> {
    SaveStart {
        path,
        order,
        queued_before: None,
        moved_away: None,
    }
}

/// Why the save of `path` may not start when `order` is asked.
fn why(docs: &DocumentState, path: &Path, order: &'static [Check]) -> Option<NotNow> {
    docs.may_save_start(&start(path, order)).err()
}

fn hold(docs: &mut DocumentState, kind: PathOpKind, path: &str) -> PathOpId {
    (docs.pending_path_ops).begin(kind, vec![path.into()], CaseFold::PRESERVE)
}

fn moved(old: &str, new: &str) -> MovedProjectDir {
    MovedProjectDir {
        old: old.into(),
        new: new.into(),
        fold: CaseFold::PRESERVE,
    }
}

#[test]
fn a_path_operation_holds_the_files_it_covers() {
    let mut docs = docs();
    assert_eq!(why(&docs, &file(), &[Check::PathOp]), None);
    let id = hold(&mut docs, PathOpKind::Rename, "/w/foo/a.snxsch");

    let refused = why(&docs, &file(), &[Check::PathOp]);
    assert!(matches!(refused, Some(NotNow::PathOp(_))), "{refused:?}");
    let other = Path::new("/w/foo/b.snxsch");
    assert_eq!(why(&docs, other, &[Check::PathOp]), None);
    assert!(docs.pending_path_ops.finish(id));
    assert_eq!(why(&docs, &file(), &[Check::PathOp]), None);
}

#[test]
fn only_the_wider_question_counts_a_project_wide_read() {
    let mut docs = docs();
    hold(&mut docs, PathOpKind::ProjectRead, "/w/foo/a.snxsch");

    assert_eq!(why(&docs, &file(), &[Check::PathOp]), None);
    let refused = why(&docs, &file(), &[Check::PathOpOrRead]);
    assert!(matches!(refused, Some(NotNow::PathOp(_))), "{refused:?}");
}

#[test]
fn a_save_that_waited_passes_an_operation_registered_after_it() {
    let mut docs = docs();
    let before = PathOpId::from_mark(docs.pending_path_ops.next_mark());
    hold(&mut docs, PathOpKind::Rename, "/w/foo/a.snxsch");
    let after = PathOpId::from_mark(docs.pending_path_ops.next_mark());

    let path = file();
    let asked = |queued_before| {
        let start = SaveStart {
            queued_before,
            ..start(&path, &[Check::PathOp])
        };
        docs.may_save_start(&start).is_ok()
    };
    assert!(asked(Some(before)));
    assert!(!asked(Some(after)));
    assert!(!asked(None));
}

#[test]
fn a_running_folder_rename_holds_the_projects_files_only() {
    let mut docs = docs();
    let id = docs.projects[0].id;
    docs.project_folder_renames.insert(id);

    let refused = why(&docs, &file(), &[Check::FolderMoves]);
    assert_eq!(refused, Some(NotNow::FolderMoves(FolderMoves::Running)));
    let outside = Path::new("/w/bar/a.snxsch");
    assert_eq!(why(&docs, outside, &[Check::FolderMoves]), None);
}

#[test]
fn a_folder_left_by_a_rename_holds_while_it_is_gone() {
    let docs = docs();
    let path = PathBuf::from("/w/old/a.snxsch");
    let moved = moved("/w/old", "/w/new");
    assert!(docs.is_left_by_rename(&moved, &path));

    let gone = SaveStart {
        moved_away: Some(&moved),
        ..start(&path, &[Check::FolderMoves])
    };
    let refused = docs.may_save_start(&gone).expect_err("refused");
    let to = PathBuf::from("/w/new");
    assert_eq!(refused, NotNow::FolderMoves(FolderMoves::Done { to }));
    // The folder is there again: the shell hands none over.
    assert_eq!(why(&docs, &path, &[Check::FolderMoves]), None);
}

#[test]
fn a_folder_where_a_project_lives_again_is_not_left() {
    let docs = docs();
    let moved = moved("/w/foo", "/w/new");
    assert!(
        !docs.is_left_by_rename(&moved, &file()),
        "a project is open"
    );
    assert!(!docs.is_left_by_rename(&moved, Path::new("/w/bar/a.snxsch")));
}

#[test]
fn a_delete_in_the_folder_holds_the_project_file_only() {
    let mut docs = docs();
    let project = docs.projects[0].path.clone();
    assert_eq!(why(&docs, &project, &[Check::DeletePending]), None);
    hold(&mut docs, PathOpKind::Delete, "/w/foo/b.snxsch");

    let refused = why(&docs, &project, &[Check::DeletePending]).expect("refused");
    assert_eq!(
        refused.save_line(&project),
        "A delete of b.snxsch is still running, so the project ProjectA was not saved. Try \
         again once it finishes."
    );
    assert_eq!(why(&docs, &file(), &[Check::DeletePending]), None);
}

#[test]
fn a_branch_switch_holds_the_files_of_its_repository() {
    let mut docs = docs();
    assert_eq!(why(&docs, &file(), &[Check::BranchSwitch]), None);
    let root = PathBuf::from("/w/foo");
    docs.branch_switch = Some(root.clone());

    let refused = why(&docs, &file(), &[Check::BranchSwitch]);
    assert_eq!(refused, Some(NotNow::BranchSwitch { root }));
    let outside = Path::new("/w/bar/a.snxsch");
    assert_eq!(why(&docs, outside, &[Check::BranchSwitch]), None);
}

#[test]
fn a_restore_holds_its_own_file() {
    let mut docs = docs();
    assert_eq!(why(&docs, &file(), &[Check::Restore]), None);
    docs.pending_restores.begin(file()).expect("it begins");

    let refused = why(&docs, &file(), &[Check::Restore]);
    assert_eq!(refused, Some(NotNow::Restoring));
    let other = Path::new("/w/foo/b.snxsch");
    assert_eq!(why(&docs, other, &[Check::Restore]), None);
}

/// Of two reasons that hold at once, each order names its own first.
#[test]
fn the_first_reason_of_the_order_is_named() {
    let mut docs = docs();
    let id = docs.projects[0].id;
    docs.project_folder_renames.insert(id);
    let root = PathBuf::from("/w/foo");
    docs.branch_switch = Some(root.clone());

    let moves = Some(NotNow::FolderMoves(FolderMoves::Running));
    let switch = Some(NotNow::BranchSwitch { root });
    assert_eq!(why(&docs, &file(), save_order::SHEET), moves);
    assert_eq!(why(&docs, &file(), save_order::PAGE), moves);
    assert_eq!(why(&docs, &file(), save_order::PROJECT), moves);
    assert_eq!(why(&docs, &file(), save_order::DRAWING), switch);
    assert_eq!(why(&docs, &file(), save_order::PRIMITIVE), switch);
    assert_eq!(why(&docs, &file(), save_order::ASKED), switch);
}

/// Not open, read-only, being written, being restored: in that order.
#[test]
fn a_diagram_is_savable_when_open_writable_and_at_rest() {
    let mut docs = docs();
    let path = PathBuf::from("/w/foo/d.snxblk");
    let not_open = docs.savable_diagram(&path).err();
    assert!(matches!(not_open, Some(Refusal::NotOpen { .. })));

    let read = parse_block_diagram(DCDC).expect("the corpus diagram");
    let editor = BlockDiagramEditor::opened(read);
    let token = editor.token.clone();
    let editors = &mut docs.block_diagrams.editors;
    editors.insert(path.clone(), editor);
    assert!(docs.savable_diagram(&path).is_ok());

    docs.pending_restores.begin(path.clone()).expect("begins");
    let restoring = docs.savable_diagram(&path).err();
    assert!(matches!(restoring, Some(Refusal::Restoring { .. })));

    docs.block_diagrams.saving.insert(path.clone());
    let saving = docs.savable_diagram(&path).err();
    assert!(matches!(saving, Some(Refusal::Saving { .. })));

    let editors = &mut docs.block_diagrams.editors;
    let editor = editors.get_mut(&path).expect("held");
    editor.token = format!("{token}.999");
    assert!(editor.is_read_only(), "{}", editor.token);
    let read_only = docs.savable_diagram(&path).err();
    assert!(matches!(read_only, Some(Refusal::ReadOnly { .. })));
}
