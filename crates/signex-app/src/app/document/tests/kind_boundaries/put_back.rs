//! What `restore_revisions` asks each kind: when its history last changed in
//! a way no step shows, whether it can be put back as one step of its own,
//! and whether the person has a step to redo, which that step would drop.

use super::steps::KEYED;
use super::{Doc, World};
use crate::app::command::agent_edit_restore_busy_tests::{refusal, restore};
use crate::app::document::UndoTarget;
use crate::app::state::document_kinds::in_reverse_order;

/// A sheet and a board are put back on a way of their own.
const PUT_BACK: [Doc; 4] = [Doc::Symbol, Doc::Footprint, Doc::Diagram, Doc::Row];

#[test]
fn a_library_document_says_when_its_history_changed() {
    let world = World::new();
    for doc in KEYED {
        let changed = (world.app.document_state).history_changed_at(&world.key(doc));
        assert_eq!(changed.is_some(), PUT_BACK.contains(&doc), "{doc:?}");
    }
}

#[test]
fn a_library_document_is_put_back_by_its_own_history() {
    for doc in KEYED {
        let mut world = World::new();
        let key = world.key(doc);
        let app = &mut world.app;
        let now = signex_engine::latest_revision();
        let views = &mut app.library.editors;
        let put_back = (app.document_state).restore_library_revision(&key, views, now);
        assert_eq!(put_back.is_some(), PUT_BACK.contains(&doc), "{doc:?}");
    }
}

/// A new step would drop the one the person can still redo.
fn refused_over_a_redo(world: &mut World, doc: Doc) -> String {
    let named = world.named(doc);
    refusal(restore(
        &mut world.app,
        &named,
        signex_engine::latest_revision(),
    ))
}

fn undone(doc: Doc) -> World {
    let mut world = World::new();
    world.show(doc);
    world.give_step(doc);
    let target = UndoTarget::Document(world.key(doc));
    assert!(world.app.step_undo_target(&target, true), "{doc:?}");
    world
}

#[test]
fn a_step_the_person_can_redo_stops_a_restore() {
    for doc in KEYED {
        let refused = refused_over_a_redo(&mut undone(doc), doc);
        let want = if doc == Doc::Project {
            " is a project file; "
        } else {
            " has a step the person undid and can redo, "
        };
        assert!(refused.contains(want), "{doc:?}: {refused}");
    }
}

/// Its window's Undo offers nothing then; the step is kept all the same.
#[test]
fn a_board_kept_without_its_tab_keeps_its_redo() {
    let mut world = undone(Doc::Board);
    let _ = world.app.close_tab_parking_dirty(world.tab_of(Doc::Board));
    let refused = refused_over_a_redo(&mut world, Doc::Board);
    assert!(refused.contains(" can redo, "), "{refused}");
}

#[test]
fn a_document_is_put_back_the_same_with_the_kinds_in_reverse_order() {
    in_reverse_order(a_library_document_says_when_its_history_changed);
    in_reverse_order(a_library_document_is_put_back_by_its_own_history);
    in_reverse_order(a_step_the_person_can_redo_stops_a_restore);
    in_reverse_order(a_board_kept_without_its_tab_keeps_its_redo);
}
