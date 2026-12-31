//! The save of each kind once it is asked: which saves go on after they
//! waited behind another write, and what a write that landed leaves behind.

use std::path::Path;

use super::{ALL, Doc, World};
use crate::app::handlers::document_files::begin_again;
use crate::app::state::document_kinds::{in_reverse_order, save_landed_of};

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

/// Does a write of `path`, taken at `revision`, leave the document saved?
fn is_saved_by(world: &mut World, path: &Path, revision: u64) -> bool {
    save_landed_of(path)(&mut world.app.document_state, path, revision)
}

/// A sheet is one under any name no other kind claims.
#[test]
fn a_landed_write_saves_a_sheet_and_a_board_only_as_they_were_written() {
    for name in ["a.snxsch", "x.sch", "x"] {
        let mut world = World::new();
        let path = world.dir.path().join(name);
        let engine = signex_engine::Engine::new(Default::default()).unwrap();
        let revision = engine.revision();
        let docs = &mut world.app.document_state;
        docs.insert_engine(path.clone(), engine);
        assert!(is_saved_by(&mut world, &path, revision), "{name}");
        assert!(!is_saved_by(&mut world, &path, revision + 1), "{name}");
    }

    let mut world = World::new();
    let path = world.path(Doc::Board);
    let docs = &mut world.app.document_state;
    docs.pcb_revisions.insert(path.clone(), 7);
    assert!(is_saved_by(&mut world, &path, 7));
    assert!(!is_saved_by(&mut world, &path, 8));
}

/// A board whose tab closed while it was written has nothing left that could
/// have moved on; a sheet that is not held any more is not marked.
#[test]
fn a_write_of_a_closed_document_saves_a_board_and_no_sheet() {
    let mut world = World::new();
    let gone = world.dir.path().join("gone");
    for (extension, want) in [("snxpcb", true), ("standard_pcb", true), ("snxsch", false)] {
        let path = gone.with_extension(extension);
        assert_eq!(is_saved_by(&mut world, &path, 0), want, "{extension}");
    }
}

#[test]
fn every_save_goes_the_same_way_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 3] = [
        a_save_that_waited_goes_on_for_seven_kinds,
        a_landed_write_saves_a_sheet_and_a_board_only_as_they_were_written,
        a_write_of_a_closed_document_saves_a_board_and_no_sheet,
    ];
    for check in checks {
        in_reverse_order(check);
    }
}
