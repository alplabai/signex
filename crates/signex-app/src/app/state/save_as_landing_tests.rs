//! What the open document does once its Save As is written. `/w` is a
//! project that lists the sheet `a`, which is in front and edited, and holds
//! the edited board `c` in a tab.

use std::path::Path;

use signex_engine::pcb::BoardEngine;
use signex_engine::{Command, Engine};
use signex_types::schematic::SchematicSheet;

use super::{BoardCopied, SheetCopyEnd, settle_copied_sheet};
use crate::app::board_reuse::tests::board;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::{DocumentState, TabInView};
use crate::app::{TabInfo, TabKind};
use crate::persist::ContentHash;

const A: &str = "/w/a.snxsch";
const COPY: &str = "/w/copy.snxsch";
const BOARD: &str = "/w/c.snxpcb";
const BOARD_COPY: &str = "/w/d.snxpcb";
const A_TAB: usize = 0;
const BOARD_TAB: usize = 1;

fn p(path: &str) -> &Path {
    Path::new(path)
}

fn edit(docs: &mut DocumentState, drawn_by: &str) {
    let landed = docs.land_typed_value(
        p(A),
        Command::SetTitleBlockField {
            key: "drawn_by".into(),
            value: drawn_by.into(),
        },
    );
    assert_eq!(landed.dropped, None);
}

fn scene() -> DocumentState {
    let mut docs = app_workspace("/w", &["a.snxsch"]).document_state;
    let engine = Engine::new(SchematicSheet::default()).expect("the sheet opens");
    docs.insert_engine(A.into(), engine);
    docs.tabs.push(TabInfo {
        title: "a".into(),
        path: A.into(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    edit(&mut docs, "X");
    docs.push_pcb_tab("c".into(), BOARD.into(), None, BoardEngine::new(board(), 1))
        .expect("the path holds no board");
    docs.pcb_revisions.insert(BOARD.into(), 1);
    docs.mark_document_dirty(p(BOARD));

    assert_eq!(docs.tab_holding(p(A)), Some(A_TAB));
    assert_eq!(docs.tab_holding(p(BOARD)), Some(BOARD_TAB));
    assert!(docs.is_document_dirty(p(A)) && docs.is_document_dirty(p(BOARD)));
    assert!(!docs.engines[p(A)].is_at_save_point());
    docs
}

fn revision(docs: &DocumentState) -> u64 {
    docs.engines[p(A)].revision()
}

fn written(docs: &DocumentState, tab: usize) -> SheetCopyEnd {
    let sheet = Some(p(A));
    docs.sheet_copy_written(p(A), p(COPY), TabInView { tab, sheet })
}

/// Both steps of the move of `a` to `to`, whose copy was written at
/// `revision`.
fn land(docs: &mut DocumentState, to: &str, revision: u64) {
    let moved = (docs.move_sheet(p(A), A_TAB, p(to), |engine| {
        settle_copied_sheet(engine, revision)
    }))
    .expect("it is open");
    docs.mark_moved_sheet(p(to), moved);
}

#[test]
fn a_sheet_goes_on_in_its_copy_while_it_is_in_front() {
    let docs = scene();
    let owner = Some(docs.projects[0].id);
    assert_eq!(written(&docs, A_TAB), SheetCopyEnd::Follows { owner });

    let stays = SheetCopyEnd::Stays {
        target_is_open: false,
    };
    assert_eq!(written(&docs, BOARD_TAB), stays, "another tab is in front");
}

#[test]
fn a_sheet_stays_when_its_copy_was_opened_meanwhile() {
    let stays = SheetCopyEnd::Stays {
        target_is_open: true,
    };
    let mut docs = scene();
    docs.pending_opens.insert(COPY.into());
    assert_eq!(written(&docs, A_TAB), stays);

    let mut docs = scene();
    let engine = Engine::new(SchematicSheet::default()).expect("the sheet opens");
    docs.insert_engine(COPY.into(), engine);
    assert_eq!(written(&docs, A_TAB), stays);
}

#[test]
fn a_moved_sheet_is_saved_when_its_copy_holds_all_of_it() {
    let mut docs = scene();
    let at = revision(&docs);
    land(&mut docs, COPY, at);

    assert!(!docs.engines.contains_key(p(A)));
    let engine = &docs.engines[p(COPY)];
    assert_eq!(engine.path(), Some(p(COPY)));
    assert!(engine.is_at_save_point());
    assert_eq!(docs.tabs[A_TAB].path, p(COPY));
    assert_eq!(docs.tabs[A_TAB].title, "copy");
    assert!(!docs.is_document_dirty(p(A)) && !docs.is_document_dirty(p(COPY)));
}

/// The copy holds the sheet as it was when the write started.
#[test]
fn a_sheet_edited_during_the_write_stays_unsaved_in_its_copy() {
    let mut docs = scene();
    let at = revision(&docs);
    edit(&mut docs, "Y");
    assert_ne!(revision(&docs), at);
    land(&mut docs, COPY, at);

    assert!(!docs.engines[p(COPY)].is_at_save_point());
    assert!(docs.is_document_dirty(p(COPY)));
    assert!(!docs.is_document_dirty(p(A)), "no mark is left behind");
}

/// The mark is the last step: between the two the views follow, and nothing
/// says yet that the sheet is saved or not.
#[test]
fn a_moved_sheet_has_no_mark_before_it_is_marked() {
    let mut docs = scene();
    let moved = (docs.move_sheet(p(A), A_TAB, p(COPY), |_| true)).expect("it is open");
    assert!(moved.left_old_path);
    assert!(!docs.is_document_dirty(p(A)) && !docs.is_document_dirty(p(COPY)));
    docs.mark_moved_sheet(p(COPY), moved);
    assert!(docs.is_document_dirty(p(COPY)));
}

#[test]
fn nothing_moves_without_the_tab_or_the_sheet() {
    let mut docs = scene();
    let no_tab = docs.tabs.len();
    for (from, tab) in [(A, no_tab), ("/w/closed.snxsch", A_TAB)] {
        let moved = docs.move_sheet(p(from), tab, p(COPY), |_| panic!("not settled"));
        assert!(moved.is_none());
        assert!(docs.engines.contains_key(p(A)) && docs.is_document_dirty(p(A)));
        assert_eq!(docs.tabs[A_TAB].path, p(A));
    }
}

/// A sheet that stayed keeps the version its own file is compared with, and
/// the reason it was not written (#4572).
#[test]
fn the_records_of_the_old_file_go_only_with_the_sheet() {
    let mut docs = scene();
    let (old, copy) = (ContentHash::of(b"old"), ContentHash::of(b"copy"));
    docs.document_saves.set_baseline(A.into(), old);
    docs.document_saves.set_baseline(COPY.into(), copy);
    (docs.document_saves).record_failure(A.into(), "changed on disk".into());

    let at = revision(&docs);
    let no_tab = docs.tabs.len();
    assert!((docs.move_sheet(p(A), no_tab, p(COPY), |_| false)).is_none());
    assert!(!docs.sheet_left_for_copy(p(A), p(COPY)));
    assert_eq!(docs.document_saves.baseline(p(A)), Some(old));
    assert!(docs.document_saves.failure(p(A)).is_some());

    land(&mut docs, COPY, at);
    assert!(docs.sheet_left_for_copy(p(A), p(COPY)));
    assert_eq!(docs.document_saves.baseline(p(A)), None);
    assert_eq!(docs.document_saves.failure(p(A)), None);
    assert_eq!(docs.document_saves.baseline(p(COPY)), Some(copy));
}

/// The records of the old file go before the board moves onto those the
/// write made for the new one.
#[test]
fn a_board_leaves_the_records_of_its_old_file() {
    for (at, holds_all) in [(1, true), (0, false)] {
        let mut docs = scene();
        let hash = ContentHash::of(b"old");
        docs.document_saves.set_baseline(BOARD.into(), hash);
        (docs.document_saves).record_failure(BOARD.into(), "changed on disk".into());

        let copied = docs.board_copy_written(p(BOARD), p(BOARD_COPY), at);
        assert_eq!(copied, Some(BoardCopied { holds_all }));
        assert_eq!(docs.document_saves.baseline(p(BOARD)), None);
        assert_eq!(docs.document_saves.failure(p(BOARD)), None);
        assert!(docs.holds_pcb(p(BOARD)), "it has not moved yet");
    }
}

#[test]
fn nothing_follows_the_copy_of_a_closed_board_or_onto_another_board() {
    let mut docs = scene();
    let hash = ContentHash::of(b"old");
    docs.document_saves.set_baseline(BOARD.into(), hash);
    let other = BoardEngine::new(board(), 1);
    docs.push_pcb_tab("d".into(), BOARD_COPY.into(), None, other)
        .expect("the path holds no board");
    assert_eq!(docs.board_copy_written(p(BOARD), p(BOARD_COPY), 1), None);
    let closed = p("/w/closed.snxpcb");
    assert_eq!(docs.board_copy_written(closed, p("/w/e.snxpcb"), 1), None);
    assert!(docs.document_saves.baseline(p(BOARD)).is_some());
}
