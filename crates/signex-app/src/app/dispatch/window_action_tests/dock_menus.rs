//! A dock panel's title-bar ⋯ menu (mockup rows 154 and 158) and a dock tab's
//! right-click menu belong to the window they opened in: only that window
//! paints them, at its own pointer.

use super::*;
use crate::dock::{DockMessage, PanelPosition, PanelTitleRow};
use crate::panels::PanelKind;

const MORE_ROW: &str = "Expand All";
const TAB_ROW: &str = "Undock / Float";

/// `message` sent from `window`, as its dock view sends it.
fn from(f: &mut Fixture, window: iced::window::Id, message: DockMessage) {
    let message = f.app.scope_dock_message(window, Message::Dock(message));
    let _ = f.app.update(message);
}

#[test]
fn the_more_menu_paints_only_in_the_window_that_opened_it() {
    let mut f = fixture();
    let open = DockMessage::TitleMenuRequested(PanelKind::CompiledDesign);
    let window = f.window;
    from(&mut f, window, open.clone());
    let menu = f.app.document_view.dock.tab_menu.expect("the menu opened");
    assert_eq!(menu.window, Some(f.window));
    assert!(has(&f.app, f.window, MORE_ROW));
    assert!(!has(&f.app, f.main, MORE_ROW), "not in main");

    let main = f.main;
    from(&mut f, main, open);
    let menu = f.app.document_view.dock.tab_menu.expect("the menu opened");
    assert_eq!(menu.window, None);
    assert!(has(&f.app, f.main, MORE_ROW));
    assert!(!has(&f.app, f.window, MORE_ROW), "not in the window");
}

#[test]
fn a_pick_in_the_window_closes_its_menu() {
    let mut f = fixture();
    let window = f.window;
    let open = DockMessage::TitleMenuRequested(PanelKind::Unions);
    from(&mut f, window, open);
    let pick = DockMessage::TitleMenuRowPicked(PanelTitleRow::CollapseAll);
    let _ = f.app.update(Message::Dock(pick));
    assert!(f.app.document_view.dock.tab_menu.is_none());
    assert!(!has(&f.app, f.window, MORE_ROW));
}

/// The same rule fixes the dock tab menu, which every window painted.
#[test]
fn the_dock_tab_menu_paints_only_in_the_window_that_opened_it() {
    let mut f = fixture();
    let window = f.window;
    let open = DockMessage::TabContextMenuRequested(PanelPosition::Right, 0);
    from(&mut f, window, open);
    let menu = f.app.document_view.dock.tab_menu.expect("the menu opened");
    assert_eq!(menu.window, Some(f.window));
    assert!(has(&f.app, f.window, TAB_ROW));
    assert!(!has(&f.app, f.main, TAB_ROW), "not in main");
}

/// A window that closes takes its menu with it.
#[test]
fn closing_the_window_drops_its_menu() {
    let mut f = fixture();
    let window = f.window;
    let open = DockMessage::TitleMenuRequested(PanelKind::Unions);
    from(&mut f, window, open);
    f.app.close_overlays_owned_by(window);
    assert!(f.app.document_view.dock.tab_menu.is_none());
}
