//! What a document of each kind says of itself: unsaved, being saved, not
//! saved and why, read-only. The document list and Save All read it.

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable;

use super::{ALL, Doc, World};
use crate::app::contracts::{SaveAllNext, SaveAllSettle};
use crate::app::core::save_refusal::SaveRefusal;
use crate::app::document_ids::DocumentKind;
use crate::app::state::document_kinds::{
    DocumentStatus, ReadOnly, SaveStatus, document_kinds, document_status, in_reverse_order,
};

/// What the document list says of one document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Listed {
    dirty: bool,
    saving: bool,
    read_only: bool,
}

/// The kinds the document list leaves out.
const NOT_LISTED: [Doc; 3] = [Doc::Notebook, Doc::Report, Doc::Job];

/// `doc` as the document list shows it; `None` when it does not.
fn listed(world: &World, doc: Doc) -> Option<Listed> {
    let path = world.path(doc);
    let entries = world.app.document_state.all_document_entries(&[]);
    let mut found = entries.iter().filter(|entry| match doc {
        Doc::Row => entry.kind == DocumentKind::Component,
        _ => entry.path.as_ref() == Some(&path),
    });
    let entry = found.next()?;
    assert!(found.next().is_none(), "{doc:?} is listed twice");
    Some(Listed {
        dirty: entry.dirty,
        saving: entry.saving,
        read_only: entry.read_only,
    })
}

/// The list shows every kind but three, each as `want` says.
fn assert_listed(world: &World, want: impl Fn(Doc) -> Listed) {
    for doc in ALL {
        let want = (!NOT_LISTED.contains(&doc)).then(|| want(doc));
        assert_eq!(listed(world, doc), want, "{doc:?}");
    }
}

/// Every document of `world` as its file holds it.
fn clean(world: &mut World) {
    for doc in ALL {
        let path = world.path(doc);
        world.app.document_state.mark_document_clean(&path);
    }
    let diagram = world.path(Doc::Diagram);
    let docs = &mut world.app.document_state;
    for row in docs.row_drafts.values_mut() {
        row.dirty = false;
    }
    let editor = docs.block_diagrams.editors.get_mut(&diagram).unwrap();
    editor.saved = Some(editor.diagram.clone());
}

#[test]
fn the_document_list_says_which_documents_are_unsaved() {
    let mut world = World::new();
    assert_listed(&world, |_| Listed {
        dirty: true,
        ..Listed::default()
    });
    clean(&mut world);
    assert_listed(&world, |_| Listed::default());
}

/// A diagram's writes are counted by its own slice, and a row has no file.
#[test]
fn the_document_list_says_which_documents_are_being_saved() {
    let mut world = World::new();
    clean(&mut world);
    for doc in ALL {
        let path = world.path(doc);
        let _ = world.app.document_state.document_saves.begin(path, vec![]);
    }
    let saving = |saving| Listed {
        saving,
        ..Listed::default()
    };
    assert_listed(&world, |doc| {
        saving(!matches!(doc, Doc::Diagram | Doc::Row))
    });

    let mut world = World::new();
    clean(&mut world);
    let diagram = world.path(Doc::Diagram);
    let docs = &mut world.app.document_state;
    docs.block_diagrams.saving.insert(diagram);
    assert_listed(&world, |doc| saving(doc == Doc::Diagram));
}

/// Make every document read-only that can be: read from a newer minor of its
/// format, or, for a symbol, repaired as it was read. The project is read
/// from a newer minor too, which leaves it editable.
pub(super) fn make_read_only(world: &mut World) {
    let path = |doc| world.path(doc);
    let (sheet, board) = (path(Doc::Sheet), path(Doc::Board));
    let (symbol, diagram) = (path(Doc::Symbol), path(Doc::Diagram));
    let docs = &mut world.app.document_state;

    let mut newer = signex_types::schematic::SchematicSheet::default();
    newer.unknown.newer_minor_source = Some("snxsch/1.99".into());
    docs.insert_engine(sheet, signex_engine::Engine::new(newer).unwrap());

    let mut newer = super::super::save_routing::board();
    newer.unknown.newer_minor_source = Some("snxpcb/1.99".into());
    let engine = signex_engine::pcb::BoardEngine::new(newer, 1);
    docs.boards.insert(board, engine);

    let editor = docs.symbol_editors.get_mut(&symbol).unwrap();
    editor.draft.open_repaired(1);
    assert!(editor.draft.is_read_only());

    let project = &mut docs.projects[0].data;
    project.unknown.newer_minor_source = Some("snxprj/1.99".into());
    assert!(project.is_from_newer_minor());

    let editor = docs.block_diagrams.editors.get_mut(&diagram).unwrap();
    editor.token = "snxblk/1.99".into();
}

/// Why `doc` is read-only after [`make_read_only`]; `None` for one that is
/// not.
pub(super) fn read_only_cause(doc: Doc) -> Option<ReadOnly> {
    let newer = |token: &str| Some(ReadOnly::NewerFormat(token.to_owned()));
    match doc {
        Doc::Sheet => newer("snxsch/1.99"),
        Doc::Board => newer("snxpcb/1.99"),
        Doc::Diagram => newer("snxblk/1.99"),
        Doc::Symbol => Some(ReadOnly::Repaired),
        // A project of a newer format takes most edits; its save is refused.
        Doc::Project => None,
        Doc::Footprint | Doc::Row | Doc::Notebook | Doc::Report | Doc::Job => None,
    }
}

/// What refuses the save of `doc` after [`make_read_only`].
fn save_refusal(doc: Doc) -> Option<SaveRefusal> {
    if doc == Doc::Project {
        return Some(SaveRefusal::NewerFormat("snxprj/1.99".into()));
    }
    read_only_cause(doc).map(|cause| match cause {
        ReadOnly::NewerFormat(token) => SaveRefusal::NewerFormat(token),
        ReadOnly::Repaired => SaveRefusal::Repaired,
        ReadOnly::LibraryDevice(_) | ReadOnly::BodiesPending => unreachable!("not made here"),
    })
}

#[test]
fn the_document_list_calls_every_read_only_document_read_only() {
    let mut world = World::new();
    make_read_only(&mut world);
    assert_listed(&world, |doc| Listed {
        dirty: true,
        saving: false,
        read_only: read_only_cause(doc).is_some(),
    });
}

/// Close the board's tab with its unsaved edits kept.
pub(super) fn park_board(world: &mut World) {
    let path = world.path(Doc::Board);
    let docs = &mut world.app.document_state;
    docs.tabs.retain(|tab| tab.path != path);
    let engine = docs.boards.remove(&path).expect("the board is held");
    docs.parked_pcb_boards.insert(path, engine);
}

/// A board whose tab closed while it was unsaved is listed as it was.
#[test]
fn the_document_list_says_the_same_of_a_board_with_no_tab() {
    let mut world = World::new();
    make_read_only(&mut world);
    park_board(&mut world);
    let want = Listed {
        dirty: true,
        saving: false,
        read_only: true,
    };
    assert_eq!(listed(&world, Doc::Board), Some(want));
}

/// What Save All says of `path`, a file it left unsaved.
fn save_all_says(world: &mut World, path: &Path) -> String {
    let _ = world.app.handle_save_all_settled(SaveAllSettle {
        next: SaveAllNext::Nothing,
        items: 1,
        paths: vec![path.to_path_buf()],
        failed: Vec::new(),
        rows: Vec::new(),
        batch: 1,
        case_variants: Vec::new(),
        stopped: Vec::new(),
    });
    let notice = world.app.document_view.error_notice.take();
    notice.expect("Save All reports it").detail.render_en_us()
}

fn assert_says(world: &mut World, path: &Path, reason: &str) {
    let said = save_all_says(world, path);
    assert!(said.contains(reason), "{}: {said}", path.display());
}

/// The records speak first, for a file no kind holds too; then what the
/// notebook keeps itself.
#[test]
fn save_all_names_the_reason_the_records_hold_then_the_notebooks_own() {
    const MEANWHILE: &str = "it changed while it was being saved";
    let mut world = World::new();
    for doc in ALL.into_iter().filter(|doc| *doc != Doc::Row) {
        let path = world.path(doc);
        assert_says(&mut world, &path, MEANWHILE);
    }

    let docs = &mut world.app.document_state;
    let notebook = docs.notebooks.values_mut().next().unwrap();
    notebook.save_error = Some("the notebook's own reason".into());
    let path = world.path(Doc::Notebook);
    assert_says(&mut world, &path, "the notebook's own reason");
    let report = world.path(Doc::Report);
    assert_says(&mut world, &report, MEANWHILE);

    let held_by_none: PathBuf = world.dir.path().join("gone.snxsch");
    let docs = &mut world.app.document_state;
    docs.mark_document_dirty(&held_by_none);
    let files = ALL.into_iter().filter(|doc| *doc != Doc::Row);
    let mut paths: Vec<PathBuf> = files.map(|doc| world.path(doc)).collect();
    paths.push(held_by_none);
    for path in paths {
        let saves = &mut world.app.document_state.document_saves;
        saves.record_failure(path.clone(), "the recorded reason".into());
        assert_says(&mut world, &path, "the recorded reason");
    }
}

/// Every kind but a row answers for its document, and one kind only.
#[test]
fn one_kind_says_how_each_document_stands() {
    let mut world = World::new();
    make_read_only(&mut world);
    for doc in ALL {
        let (docs, path) = (&world.app.document_state, world.path(doc));
        let kinds = document_kinds().into_iter();
        let mut said = kinds.filter_map(|kind| kind.status(docs, &path));
        let status = said.next();
        assert!(said.next().is_none(), "{doc:?} is answered twice");
        let want = (doc != Doc::Row).then_some(DocumentStatus {
            is_unsaved: true,
            save: SaveStatus {
                is_running: false,
                last_failure: None,
            },
            read_only: read_only_cause(doc),
            save_refused: save_refusal(doc),
        });
        assert_eq!(status, want, "{doc:?}");
    }
}

/// A notebook keeps both itself, and says both at once.
#[test]
fn a_notebook_can_be_saving_and_still_name_its_last_failure() {
    let mut world = World::new();
    let path = world.path(Doc::Notebook);
    let docs = &mut world.app.document_state;
    let notebook = docs.notebooks.values_mut().next().unwrap();
    notebook.saving = true;
    notebook.save_error = Some("why".into());
    let status = document_status(docs, &path).expect("the notebook is held");
    let both = SaveStatus {
        is_running: true,
        last_failure: Some("why".into()),
    };
    assert_eq!(status.save, both);
}

#[test]
fn every_status_reads_the_same_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 7] = [
        one_kind_says_how_each_document_stands,
        a_notebook_can_be_saving_and_still_name_its_last_failure,
        the_document_list_says_the_same_of_a_board_with_no_tab,
        the_document_list_says_which_documents_are_unsaved,
        the_document_list_says_which_documents_are_being_saved,
        the_document_list_calls_every_read_only_document_read_only,
        save_all_names_the_reason_the_records_hold_then_the_notebooks_own,
    ];
    for check in checks {
        in_reverse_order(check);
    }
}
