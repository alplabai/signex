//! What is left of a document of each kind once its last tab closed, and
//! what a waiting quit remembers of its unsaved work.

use signex_types::project::SheetEntry;

use super::{ALL, Doc, World, kinds_where};
use crate::app::state::document_kinds::in_reverse_order;
use crate::persist::ContentHash;

/// Close `doc`'s tab, parking what is unsaved, after its file was read.
fn close_after_a_read(doc: Doc, dirty: bool) -> World {
    let mut world = World::new();
    let path = world.path(doc);
    let docs = &mut world.app.document_state;
    docs.document_saves
        .set_baseline(path.clone(), ContentHash::of(b"read"));
    if !dirty {
        docs.mark_document_clean(&path);
    }
    let idx = world.tab_of(doc);
    let _ = world.app.close_tab_parking_dirty(idx);
    world
}

/// The next save of a parked sheet or board still compares the file with
/// what was read (#1865); a library draft's own editor keeps that itself.
#[test]
fn a_parked_sheet_and_board_keep_what_their_next_save_compares() {
    for doc in [Doc::Sheet, Doc::Board, Doc::Symbol, Doc::Footprint] {
        let world = close_after_a_read(doc, true);
        let kept = (world.app.document_state.document_saves)
            .baseline(&world.path(doc))
            .is_some();
        assert!(world.holds(doc, &world.path(doc)), "{doc:?} is parked");
        assert_eq!(kept, matches!(doc, Doc::Sheet | Doc::Board), "{doc:?}");
    }
}

#[test]
fn a_clean_sheet_and_board_leave_nothing_behind() {
    for doc in [Doc::Sheet, Doc::Board] {
        let world = close_after_a_read(doc, false);
        let path = world.path(doc);
        assert!(!world.holds(doc, &path), "{doc:?}");
        let saves = &world.app.document_state.document_saves;
        assert_eq!(saves.baseline(&path), None, "{doc:?}");
    }
}

/// A board or a draft that goes with its tab takes its mark along. Every
/// other file keeps the mark: a discard clears it.
#[test]
fn a_close_that_parks_nothing_clears_the_mark_of_three_kinds() {
    let cleared = kinds_where(|world, doc| {
        let path = world.path(doc);
        let idx = world.tab_of(doc);
        let _ = world.app.close_tab_now(idx);
        doc != Doc::Row && !world.app.document_state.is_document_dirty(&path)
    });
    assert_eq!(cleared, [Doc::Board, Doc::Symbol, Doc::Footprint]);
}

/// A clean diagram goes with its tab, and with it what its next save would
/// compare, unless a write of it is still running.
#[test]
fn a_clean_diagram_stays_only_while_it_is_written() {
    for is_written in [false, true] {
        let mut world = World::new();
        let path = world.path(Doc::Diagram);
        let docs = &mut world.app.document_state;
        let editor = (docs.block_diagrams.editors.get_mut(&path)).expect("held");
        editor.note_saved(editor.diagram.clone());
        docs.mark_document_clean(&path);
        docs.document_saves
            .set_baseline(path.clone(), ContentHash::of(b"read"));
        if is_written {
            docs.block_diagrams.saving.insert(path.clone());
        }
        let idx = world.tab_of(Doc::Diagram);
        let _ = world.app.close_tab_parking_dirty(idx);
        assert_eq!(world.holds(Doc::Diagram, &path), is_written);
        let saves = &world.app.document_state.document_saves;
        assert_eq!(saves.baseline(&path).is_some(), is_written);
    }
}

/// The tab in view stays in view when one before it closes; when the last
/// one closes, the one before it is next.
#[test]
fn a_closed_page_leaves_the_tab_in_view() {
    for doc in [Doc::Diagram, Doc::Job, Doc::Notebook, Doc::Report] {
        let mut world = World::new();
        let last = world.app.document_state.tabs.len() - 1;
        world.app.document_state.active_tab = last;
        let idx = world.tab_of(doc);
        let seen = if idx == last { last - 1 } else { last };
        let shown = world.app.document_state.tabs[seen].path.clone();
        let _ = world.app.close_tab_now(idx);
        let docs = &world.app.document_state;
        assert_eq!(docs.active_tab, last - 1, "{doc:?}");
        assert_eq!(docs.tabs[docs.active_tab].path, shown, "{doc:?}");
    }
}

/// A sheet's designator note is said once: again after the sheet is opened
/// anew, and for a project's sheet only once the project was closed.
#[test]
fn only_a_loose_sheets_note_is_forgotten_with_its_tab() {
    for is_loose in [true, false] {
        let mut world = World::new();
        let path = world.path(Doc::Sheet);
        let docs = &mut world.app.document_state;
        if !is_loose {
            docs.projects[0].data.sheets.push(SheetEntry {
                name: "a".into(),
                filename: "a.snxsch".into(),
                symbols_count: 0,
                wires_count: 0,
                labels_count: 0,
                unknown: Default::default(),
            });
        }
        let is_owned = docs.document_project(&path).is_some();
        assert_eq!(is_owned, !is_loose, "fixture");
        docs.instance_note_scopes.insert(path.clone());
        let idx = world.tab_of(Doc::Sheet);
        let _ = world.app.close_tab_parking_dirty(idx);
        let scopes = &world.app.document_state.instance_note_scopes;
        assert_eq!(scopes.contains(&path), !is_loose);
    }
}

/// A quit that waits marks each unsaved file, and a row with its work.
#[test]
fn a_waiting_quit_marks_every_file_and_the_row_with_its_work() {
    let mut world = World::new();
    let mark = world.app.unsaved_with_revisions();
    for doc in ALL {
        let is_marked = mark.files.contains_key(&world.path(doc));
        assert_eq!(is_marked, doc != Doc::Row, "{doc:?}");
    }
    let drafts = &world.app.document_state.row_drafts;
    assert_eq!(mark.rows.len(), drafts.len());
    for (at, work) in &mark.rows {
        assert_eq!(work.row, drafts[at].row);
        assert_eq!(work.edit_epoch, drafts[at].edit_epoch);
    }
    assert_eq!(mark.owed_sketch, None);
}

#[test]
fn every_close_leaves_the_same_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 7] = [
        a_parked_sheet_and_board_keep_what_their_next_save_compares,
        a_clean_sheet_and_board_leave_nothing_behind,
        a_close_that_parks_nothing_clears_the_mark_of_three_kinds,
        a_clean_diagram_stays_only_while_it_is_written,
        a_closed_page_leaves_the_tab_in_view,
        only_a_loose_sheets_note_is_forgotten_with_its_tab,
        a_waiting_quit_marks_every_file_and_the_row_with_its_work,
    ];
    for check in checks {
        in_reverse_order(check);
    }
}
