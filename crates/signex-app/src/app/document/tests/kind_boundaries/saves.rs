//! The save of each kind once it is asked: which saves go on after they
//! waited behind another write, and what a write that landed leaves behind.

use std::path::Path;

use super::{ALL, Doc, World, kinds_where};
use crate::app::handlers::document_files::begin_again;
use crate::app::path_ops::settle_task;
use crate::app::state::document_kinds::{
    document_kinds, in_reverse_order, names_of_other_kinds, not_saved_by_path, save_as_from,
    save_as_of, save_landed_of,
};

/// The saves of a symbol, a footprint and a row never wait there. A row has
/// no file name a kind claims, so it is taken for a sheet, which holds none.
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
    let docs = &mut world.app.document_state;
    let landed = save_landed_of(docs, path).expect("a kind saved the way a sheet is");
    landed(docs, path, revision)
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
    for (extension, want) in [("snxpcb", true), ("snxsch", false)] {
        let path = gone.with_extension(extension);
        assert_eq!(is_saved_by(&mut world, &path, 0), want, "{extension}");
    }
}

/// Two kinds are saved under another name the way a sheet is. The library
/// drafts have a dialog of their own, and a name no kind claims is a sheet's.
#[test]
fn save_as_of_a_name_is_its_kinds() {
    for (name, noun) in [
        ("a.snxsch", Some("schematic")),
        ("a.SNXPCB", Some("PCB")),
        ("a.snxsym", None),
        ("a.snxfpt", None),
        ("a.snxprj", None),
        ("a.sch", Some("schematic")),
        ("a", Some("schematic")),
    ] {
        let kind = save_as_of(Path::new(name)).ok();
        assert_eq!(kind.map(|kind| kind.noun), noun, "{name}");
    }
    let with_one = document_kinds().into_iter().filter_map(|k| k.save_as());
    assert_eq!(with_one.count(), 2);
}

/// A kind that is not saved the way a sheet is says so; with nothing held
/// under its name it is never taken for a sheet.
#[test]
fn a_kind_without_an_answer_is_refused_and_not_saved_as_a_sheet() {
    for name in ["a.snxsym", "a.snxfpt"] {
        let mut world = World::new();
        let path = world.dir.path().join(name);
        let docs = &world.app.document_state;
        assert!(save_landed_of(docs, &path).is_none(), "{name}");
        assert!(save_as_from(docs, &path).is_err(), "{name}");
        let asked_by = world.app.window_subject();
        let begun = begin_again(&mut world.app, path, asked_by, None);
        let said = begun.err().map(|error| error.to_string());
        assert_eq!(said, Some(not_saved_by_path().to_string()), "{name}");
    }
}

/// A sheet held under another kind's name is saved as the sheet it is.
#[test]
fn a_held_sheet_is_saved_as_a_sheet_under_any_name() {
    for (name, _) in names_of_other_kinds("held") {
        let mut world = World::new();
        let path = world.dir.path().join(&name);
        let engine = signex_engine::Engine::new(Default::default()).unwrap();
        let revision = engine.revision();
        world.app.document_state.insert_engine(path.clone(), engine);
        assert!(is_saved_by(&mut world, &path, revision), "{name}");
        assert!(!is_saved_by(&mut world, &path, revision + 1), "{name}");
        let docs = &world.app.document_state;
        let kind = save_as_from(docs, &path).expect("a sheet's Save As");
        assert_eq!(kind.noun, "schematic", "{name}");
    }
}

/// An engine under the path of a document its own kind holds does not take
/// that document's answer.
#[test]
fn a_document_its_own_kind_holds_keeps_its_answer_beside_an_engine() {
    for (doc, noun) in [(Doc::Board, Some("PCB")), (Doc::Symbol, None)] {
        let mut world = World::new();
        let path = world.path(doc);
        let engine = signex_engine::Engine::new(Default::default()).unwrap();
        let docs = &mut world.app.document_state;
        docs.insert_engine(path.clone(), engine);
        let kind = save_as_from(docs, &path).ok();
        assert_eq!(kind.map(|kind| kind.noun), noun, "{doc:?}");
        assert_eq!(save_landed_of(docs, &path).is_some(), noun.is_some());
    }
}

/// A name typed without an extension gets the kind's, and the refusal calls
/// the document by the kind's name for it.
#[test]
fn a_save_as_whose_tab_left_the_view_is_refused_in_the_kinds_words() {
    for (doc, extension, noun) in [
        (Doc::Sheet, "snxsch", "schematic"),
        (Doc::Board, "snxpcb", "PCB"),
    ] {
        let mut world = World::new();
        crate::test_adapter::saves_to_disk(&mut world.app);
        world.app.document_state.active_tab = world.tab_of(Doc::Project);
        let from = world.path(doc);
        let picked = world.dir.path().join("copy");
        let refused = world.app.save_sheet_as(&from, picked.clone());
        let want = format!(
            "save as {}: the active tab is no longer the {noun} {} (it was switched or closed \
             while the dialog was open) — nothing was written",
            picked.with_extension(extension).display(),
            from.display()
        );
        let said = refused.err().map(|error| error.to_string());
        assert_eq!(said, Some(want), "{doc:?}");
    }
}

/// The copy is written and the open document follows it, under the kind's
/// own extension.
#[test]
fn a_sheet_and_a_board_follow_the_copy_a_save_as_writes() {
    for (doc, extension) in [(Doc::Sheet, "snxsch"), (Doc::Board, "snxpcb")] {
        let mut world = World::new();
        crate::test_adapter::saves_to_disk(&mut world.app);
        let from = world.path(doc);
        let docs = &mut world.app.document_state;
        docs.active_tab = (docs.tabs.iter())
            .position(|tab| tab.path == from)
            .expect("the document has its tab");
        docs.active_path = (doc == Doc::Sheet).then(|| from.clone());
        let begun = world
            .app
            .save_sheet_as(&from, world.dir.path().join("copy"));
        let task = begun.expect("the copy begins");
        settle_task(&mut world.app, task);
        let copy = world.dir.path().join("copy").with_extension(extension);
        assert!(copy.exists(), "{doc:?}");
        assert!(world.holds(doc, &copy), "{doc:?} follows its copy");
        assert!(!world.holds(doc, &from), "{doc:?} left its file");
        assert!(
            !world.app.document_state.is_document_dirty(&copy),
            "{doc:?}"
        );
    }
}

/// One write may stand for two spellings of one file only where the two are
/// known to hold the same content: for a sheet alone.
#[test]
fn only_a_sheet_open_under_two_spellings_is_written_once() {
    let written_once = kinds_where(|world, doc| {
        let path = world.path(doc);
        let held = [path.clone(), path];
        world
            .app
            .document_state
            .ensure_variants_agree(&held)
            .is_ok()
    });
    assert_eq!(written_once, [Doc::Sheet]);
}

#[test]
fn every_save_goes_the_same_way_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 10] = [
        a_held_sheet_is_saved_as_a_sheet_under_any_name,
        a_document_its_own_kind_holds_keeps_its_answer_beside_an_engine,
        only_a_sheet_open_under_two_spellings_is_written_once,
        a_kind_without_an_answer_is_refused_and_not_saved_as_a_sheet,
        save_as_of_a_name_is_its_kinds,
        a_save_as_whose_tab_left_the_view_is_refused_in_the_kinds_words,
        a_sheet_and_a_board_follow_the_copy_a_save_as_writes,
        a_save_that_waited_goes_on_for_seven_kinds,
        a_landed_write_saves_a_sheet_and_a_board_only_as_they_were_written,
        a_write_of_a_closed_document_saves_a_board_and_no_sheet,
    ];
    for check in checks {
        in_reverse_order(check);
    }
}
