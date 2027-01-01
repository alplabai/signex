//! Which documents the revision tracker compares (ADR-0008 D7). Every other
//! kind reports its changes itself.

use std::path::Path;

use super::{Doc, World, kinds_where};
use crate::app::state::document_kinds::in_reverse_order;

const TRACKED: [Doc; 3] = [Doc::Sheet, Doc::Symbol, Doc::Footprint];

fn revision(world: &World, path: &Path) -> Option<u64> {
    world.app.document_state.document_revision(path)
}

#[test]
fn the_tracker_compares_a_sheet_and_the_two_library_drafts() {
    let held = kinds_where(|world, doc| {
        let path = world.path(doc);
        world.app.document_state.holds_document(&path)
    });
    assert_eq!(held, TRACKED);
}

/// A document installed with no open to vouch for it counts as changed once,
/// and not again while its state stays.
#[test]
fn a_tracked_document_that_was_not_opened_counts_as_one_change() {
    let changed = kinds_where(|world, doc| {
        let path = world.path(doc);
        let before = revision(world, &path);
        world.app.document_state.track_document_revisions();
        let counted = revision(world, &path);
        world.app.document_state.track_document_revisions();
        assert_eq!(revision(world, &path), counted, "{doc:?}: counted twice");
        counted != before
    });
    assert_eq!(changed, TRACKED);
}

/// The file an open just read is no change; the open of any other kind
/// leaves the tracker as it was.
#[test]
fn a_document_that_was_just_opened_is_no_change() {
    let changed = kinds_where(|world, doc| {
        let path = world.path(doc);
        let before = revision(world, &path);
        world.app.document_state.note_document_opened(&path);
        world.app.document_state.track_document_revisions();
        revision(world, &path) != before
    });
    assert!(changed.is_empty(), "{changed:?}");
}

#[test]
fn the_tracker_compares_the_same_with_the_kinds_in_reverse_order() {
    in_reverse_order(the_tracker_compares_a_sheet_and_the_two_library_drafts);
    in_reverse_order(a_tracked_document_that_was_not_opened_counts_as_one_change);
    in_reverse_order(a_document_that_was_just_opened_is_no_change);
}
