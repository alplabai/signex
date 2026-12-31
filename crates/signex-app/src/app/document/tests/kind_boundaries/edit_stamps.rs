//! What the stamp a read back is compared with tells of each kind (#859): a
//! kind it leaves out would lose an edit made while its file was read.

use std::path::Path;

use super::steps::KEYED;
use super::{ALL, Doc, World};
use crate::app::restore_job::EditStamp;
use crate::app::state::document_kinds::in_reverse_order;

const STAMPED: [Doc; 5] = [
    Doc::Sheet,
    Doc::Board,
    Doc::Symbol,
    Doc::Footprint,
    Doc::Diagram,
];

impl World {
    fn stamp(&self, doc: Doc) -> EditStamp {
        self.app.document_state.edit_stamp(&self.path(doc))
    }

    /// The stamp of a path nothing is held at.
    fn stamp_of_nothing(&self) -> EditStamp {
        let path = Path::new("/nothing/here");
        self.app.document_state.edit_stamp(path)
    }
}

#[test]
fn an_edit_moves_the_stamp_of_every_kind_a_read_replaces() {
    let moved: Vec<Doc> = (KEYED.into_iter())
        .filter(|doc| {
            let mut world = World::new();
            let before = world.stamp(*doc);
            world.give_step(*doc);
            world.stamp(*doc) != before
        })
        .collect();
    assert_eq!(moved, STAMPED);
}

#[test]
fn the_other_kinds_have_the_stamp_of_nothing() {
    let world = World::new();
    for doc in ALL {
        let is_held = world.stamp(doc) != world.stamp_of_nothing();
        assert_eq!(is_held, STAMPED.contains(&doc), "{doc:?}");
    }
}

/// A read goes to a tab, which a parked board has none of.
#[test]
fn a_board_kept_without_its_tab_has_the_stamp_of_nothing() {
    let mut world = World::new();
    let _ = world.app.close_tab_parking_dirty(world.tab_of(Doc::Board));
    assert!(world.holds(Doc::Board, &world.path(Doc::Board)));
    assert_eq!(world.stamp(Doc::Board), world.stamp_of_nothing());
}

/// A save is no edit.
#[test]
fn a_dirty_mark_is_not_part_of_the_stamp() {
    for doc in ALL {
        let mut world = World::new();
        let (path, before) = (world.path(doc), world.stamp(doc));
        world.app.document_state.mark_document_clean(&path);
        assert_eq!(world.stamp(doc), before, "{doc:?}");
    }
}

/// A sheet's reload compares the one with the other.
#[test]
fn a_sheet_has_one_stamp() {
    let world = World::new();
    let own = (world.app.document_state).sheet_stamp(&world.path(Doc::Sheet));
    assert_eq!(world.stamp(Doc::Sheet), own);
    let nothing = (world.app.document_state).sheet_stamp(Path::new("/nothing/here"));
    assert_eq!(world.stamp_of_nothing(), nothing);
}

#[test]
fn the_stamp_is_the_same_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 5] = [
        an_edit_moves_the_stamp_of_every_kind_a_read_replaces,
        the_other_kinds_have_the_stamp_of_nothing,
        a_board_kept_without_its_tab_has_the_stamp_of_nothing,
        a_dirty_mark_is_not_part_of_the_stamp,
        a_sheet_has_one_stamp,
    ];
    for check in checks {
        in_reverse_order(check);
    }
}
