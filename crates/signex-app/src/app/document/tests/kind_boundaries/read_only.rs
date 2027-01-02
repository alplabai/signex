//! Whether a document can be edited has one answer. The document list,
//! `query_document_holders` and a real edit are asked about the same document
//! and compared. A lease and a refused save are kept apart from a read-only
//! state.

use serde_json::{Value, json};
use signex_engine::ProjectGeneralCommand;
use uuid::Uuid;

use super::status::{make_read_only, park_board, read_only_cause};
use super::{Doc, World};
use crate::app::BoardEditError;
use crate::app::command::queries::tests::answer;
use crate::app::core::block_diagram_edit::DiagramEdit;
use crate::app::core::block_diagram_refusal::Refusal;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::read_only_project::ReadOnlyProjectSave;

/// The documents the list shows and that have a file.
pub(super) const WITH_FILE: [Doc; 6] = [
    Doc::Sheet,
    Doc::Board,
    Doc::Symbol,
    Doc::Footprint,
    Doc::Diagram,
    Doc::Project,
];

fn listed_read_only(world: &World, doc: Doc) -> bool {
    let path = world.path(doc);
    let entries = world.app.document_state.all_document_entries(&[]);
    let mut found = entries
        .iter()
        .filter(|entry| entry.path.as_ref() == Some(&path));
    found.next().expect("the document is listed").read_only
}

pub(super) fn holders(world: &mut World, doc: Doc) -> Value {
    let operand = format!("document={}", world.path(doc).display());
    answer(&mut world.app, "query_document_holders", &[&operand])
}

/// Does `doc` refuse an edit because it is read-only? A refused save is no
/// answer to this: a document can take edits and refuse its save.
pub(super) fn refuses_edit(world: &mut World, doc: Doc) -> bool {
    let path = world.path(doc);
    let app = &mut world.app;
    match doc {
        Doc::Sheet => app.document_state.admit_edit(Some(path)).is_err(),
        Doc::Board => {
            let edited = app.execute_board_commands(&path, Vec::new(), None);
            matches!(edited, Err(BoardEditError::ReadOnly(_)))
        }
        Doc::Diagram => {
            let edited = app.edit_block_diagram(&path, DiagramEdit::RemoveBlock(Uuid::nil()));
            matches!(edited, Err(Refusal::ReadOnly { .. }))
        }
        Doc::Symbol => {
            let draft = &app.document_state.symbol_editors[&path].draft;
            let (file, revision) = (draft.file.clone(), draft.revision());
            let docs = &mut app.document_state;
            docs.replace_symbol_draft(&path, file, revision).is_err()
        }
        Doc::Footprint => {
            let draft = &app.document_state.footprint_editors[&path].draft;
            let (file, revision) = (draft.file.clone(), draft.revision());
            let docs = &mut app.document_state;
            docs.replace_footprint_draft(&path, file, revision).is_err()
        }
        Doc::Project => {
            const EDITED: &str = "edited by the test";
            let id = app.document_state.projects[0].id;
            app.apply_project_general(id, ProjectGeneralCommand::SetDescription(EDITED.into()));
            let project = &app.document_state.projects[0].data;
            project.description.as_deref() != Some(EDITED)
        }
        Doc::Row | Doc::Notebook | Doc::Report | Doc::Job => {
            panic!("{doc:?} is not asked here")
        }
    }
}

fn assert_all_agree(world: &mut World, doc: Doc, is_read_only: bool) {
    assert_eq!(refuses_edit(world, doc), is_read_only, "{doc:?}: the edit");
    assert_eq!(listed_read_only(world, doc), is_read_only, "{doc:?}: list");
    let answer = holders(world, doc);
    assert_eq!(answer["editable"], !is_read_only, "{doc:?}: {answer}");
}

#[test]
fn a_writable_document_is_editable_for_the_list_the_query_and_the_edit() {
    for doc in WITH_FILE {
        let mut world = World::new();
        assert_all_agree(&mut world, doc, false);
        assert_eq!(holders(&mut world, doc)["holders"], json!([]), "{doc:?}");
    }
}

#[test]
fn a_read_only_document_is_so_for_the_list_the_query_and_the_edit() {
    for doc in WITH_FILE {
        let mut world = World::new();
        make_read_only(&mut world);
        assert_all_agree(&mut world, doc, read_only_cause(doc).is_some());
    }
}

/// A project of a newer format refuses its save and a few edits, and takes the
/// rest, so it is not read-only.
#[test]
fn a_project_whose_save_is_refused_still_takes_edits() {
    let mut world = World::new();
    make_read_only(&mut world);
    assert_all_agree(&mut world, Doc::Project, false);
    assert_eq!(holders(&mut world, Doc::Project)["holders"], json!([]));
    let id = world.app.document_state.projects[0].id;
    let refused = world.app.begin_project_save(id).err();
    let refused = refused.expect("the save is refused");
    assert!(ReadOnlyProjectSave::find(&refused).is_some(), "{refused}");
}

/// The query says why, in the fields it has for a sheet and a board.
#[test]
fn a_read_only_document_names_its_cause() {
    let mut world = World::new();
    make_read_only(&mut world);
    for (doc, token) in [
        (Doc::Sheet, "snxsch/1.99"),
        (Doc::Board, "snxpcb/1.99"),
        (Doc::Diagram, "snxblk/1.99"),
    ] {
        let answer = holders(&mut world, doc);
        let holder = &answer["holders"][0];
        assert_eq!(holder["kind"], "newer_format", "{doc:?}: {answer}");
        assert_eq!(holder["format"], token, "{doc:?}: {answer}");
        let reason = holder["reason"].as_str().unwrap_or_default();
        assert!(reason.contains(token), "{doc:?}: {answer}");
    }
    let answer = holders(&mut world, Doc::Symbol);
    let holder = &answer["holders"][0];
    assert_eq!(holder["kind"], "read_only", "{answer}");
    let reason = holder["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("repaired when it opened"), "{answer}");
}

/// Its edits are refused for the closed tab first; the query names the
/// format, which stays when the tab is open again.
#[test]
fn a_newer_board_with_no_tab_names_its_format_and_takes_no_edit() {
    let mut world = World::new();
    make_read_only(&mut world);
    park_board(&mut world);
    let path = world.path(Doc::Board);
    let edited = world.app.execute_board_commands(&path, Vec::new(), None);
    assert!(
        matches!(edited, Err(BoardEditError::Parked(_))),
        "{edited:?}"
    );
    assert!(listed_read_only(&world, Doc::Board));
    let answer = holders(&mut world, Doc::Board);
    assert_eq!(answer["editable"], false, "{answer}");
    assert_eq!(answer["holders"][0]["kind"], "newer_format", "{answer}");
    assert_eq!(answer["holders"][0]["format"], "snxpcb/1.99", "{answer}");
}

/// The save that writes the repair ends the read-only state everywhere.
#[test]
fn a_repaired_symbol_is_editable_again_once_its_repair_is_written() {
    let mut world = World::new();
    make_read_only(&mut world);
    assert_all_agree(&mut world, Doc::Symbol, true);
    let path = world.path(Doc::Symbol);
    let editors = &mut world.app.document_state.symbol_editors;
    editors.get_mut(&path).unwrap().draft.repair_written();
    assert_all_agree(&mut world, Doc::Symbol, false);
}

/// A lease is a hold, not a read-only state: the list does not show it.
#[test]
fn a_leased_document_is_not_listed_as_read_only() {
    for doc in WITH_FILE {
        let mut world = World::new();
        let (host, book) = holder_host();
        world.app.install_extensions(host);
        hold(&book, &world.path(doc));

        assert!(!listed_read_only(&world, doc), "{doc:?}");
        let answer = holders(&mut world, doc);
        assert_eq!(answer["editable"], false, "{doc:?}: {answer}");
        let held_by = answer["holders"].as_array().expect("holders");
        assert_eq!(held_by.len(), 1, "{doc:?}: {answer}");
        assert_eq!(held_by[0]["kind"], "lease", "{doc:?}: {answer}");
    }
}

/// Both at once are two holders, and the read-only one says nothing of the
/// lease.
#[test]
fn a_read_only_document_under_a_lease_names_both() {
    let read_only = |doc: &Doc| read_only_cause(*doc).is_some();
    for doc in WITH_FILE.into_iter().filter(read_only) {
        let mut world = World::new();
        make_read_only(&mut world);
        let (host, book) = holder_host();
        world.app.install_extensions(host);
        hold(&book, &world.path(doc));

        assert!(listed_read_only(&world, doc), "{doc:?}");
        let answer = holders(&mut world, doc);
        let held_by = answer["holders"].as_array().expect("holders");
        assert_eq!(held_by.len(), 2, "{doc:?}: {answer}");
        assert_ne!(held_by[0]["kind"], "lease", "{doc:?}: {answer}");
        let reason = held_by[0]["reason"].as_str().unwrap_or_default();
        assert!(!reason.contains(HELD_REASON), "{doc:?}: {answer}");
        assert_eq!(held_by[1]["kind"], "lease", "{doc:?}: {answer}");
    }
}
