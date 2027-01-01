//! Which unsaved marks of a document a landed save, a discard and a released
//! hold clear, kind by kind, and which stay when the document changed after
//! its bytes were taken. A mark cleared too early is lost work.

use std::path::Path;
use std::sync::Arc;

use signex_types::block_diagram::BlockDiagram;
use signex_types::document_id::DocumentId;

use super::steps::KEYED;
use super::{ALL, Doc, World, kinds_where};
use crate::app::document::UndoTarget;
use crate::app::state::document_kinds::in_reverse_order;
use crate::app::state::{CommitBytes, DocumentState};

type Clear = fn(&mut DocumentState, &Path);

/// The four ways a document's marks go: the save of what is on screen, a
/// draft's landed save, a discard, and a landed save that records nothing.
const CLEARS: [(&str, Clear); 4] = [
    ("clean", DocumentState::mark_document_clean),
    ("landed draft", DocumentState::mark_landed_draft_clean),
    ("discard", DocumentState::clear_document_dirty),
    ("landed", DocumentState::clear_saved_document_dirty),
];

impl World {
    /// The document as a save just left it.
    fn save(&mut self, doc: Doc) {
        let path = self.path(doc);
        self.app.document_state.mark_document_clean(&path);
    }

    fn is_dirty(&self, doc: Doc) -> bool {
        self.app.document_state.is_document_dirty(&self.path(doc))
    }

    /// Undo or redo `doc` from its window.
    fn step(&mut self, doc: Doc, undo: bool) {
        let target = UndoTarget::Document(self.key(doc));
        assert!(self.app.step_undo_target(&target, undo), "{doc:?}: {undo}");
    }

    /// The revision a save of the sheet or board takes its bytes at.
    fn save_revision(&self, doc: Doc) -> u64 {
        let (docs, path) = (&self.app.document_state, self.path(doc));
        match doc {
            Doc::Sheet => docs.engines[&path].revision(),
            _ => docs.pcb_revisions.get(&path).copied().unwrap_or(0),
        }
    }
}

#[test]
fn every_way_clears_the_mark_of_every_kind() {
    for (name, clear) in CLEARS {
        for doc in ALL {
            let mut world = World::new();
            let path = world.path(doc);
            world.save(doc);
            let docs = &mut world.app.document_state;
            docs.hold_document_dirty(&path);
            clear(docs, &path);
            assert!(!docs.is_document_dirty(&path), "{name}: {doc:?}");
            docs.sync_history_dirty(&path);
            assert!(!docs.is_document_dirty(&path), "{name}: {doc:?} again");
        }
    }
}

/// A row's own save clears its flag, by its address.
#[test]
fn no_way_by_path_clears_the_flag_of_a_row() {
    for (name, clear) in CLEARS {
        let mut world = World::new();
        let path = world.path(Doc::Row);
        let docs = &mut world.app.document_state;
        clear(docs, &path);
        assert!(docs.row_drafts.values().all(|draft| draft.dirty), "{name}");
    }
}

/// Whether the document reads unsaved after an Undo, and after the Redo, of
/// an edit made before its marks were cleared.
fn unsaved_after_steps(clear: Clear, doc: Doc) -> (bool, bool) {
    let mut world = World::new();
    world.save(doc);
    world.show(doc);
    world.give_step(doc);
    let path = world.path(doc);
    clear(&mut world.app.document_state, &path);
    assert!(!world.is_dirty(doc), "{doc:?}");
    world.step(doc, true);
    let undone = world.is_dirty(doc);
    world.step(doc, false);
    (undone, world.is_dirty(doc))
}

/// Only the first way says that the file holds what is on screen. After the
/// others the state of the save before counts: a project forgot it, and a
/// diagram that was never saved has none.
#[test]
fn only_a_save_of_what_is_on_screen_moves_the_save_point() {
    for (name, clear) in CLEARS {
        for doc in KEYED.into_iter().filter(|doc| *doc != Doc::Row) {
            let want = match (doc, name) {
                (Doc::Diagram, _) => (true, true),
                (_, "clean") => (true, false),
                (Doc::Project, _) => (true, true),
                _ => (false, true),
            };
            assert_eq!(unsaved_after_steps(clear, doc), want, "{name}: {doc:?}");
        }
    }
}

#[test]
fn every_way_drops_the_board_kept_without_its_tab() {
    for (name, clear) in CLEARS {
        let mut world = World::new();
        let path = world.path(Doc::Board);
        let _ = world.app.close_tab_parking_dirty(world.tab_of(Doc::Board));
        assert!(world.holds(Doc::Board, &path));
        clear(&mut world.app.document_state, &path);
        assert!(!world.holds(Doc::Board, &path), "{name}");
    }
}

/// A path no draft backs keeps its entry: nothing else says it is unsaved.
#[test]
fn a_released_hold_goes_for_a_draft_only() {
    let released = kinds_where(|world, doc| {
        world.save(doc);
        let path = world.path(doc);
        let docs = &mut world.app.document_state;
        docs.keep_document_dirty_until_saved(&path);
        docs.release_save_hold(&path);
        !docs.is_document_stored_dirty(&path)
    });
    assert_eq!(released, [Doc::Symbol, Doc::Footprint]);
}

#[test]
fn a_draft_keeps_the_mark_of_an_edit_itself() {
    let by_editor = kinds_where(|world, doc| {
        world.save(doc);
        let path = world.path(doc);
        let docs = &mut world.app.document_state;
        docs.mark_document_dirty(&path);
        assert!(docs.is_document_dirty(&path), "{doc:?}");
        !docs.is_document_stored_dirty(&path)
    });
    assert_eq!(by_editor, [Doc::Symbol, Doc::Footprint]);
}

#[test]
fn an_edit_of_a_sheet_or_a_project_outdates_the_erc_results() {
    let outdates = |mark: Clear| {
        kinds_where(|world, doc| {
            let path = world.path(doc);
            let docs = &mut world.app.document_state;
            let before = docs.sheet_edit_epoch;
            mark(docs, &path);
            docs.sheet_edit_epoch != before
        })
    };
    let by_edit = outdates(DocumentState::mark_document_dirty);
    assert_eq!(by_edit, [Doc::Sheet, Doc::Project]);
    let by_look = outdates(DocumentState::mark_document_dirty_display_only);
    assert!(by_look.is_empty(), "{by_look:?}");
}

/// The history of a sheet and a board alone says whether they are saved.
#[test]
fn a_history_away_from_its_save_point_marks_a_sheet_and_a_board() {
    let marked: Vec<Doc> = (KEYED.into_iter())
        .filter(|doc| {
            let mut world = World::new();
            world.save(*doc);
            world.give_step(*doc);
            let path = world.path(*doc);
            let docs = &mut world.app.document_state;
            docs.clear_saved_document_dirty(&path);
            docs.sync_history_dirty(&path);
            docs.is_document_stored_dirty(&path)
        })
        .collect();
    assert_eq!(marked, [Doc::Sheet, Doc::Board]);
}

/// The file holds the older bytes, which no step brings back exactly.
#[test]
fn a_sheet_or_board_edited_during_its_write_stays_unsaved_and_so_does_its_undo() {
    for doc in [Doc::Sheet, Doc::Board] {
        let mut world = World::new();
        world.save(doc);
        world.show(doc);
        let (path, taken) = (world.path(doc), world.save_revision(doc));
        let docs = &mut world.app.document_state;
        assert!(docs.save_landed(&path, taken), "{doc:?}");
        assert!(!world.is_dirty(doc), "{doc:?}: unchanged");

        world.give_step(doc);
        let docs = &mut world.app.document_state;
        assert!(!docs.save_landed(&path, taken), "{doc:?}");
        assert!(world.is_dirty(doc), "{doc:?}: edited");
        world.step(doc, true);
        assert!(world.is_dirty(doc), "{doc:?}: undone");
    }
}

/// The bytes that landed are one of the project's own states, so an Undo
/// back to them is clean.
#[test]
fn a_project_edited_during_its_write_stays_unsaved_until_its_undo() {
    let mut world = World::new();
    world.save(Doc::Project);
    world.show(Doc::Project);
    let path = world.path(Doc::Project);
    let docs = &mut world.app.document_state;
    let id = docs.projects[0].id;
    let taken = signex_types::project::encode_project(&docs.projects[0].data).unwrap();
    let job = docs.document_saves.begin(path.clone(), taken.clone());
    let saved = CommitBytes {
        bytes: Arc::new(taken),
        sequence: job.sequence(),
        asked_by: None,
    };
    world.give_step(Doc::Project);
    let docs = &mut world.app.document_state;
    docs.document_saves.finish(&path);
    assert!(!docs.project_save_landed(id, &path, &saved));
    assert!(world.is_dirty(Doc::Project), "edited");
    world.step(Doc::Project, true);
    assert!(!world.is_dirty(Doc::Project), "undone");
}

/// The hold goes, and the editor's own flag says the edit is not saved.
#[test]
fn a_draft_edited_during_its_write_stays_unsaved_until_its_undo() {
    for doc in [Doc::Symbol, Doc::Footprint] {
        let mut world = World::new();
        world.save(doc);
        world.show(doc);
        let path = world.path(doc);
        let docs = &mut world.app.document_state;
        docs.keep_document_dirty_until_saved(&path);
        world.give_step(doc);
        let docs = &mut world.app.document_state;
        docs.mark_document_dirty(&path);
        docs.release_save_hold(&path);
        assert!(world.is_dirty(doc), "{doc:?}: edited");
        world.step(doc, true);
        assert!(!world.is_dirty(doc), "{doc:?}: undone");
    }
}

#[test]
fn a_diagram_is_saved_only_when_it_equals_what_was_written() {
    let mut world = World::new();
    let path = world.path(Doc::Diagram);
    let other = BlockDiagram::with_id(DocumentId::new());
    for is_same in [true, false] {
        let docs = &mut world.app.document_state;
        let editor = docs.block_diagrams.editors.get_mut(&path).unwrap();
        let written = if is_same {
            editor.diagram.clone()
        } else {
            other.clone()
        };
        editor.note_saved(written);
        docs.sync_block_diagram_dirty_flag(&path);
        assert_eq!(world.is_dirty(Doc::Diagram), !is_same);
    }
}

#[test]
fn the_marks_go_the_same_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 12] = [
        every_way_clears_the_mark_of_every_kind,
        no_way_by_path_clears_the_flag_of_a_row,
        only_a_save_of_what_is_on_screen_moves_the_save_point,
        every_way_drops_the_board_kept_without_its_tab,
        a_released_hold_goes_for_a_draft_only,
        a_draft_keeps_the_mark_of_an_edit_itself,
        an_edit_of_a_sheet_or_a_project_outdates_the_erc_results,
        a_history_away_from_its_save_point_marks_a_sheet_and_a_board,
        a_sheet_or_board_edited_during_its_write_stays_unsaved_and_so_does_its_undo,
        a_project_edited_during_its_write_stays_unsaved_until_its_undo,
        a_draft_edited_during_its_write_stays_unsaved_until_its_undo,
        a_diagram_is_saved_only_when_it_equals_what_was_written,
    ];
    for check in checks {
        in_reverse_order(check);
    }
}
