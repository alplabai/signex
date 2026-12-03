//! Mockup rows 119-121 (alias rows kept by Caner, 2026-11-20): the SCH
//! Library and Footprint Library rows of the panel list and the command palette are aliases that open the Library
//! panel in their kind; neither is ever docked itself.

use crate::app::Signex;
use crate::library::state::LibraryPanelKind;
use crate::panels::PanelKind;

fn app() -> Signex {
    let (mut app, _boot) = Signex::new();
    app.document_view.dock = crate::dock::graphite_first_run();
    app
}

#[test]
fn an_alias_row_opens_the_library_panel_in_its_kind() {
    for (alias, kind) in [
        (PanelKind::SchLibrary, LibraryPanelKind::Symbols),
        (PanelKind::FootprintLibrary, LibraryPanelKind::Footprints),
    ] {
        let mut app = app();
        let _opened = app.show_panel(alias);
        assert!(
            app.document_view.dock.is_frontmost(PanelKind::Library),
            "{alias:?} opens the Library panel"
        );
        assert!(
            app.document_view.dock.locate(alias).is_none(),
            "{alias:?} is never docked"
        );
        assert_eq!(app.library_panel_kind(), kind, "{alias:?}");
        assert!(app.is_panel_open(alias), "{alias:?} shows checked");
        assert!(app.is_panel_open(PanelKind::Library));
    }
}

#[test]
fn an_alias_row_is_checked_only_while_the_library_panel_shows_its_kind() {
    let mut app = app();
    assert!(!app.is_panel_open(PanelKind::SchLibrary));
    let _opened = app.show_panel(PanelKind::Library);
    // Outside the editors the panel opens on Parts.
    assert_eq!(app.library_panel_kind(), LibraryPanelKind::Parts);
    assert!(!app.is_panel_open(PanelKind::SchLibrary));
    assert!(!app.is_panel_open(PanelKind::FootprintLibrary));
    assert!(
        !app.open_panels().contains(&PanelKind::SchLibrary),
        "the panel list leaves SCH Library unchecked"
    );
}

#[test]
fn toggling_an_alias_switches_the_kind_first_and_closes_the_panel_second() {
    let mut app = app();
    let _opened = app.show_panel(PanelKind::SchLibrary);
    let _toggled = app.toggle_panel(PanelKind::FootprintLibrary);
    assert_eq!(app.library_panel_kind(), LibraryPanelKind::Footprints);
    assert!(
        app.is_panel_open(PanelKind::Library),
        "switched, not closed"
    );
    let _toggled = app.toggle_panel(PanelKind::FootprintLibrary);
    assert!(
        !app.is_panel_open(PanelKind::Library),
        "a second toggle closes the panel in front"
    );
}

/// #2928 under the #3479 D6 default layout: View ▸ Panels ▸ ERC on a fresh
/// layout brings the ERC tab up in the bottom dock, and after the user
/// closed it, docks it there again.
#[test]
fn the_erc_panel_opens_in_the_bottom_dock() {
    use crate::app::Message;
    use crate::dock::{PanelPosition, PanelSite};
    use crate::menu_bar::MenuMessage;
    let mut app = app();
    let _ = app.update(Message::Menu(MenuMessage::OpenErcPanel));
    assert!(matches!(
        app.document_view.dock.locate(PanelKind::Erc),
        Some(PanelSite::Docked(PanelPosition::Bottom, _))
    ));
    assert!(app.document_view.dock.is_frontmost(PanelKind::Erc));

    assert!(app.document_view.dock.close_panel(PanelKind::Erc));
    let _ = app.update(Message::Menu(MenuMessage::OpenErcPanel));
    assert!(matches!(
        app.document_view.dock.locate(PanelKind::Erc),
        Some(PanelSite::Docked(PanelPosition::Bottom, _))
    ));
    assert!(app.document_view.dock.is_frontmost(PanelKind::Erc));
}

/// #2928: an ERC panel the user moved to the right dock stays there when it
/// is opened again (the menu, or a run surfacing its results).
#[test]
fn a_moved_erc_panel_opens_where_the_user_put_it() {
    use crate::dock::{PanelPosition, PanelSite};
    let mut app = app();
    assert!(app.document_view.dock.close_panel(PanelKind::Erc));
    app.document_view
        .dock
        .show_panel_at(PanelPosition::Right, PanelKind::Erc);
    app.document_view
        .dock
        .update(crate::dock::DockMessage::SelectTab(PanelPosition::Right, 0));
    assert!(!app.document_view.dock.is_frontmost(PanelKind::Erc));

    let _opened = app.show_panel(PanelKind::Erc);
    assert!(matches!(
        app.document_view.dock.locate(PanelKind::Erc),
        Some(PanelSite::Docked(PanelPosition::Right, _))
    ));
    assert!(app.document_view.dock.is_frontmost(PanelKind::Erc));
    assert!(
        !app.document_view
            .dock
            .panel_kinds(PanelPosition::Bottom)
            .contains(&PanelKind::Erc)
    );
}
