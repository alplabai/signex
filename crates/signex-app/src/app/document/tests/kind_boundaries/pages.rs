//! Closing a page tab (Layer Stack, Polygon Manager, Length Matching, Pin
//! table). It shares its document's path, and only the page goes: whatever
//! the app keeps for that path stays with the document.

use iced::Task;
use signex_types::schematic::InstancePath;
use uuid::Uuid;

use super::{Doc, World, tab};
use crate::app::state::document_kinds::in_reverse_order;
use crate::app::{Message, Signex, TabKind};
use crate::persist::ContentHash;

/// Every page, with the document it belongs to.
const PAGES: [(Doc, TabKind); 4] = [
    (Doc::Board, TabKind::LayerStack),
    (Doc::Board, TabKind::PolygonManager),
    (Doc::Board, TabKind::LengthMatching),
    (Doc::Symbol, TabKind::PinTable),
];

type Close = fn(&mut Signex, usize) -> Task<Message>;

/// The person's close, and the one that keeps nothing unsaved.
const CLOSES: [Close; 2] = [Signex::close_tab_parking_dirty, Signex::close_tab_now];

/// Put `page` just after the tab of `owner`, and return where it is.
fn add_page(world: &mut World, owner: Doc, page: &TabKind) -> usize {
    let (at, path) = (world.tab_of(owner) + 1, world.path(owner));
    let tabs = &mut world.app.document_state.tabs;
    tabs.insert(at, tab(&path, page.clone()));
    at
}

/// The tabs, each by its path and whether it is a page.
fn tabs_of(world: &World) -> Vec<(std::path::PathBuf, bool)> {
    let tabs = &world.app.document_state.tabs;
    (tabs.iter())
        .map(|tab| (tab.path.clone(), tab.kind.is_document_page()))
        .collect()
}

/// The page goes and the other tabs stay; its document stays held, with its
/// unsaved mark, the version its save compares with and its placement.
#[test]
fn closing_a_page_leaves_its_document_as_it_was() {
    let placed = InstancePath::from_chain(vec![Uuid::from_u128(1)]);
    let version = ContentHash::of(b"read");
    for (owner, page) in PAGES {
        for close in CLOSES {
            for is_unsaved in [true, false] {
                let at = format!("{page:?}, unsaved: {is_unsaved}");
                let mut world = World::new();
                let path = world.path(owner);
                if !is_unsaved {
                    world.app.document_state.mark_document_clean(&path);
                }
                world.app.record_disk_baseline(&path, version);
                let placements = &mut world.app.document_view.tab_placements;
                placements.record(&path, Some(placed.clone()));
                let before = tabs_of(&world);
                let index = add_page(&mut world, owner, &page);
                world.app.document_state.active_tab = index;
                let _closed = close(&mut world.app, index);

                assert_eq!(tabs_of(&world), before, "{at}");
                assert!(world.holds(owner, &path), "{at}");
                let docs = &world.app.document_state;
                assert_eq!(docs.is_document_dirty(&path), is_unsaved, "{at}");
                assert_eq!(docs.document_saves.baseline(&path), Some(version), "{at}");
                let kept = world.app.document_view.tab_placements.get(&path);
                assert_eq!(kept, Some(&placed), "{at}");
            }
        }
    }
}

/// Closed behind another tab, the page takes neither the tab in view nor the
/// sheet that edits act on.
#[test]
fn a_page_closed_in_the_background_leaves_the_view_alone() {
    for (owner, page) in PAGES {
        let mut world = World::new();
        let index = add_page(&mut world, owner, &page);
        let (sheet, sheet_tab) = (world.path(Doc::Sheet), world.tab_of(Doc::Sheet));
        let docs = &mut world.app.document_state;
        docs.active_path = Some(sheet.clone());
        docs.active_tab = sheet_tab;
        let _closed = world.app.close_background_tab_parking_dirty(index);

        let in_view = world.app.document_state.active_tab;
        assert_eq!(in_view, world.tab_of(Doc::Sheet), "{page:?}");
        let docs = &world.app.document_state;
        assert_eq!(docs.active_path.as_ref(), Some(&sheet), "{page:?}");
        assert!(!docs.tabs.iter().any(|tab| tab.kind.is_document_page()));
    }
}

/// The page in view was the last tab of the strip: the one before it comes
/// into view.
#[test]
fn closing_the_last_page_shows_the_tab_before_it() {
    for (owner, page) in PAGES {
        let mut world = World::new();
        let last = world.tab_of(owner);
        world.app.document_state.tabs.truncate(last + 1);
        let index = add_page(&mut world, owner, &page);
        world.app.document_state.active_tab = index;
        let _closed = world.app.close_tab_parking_dirty(index);
        assert_eq!(world.app.document_state.active_tab, last, "{page:?}");
    }
}

/// ADR-0006: "a test permutes the order of the kinds".
#[test]
fn a_page_closes_the_same_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 3] = [
        closing_a_page_leaves_its_document_as_it_was,
        a_page_closed_in_the_background_leaves_the_view_alone,
        closing_the_last_page_shows_the_tab_before_it,
    ];
    for check in checks {
        in_reverse_order(check);
    }
}
