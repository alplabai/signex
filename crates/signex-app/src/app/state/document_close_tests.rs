//! When a tab closes, and what goes with it. Three sheets are open in
//! `/w/foo`.

use std::path::{Path, PathBuf};

use super::{AfterTabClose, TabClose, TabCloseStep};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::DocumentState;
use crate::app::state::document_kinds::SettleFor;
use crate::app::{TabInfo, TabKind};
use crate::persist::ContentHash;

fn sheet(name: &str) -> PathBuf {
    Path::new("/w/foo").join(name)
}

fn docs(names: &[&str]) -> DocumentState {
    let mut docs = app_workspace("/w/foo", names).document_state;
    docs.tabs = (names.iter())
        .map(|name| TabInfo {
            title: (*name).to_string(),
            path: sheet(name),
            project_id: None,
            kind: TabKind::Schematic,
        })
        .collect();
    docs
}

fn close(park_dirty: bool, keep_session: bool) -> TabClose {
    TabClose {
        park_dirty,
        keep_session,
    }
}

#[test]
fn only_a_close_that_parks_settles_its_document() {
    for keep_session in [false, true] {
        assert_eq!(close(false, keep_session).settles_for(), None);
        assert_eq!(
            close(true, keep_session).settles_for(),
            Some(SettleFor::Close { keep_session })
        );
    }
}

#[test]
fn a_refused_document_keeps_its_tab_and_only_the_persons_close_asks() {
    for (keep_session, is_settled, expected) in [
        (false, false, TabCloseStep::Stays),
        (true, false, TabCloseStep::Stays),
        (false, true, TabCloseStep::AsksForRefusedDrafts),
        (true, true, TabCloseStep::Closes),
    ] {
        let step = close(true, keep_session).once_settled(is_settled);
        assert_eq!(step, expected, "{keep_session} {is_settled}");
    }
}

/// The page setup outlives its tab only while another tab shows the document
/// or its edits are parked.
#[test]
fn the_page_setup_goes_with_the_last_tab_unless_edits_are_parked() {
    for (names, is_dirty, park_dirty, is_last_tab, forgets_page_setup) in [
        (["a.snxsch", "b.snxsch"], false, true, true, true),
        (["a.snxsch", "b.snxsch"], true, true, true, false),
        (["a.snxsch", "b.snxsch"], true, false, true, true),
        (["a.snxsch", "a.snxsch"], false, true, false, false),
    ] {
        let mut docs = docs(&names);
        if is_dirty {
            docs.mark_document_dirty(&sheet("a.snxsch"));
        }
        let after = docs.take_closed_tab(0, close(park_dirty, false));
        let expected = AfterTabClose {
            is_last_tab,
            forgets_page_setup,
        };
        assert_eq!(after, expected, "{names:?} {is_dirty} {park_dirty}");
        assert_eq!(docs.tabs.len(), 1);
    }
}

#[test]
fn the_disk_record_of_a_closed_document_goes_with_its_last_tab() {
    let path = sheet("a.snxsch");
    for (names, is_kept) in [
        (["a.snxsch", "b.snxsch"], false),
        (["a.snxsch", "a.snxsch"], true),
    ] {
        let mut docs = docs(&names);
        (docs.document_saves).set_baseline(path.clone(), ContentHash::of(b"read"));
        docs.take_closed_tab(0, close(true, false));
        assert_eq!(docs.document_saves.baseline(&path).is_some(), is_kept);
    }
}

#[test]
fn the_view_stays_on_its_document_when_another_tab_goes() {
    let names = ["a.snxsch", "b.snxsch", "c.snxsch"];
    for (active, closed, expected) in [(0, 1, 0), (1, 0, 0), (1, 1, 1), (2, 2, 1), (2, 0, 1)] {
        let mut docs = docs(&names);
        docs.active_tab = active;
        docs.take_closed_tab(closed, close(true, false));
        docs.follow_view_past_closed_tab(closed);
        assert_eq!(docs.active_tab, expected, "{active} {closed}");
    }
}
