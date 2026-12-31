//! The save of each kind once it is asked: which saves go on after they
//! waited behind another write.

use super::{ALL, Doc, World};
use crate::app::handlers::document_files::begin_again;
use crate::app::state::document_kinds::in_reverse_order;

/// The saves of a symbol, a footprint and a row never wait there: their
/// paths are taken for a sheet's, which holds none.
#[test]
fn a_save_that_waited_goes_on_for_seven_kinds() {
    for doc in ALL {
        let mut world = World::new();
        crate::test_adapter::saves_to_disk(&mut world.app);
        let path = world.path(doc);
        let asked_by = world.app.window_subject();
        let begun = begin_again(&mut world.app, path, asked_by, None);
        let refused = begun.err().map(|error| error.to_string());
        let is_refused = matches!(doc, Doc::Symbol | Doc::Footprint | Doc::Row);
        assert_eq!(refused.is_some(), is_refused, "{doc:?}: {refused:?}");
    }
}

#[test]
fn every_save_goes_the_same_way_with_the_kinds_in_reverse_order() {
    in_reverse_order(a_save_that_waited_goes_on_for_seven_kinds);
}
