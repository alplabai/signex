//! How a finished File > Open lands: over nothing, and over a document that
//! was parked with unsaved edits while the read ran.

use std::path::{Path, PathBuf};

use super::installs::every_loaded_document;
use super::{Doc, World, kinds_where};
use crate::app::document_read::ReadRequest;
use crate::app::handlers::document_files::save_async_tests::empty_board;
use crate::app::state::document_kinds::in_reverse_order;
use crate::app::{FileMsg, Message, TabKind};

/// A read of a sheet or a board that ended, behind the tab in front or not,
/// with a document or a failure.
#[derive(Debug, Clone, Copy)]
struct Landing {
    doc: Doc,
    behind: bool,
    reads: bool,
}

fn landings() -> impl Iterator<Item = Landing> {
    [Doc::Sheet, Doc::Board].into_iter().flat_map(|doc| {
        [(false, true), (false, false), (true, true), (true, false)]
            .map(|(behind, reads)| Landing { doc, behind, reads })
    })
}

fn failed<T>(reads: bool, document: T) -> Result<Box<T>, String> {
    if reads {
        Ok(Box::new(document))
    } else {
        Err("gone".into())
    }
}

/// Bring the project tab to the front, then land `landing` at `path`.
/// Whether `path` has a tab now, and whether it is in front.
fn land(world: &mut World, path: &Path, landing: Landing) -> (bool, bool) {
    let docs = &mut world.app.document_state;
    docs.active_tab = (docs.tabs.iter())
        .position(|tab| matches!(tab.kind, TabKind::Project(_)))
        .expect("the project tab");
    docs.pending_opens.insert(path.to_path_buf());
    if landing.behind {
        docs.pending_opens.mark_behind(path, true);
    }
    let (path_read, title) = (path.to_path_buf(), "read".to_string());
    let ended = if landing.doc == Doc::Sheet {
        FileMsg::SchematicOpenFinished {
            path: path_read,
            title,
            result: failed(landing.reads, Default::default()),
            disk: None,
        }
    } else {
        FileMsg::PcbOpenFinished {
            path: path_read,
            title,
            result: failed(landing.reads, empty_board()),
            disk: None,
        }
    };
    let _ = world.app.update(Message::File(ended));
    let docs = &world.app.document_state;
    assert!(!docs.pending_opens.contains(path), "{landing:?}");
    let in_front = docs.tabs[docs.active_tab].path == path;
    (world.app.has_tab_for(path), in_front)
}

#[test]
fn a_finished_open_adds_its_tab_where_it_was_asked_for() {
    for landing in landings() {
        let mut world = World::new();
        let name = if landing.doc == Doc::Sheet {
            "new.snxsch"
        } else {
            "new.snxpcb"
        };
        let path = world.dir.path().join(name);
        let landed = land(&mut world, &path, landing);
        let want = (landing.reads, landing.reads && !landing.behind);
        assert_eq!(landed, want, "{landing:?}");
        let is_told = world.app.document_view.error_notice.is_some();
        assert_eq!(is_told, !landing.reads && !landing.behind, "{landing:?}");
    }
}

/// The parked document gets its tab back and keeps its edits. Of a read that
/// failed, only a sheet does.
#[test]
fn a_finished_open_shows_the_document_parked_meanwhile() {
    for landing in landings() {
        let mut world = World::new();
        let path = world.path(landing.doc);
        let idx = world.tab_of(landing.doc);
        let _ = world.app.close_tab_parking_dirty(idx);
        let landed = land(&mut world, &path, landing);
        let shows = landing.reads || landing.doc == Doc::Sheet;
        assert_eq!(landed, (shows, shows && !landing.behind), "{landing:?}");
        assert!(world.holds(landing.doc, &path), "{landing:?}");
        assert!(world.app.document_state.is_document_dirty(&path));
    }
}

#[test]
fn only_a_sheet_and_a_board_are_shown_again_for_an_open_that_met_them() {
    let shown = kinds_where(|world, doc| {
        let path: PathBuf = world.path(doc);
        let idx = world.tab_of(doc);
        let _ = world.app.close_tab_parking_dirty(idx);
        let was_closed = !world.app.has_tab_for(&path);
        (world.app).attach_parked_tab_for_superseded_open(&path, "read".into());
        was_closed && world.app.has_tab_for(&path)
    });
    assert_eq!(shown, [Doc::Sheet, Doc::Board]);
}

/// Land the read of `doc`'s file by the project tree while the project tab is
/// in front. Whether `doc`'s tab is in front afterwards.
fn read_met_by(world: &mut World, doc: Doc) -> bool {
    let path = world.path(doc);
    let read = (every_loaded_document().into_iter())
        .zip([Doc::Sheet, Doc::Board, Doc::Symbol, Doc::Footprint])
        .find_map(|(read, of)| (of == doc).then_some(read))
        .expect("a kind the tree reads");
    let index = (world.app.document_state.tabs.iter())
        .position(|tab| matches!(tab.kind, TabKind::Project(_)))
        .expect("the project tab");
    let docs = &mut world.app.document_state;
    docs.active_tab = index;
    let generation = (docs.pending_opens.begin(path.clone())).expect("no read runs");
    let request = ReadRequest {
        path: path.clone(),
        generation,
    };
    let result = Ok(Box::new(read));
    let ended = FileMsg::DocumentReadFinished { request, result };
    let _ = world.app.update(Message::File(ended));
    assert!(world.holds(doc, &path), "{doc:?}");
    let docs = &world.app.document_state;
    assert!(docs.is_document_dirty(&path), "{doc:?}: it keeps its edits");
    docs.tabs[docs.active_tab].path == path
}

/// The document opened while its file was read stays as it is. Of the four
/// kinds read so, a sheet's and a board's tab comes to the front.
#[test]
fn a_read_that_met_its_open_document_shows_a_sheet_and_a_board() {
    for doc in [Doc::Sheet, Doc::Board, Doc::Symbol, Doc::Footprint] {
        let in_front = read_met_by(&mut World::new(), doc);
        let want = matches!(doc, Doc::Sheet | Doc::Board);
        assert_eq!(in_front, want, "{doc:?}");
    }
}

#[test]
fn a_read_that_met_a_parked_sheet_or_board_gives_it_its_tab_back() {
    for doc in [Doc::Sheet, Doc::Board] {
        let mut world = World::new();
        let _ = world.app.close_tab_parking_dirty(world.tab_of(doc));
        assert!(read_met_by(&mut world, doc), "{doc:?}");
    }
}

#[test]
fn a_finished_open_lands_the_same_with_the_kinds_in_reverse_order() {
    in_reverse_order(a_read_that_met_its_open_document_shows_a_sheet_and_a_board);
    in_reverse_order(a_read_that_met_a_parked_sheet_or_board_gives_it_its_tab_back);
    in_reverse_order(a_finished_open_adds_its_tab_where_it_was_asked_for);
    in_reverse_order(a_finished_open_shows_the_document_parked_meanwhile);
    in_reverse_order(only_a_sheet_and_a_board_are_shown_again_for_an_open_that_met_them);
}
