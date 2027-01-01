//! What a rename, a delete, an exclusion and the close of a project do with
//! each kind of document they reach. The lists differ, as they always did:
//! each pins what a kind does today, also where it looks like an omission.

use std::path::{Path, PathBuf};

use signex_types::path_key::CaseFold;

use super::{Doc, World, kinds_where, tab};
use crate::app::state::document_kinds::in_reverse_order;
use crate::app::{ProjectRenameJob, TabKind};
use crate::persist::ContentHash;

const MOVED: &str = "/moved";

/// Where `path`, in the world's folder, lies once that folder is [`MOVED`].
fn moved(world: &World, path: &Path) -> PathBuf {
    let rest = path.strip_prefix(world.dir.path()).expect("in the folder");
    Path::new(MOVED).join(rest)
}

/// Leave what `doc` holds with no tab, no unsaved mark and, for a board, its
/// revision: only its kind can still name it.
fn leave_unnamed(world: &mut World, path: &Path, doc: Doc) {
    let docs = &mut world.app.document_state;
    if doc == Doc::Board {
        docs.stamp_pcb_revision(path);
    }
    docs.clear_saved_document_dirty(path);
    docs.tabs.clear();
    docs.active_path = None;
}

fn park(world: &mut World, doc: Doc) {
    let idx = world.tab_of(doc);
    let _ = world.app.close_tab_parking_dirty(idx);
}

fn is_at(world: &World, doc: Doc, path: &Path) -> bool {
    let has_revision = (world.app.document_state.pcb_revisions).contains_key(path);
    world.holds(doc, path) || (doc == Doc::Board && has_revision)
}

fn rename_project_folder(world: &mut World) {
    let old_dir = world.dir.path().to_path_buf();
    let job = ProjectRenameJob {
        project_id: world.app.document_state.projects[0].id,
        recent_key: old_dir.join("p.snxprj"),
        old_dir,
        new_dir: MOVED.into(),
        old_stem: "p".into(),
        new_stem: "p".into(),
    };
    world.app.rekey_project_folder(0, &job);
}

/// A row follows its library, and no library lies in a folder that moves.
#[test]
fn a_project_folder_rename_moves_every_open_or_parked_document_but_a_row() {
    for is_parked in [false, true] {
        let follows = kinds_where(|world, doc| {
            let to = moved(world, &world.path(doc));
            if is_parked {
                park(world, doc);
            }
            rename_project_folder(world);
            is_at(world, doc, &to)
        });
        assert!(!follows.contains(&Doc::Row), "parked {is_parked}");
        assert_eq!(follows.len(), 9, "parked {is_parked}: {follows:?}");
    }
}

/// The project and its two pages follow its folder. A job is held without a
/// tab only while it has unsaved edits, which name it.
#[test]
fn a_project_folder_rename_moves_what_only_the_kind_still_names() {
    let follows = kinds_where(|world, doc| {
        let path = world.path(doc);
        let to = moved(world, &path);
        leave_unnamed(world, &path, doc);
        rename_project_folder(world);
        is_at(world, doc, &to)
    });
    let want = [
        Doc::Sheet,
        Doc::Board,
        Doc::Symbol,
        Doc::Footprint,
        Doc::Diagram,
        Doc::Project,
        Doc::Notebook,
        Doc::Report,
    ];
    assert_eq!(follows, want);
}

fn rename_library(world: &mut World) {
    let old = world.dir.path().to_path_buf();
    (world.app).rekey_library_documents(&old, Path::new(MOVED), CaseFold::PRESERVE);
}

/// Every tab under the library moves, a page of a board too; the project and
/// its pages stay where the project is, and a row follows the mount.
#[test]
fn a_library_rename_moves_the_open_documents_and_every_tab() {
    let follows = kinds_where(|world, doc| {
        let to = moved(world, &world.path(doc));
        let page = tab(&world.path(Doc::Board), TabKind::LayerStack);
        world.app.document_state.tabs.push(page);
        rename_library(world);
        let tabs = &world.app.document_state.tabs;
        assert!(tabs.iter().all(|tab| tab.path.starts_with(MOVED)));
        is_at(world, doc, &to)
    });
    let want = [
        Doc::Sheet,
        Doc::Board,
        Doc::Symbol,
        Doc::Footprint,
        Doc::Diagram,
        Doc::Job,
    ];
    assert_eq!(follows, want);
}

#[test]
fn a_library_rename_moves_what_only_the_kind_still_names() {
    let follows = kinds_where(|world, doc| {
        let path = world.path(doc);
        let to = moved(world, &path);
        leave_unnamed(world, &path, doc);
        rename_library(world);
        is_at(world, doc, &to)
    });
    let want = [
        Doc::Sheet,
        Doc::Board,
        Doc::Symbol,
        Doc::Footprint,
        Doc::Job,
    ];
    assert_eq!(follows, want);
}

/// #2971: the board stays whole, its page tab with it. Nothing else does.
#[test]
fn only_a_board_stays_behind_when_another_is_open_at_its_new_path() {
    let mut world = World::new();
    let path = world.path(Doc::Board);
    let page = tab(&path, TabKind::LayerStack);
    world.app.document_state.tabs.push(page);
    // At the path the rename computes for the board, so the clash holds on
    // Windows too: there "/moved/b.snxpcb" joined to the test folder keeps
    // its drive, and the rename's "\moved\b.snxpcb" does not.
    let to = moved(&world, &path);
    world.add_board_at(to);

    rename_library(&mut world);

    let docs = &world.app.document_state;
    let left: Vec<&TabKind> = (docs.tabs.iter())
        .filter(|tab| !tab.path.starts_with(MOVED))
        .map(|tab| &tab.kind)
        .collect();
    assert!(
        matches!(left.as_slice(), [TabKind::Pcb, TabKind::LayerStack]),
        "{left:?}"
    );
    assert!(docs.boards.contains_key(&path));
    assert!(docs.is_document_dirty(&path));
}

fn path_of_tab(world: &World, doc: Doc) -> PathBuf {
    let idx = world.tab_of(doc);
    world.app.document_state.tabs[idx].path.clone()
}

const DROPPED_PARKED: [Doc; 8] = [
    Doc::Sheet,
    Doc::Board,
    Doc::Symbol,
    Doc::Footprint,
    Doc::Diagram,
    Doc::Notebook,
    Doc::Report,
    Doc::Job,
];

/// The tree offers no Remove on a diagram, a notebook, a report or a job.
#[test]
fn a_deleted_file_takes_the_document_and_its_unsaved_mark() {
    for is_parked in [false, true] {
        let dropped = kinds_where(|world, doc| {
            let (path, file) = (world.path(doc), path_of_tab(world, doc));
            if is_parked {
                park(world, doc);
            }
            let _ = (world.app).drop_deleted_documents(&file, CaseFold::PRESERVE);
            assert!(!world.app.document_state.is_document_dirty(&file));
            !world.holds(doc, &path)
        });
        let with_tab = [
            Doc::Sheet,
            Doc::Board,
            Doc::Symbol,
            Doc::Footprint,
            Doc::Diagram,
            Doc::Row,
            Doc::Notebook,
            Doc::Report,
            Doc::Job,
        ];
        let want: &[Doc] = if is_parked {
            &DROPPED_PARKED
        } else {
            &with_tab
        };
        assert_eq!(dropped, want, "parked {is_parked}");
    }
}

/// Discard on Exclude from Project, once the tabs are closed.
#[test]
fn an_excluded_file_takes_the_parked_document_and_its_unsaved_mark() {
    let dropped = kinds_where(|world, doc| {
        let (path, file) = (world.path(doc), path_of_tab(world, doc));
        park(world, doc);
        let files = std::slice::from_ref(&file);
        (world.app).discard_unsaved_edits(files, "it", CaseFold::PRESERVE);
        assert!(!world.app.document_state.is_document_dirty(&file));
        !world.holds(doc, &path)
    });
    assert_eq!(dropped, DROPPED_PARKED);
}

fn close_project(world: &mut World, kept: &[PathBuf]) {
    let docs = &world.app.document_state;
    let (id, refs) = (
        docs.projects[0].id,
        docs.sheet_ref_inputs().resolve(|_| true),
    );
    let _ = world.app.execute_close_project(id, &refs, kept);
}

/// Of what outlived its tab, the project takes its sheets, itself and its two
/// pages. The rest was saved, discarded or kept before it closes.
#[test]
fn a_project_close_sweeps_its_parked_sheets_only() {
    let gone = kinds_where(|world, doc| {
        let path = world.path(doc);
        park(world, doc);
        close_project(world, &[]);
        !world.holds(doc, &path)
    });
    let want = [Doc::Sheet, Doc::Project, Doc::Notebook, Doc::Report];
    assert_eq!(gone, want);
}

/// A sheet kept for another project, and one in a folder the project does not
/// reach, stay with the version their next save expects.
#[test]
fn a_project_close_leaves_a_sheet_that_is_not_its_own() {
    let mut world = World::new();
    let (own, kept) = (world.path(Doc::Sheet), world.dir.path().join("k.snxsch"));
    let elsewhere = world.dir.path().join("other").join("e.snxsch");
    park(&mut world, Doc::Sheet);
    let docs = &mut world.app.document_state;
    for path in [&kept, &elsewhere] {
        let engine = signex_engine::Engine::new(Default::default()).unwrap();
        docs.insert_engine(path.clone(), engine);
    }
    for path in [&own, &kept, &elsewhere] {
        docs.set_save_baseline(path.clone(), ContentHash::of(b"read"));
    }

    close_project(&mut world, std::slice::from_ref(&kept));

    let docs = &world.app.document_state;
    for (path, stays) in [(&own, false), (&kept, true), (&elsewhere, true)] {
        assert_eq!(docs.engines.contains_key(path), stays, "{path:?}");
        let baseline = docs.document_saves.baseline(path);
        assert_eq!(baseline.is_some(), stays, "{path:?}");
    }
}

#[test]
fn the_path_operations_act_the_same_with_the_kinds_in_reverse_order() {
    in_reverse_order(a_project_folder_rename_moves_every_open_or_parked_document_but_a_row);
    in_reverse_order(a_project_folder_rename_moves_what_only_the_kind_still_names);
    in_reverse_order(a_library_rename_moves_the_open_documents_and_every_tab);
    in_reverse_order(a_library_rename_moves_what_only_the_kind_still_names);
    in_reverse_order(only_a_board_stays_behind_when_another_is_open_at_its_new_path);
    in_reverse_order(a_deleted_file_takes_the_document_and_its_unsaved_mark);
    in_reverse_order(an_excluded_file_takes_the_parked_document_and_its_unsaved_mark);
    in_reverse_order(a_project_close_sweeps_its_parked_sheets_only);
    in_reverse_order(a_project_close_leaves_a_sheet_that_is_not_its_own);
}
