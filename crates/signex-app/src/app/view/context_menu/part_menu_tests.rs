//! #3063: the Properties part ⋯ menu answers Esc, closes with every other
//! menu, and opens in the window that shows the Properties panel.

use crate::app::{Message, Signex};
use crate::dock::DockMessage;
use crate::layout_probe::{find, lay_out_texts};
use crate::panels::{PanelKind, PanelMsg, PartPanelMsg};

const WINDOW: iced::Size = iced::Size::new(1400.0, 900.0);
const PART: uuid::Uuid = uuid::Uuid::from_u128(42);

fn part(msg: PartPanelMsg) -> Message {
    Message::Dock(DockMessage::Panel(PanelMsg::Part(msg)))
}

/// The app with the selected part's ⋯ menu opened by a press at `at`.
fn app_with_part_menu(at: (f32, f32)) -> (Signex, iced::window::Id) {
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let main = app.ui_state.main_window_id.expect("the main window");
    app.ui_state.window_size = (WINDOW.width, WINDOW.height);
    app.interaction_state.last_mouse_pos = at;
    let _ = app.update(part(PartPanelMsg::MenuToggled(PART)));
    // The panel shows the part as selected.
    app.document_view.panel_ctx.selected_uuid = Some(PART);
    assert_eq!(app.document_view.panel_ctx.part_panel.menu_for, Some(PART));
    (app, main)
}

#[test]
fn esc_closes_the_part_menu() {
    let (mut app, _main) = app_with_part_menu((100.0, 100.0));
    let esc = app.escape_overlay_message().expect("the menu claims Esc");
    assert!(
        matches!(
            esc,
            Message::Dock(DockMessage::Panel(PanelMsg::Part(
                PartPanelMsg::MenuDismissed
            )))
        ),
        "{esc:?}"
    );
    let _ = app.update(esc);
    assert_eq!(app.document_view.panel_ctx.part_panel.menu_for, None);
}

#[test]
fn copy_library_id_puts_the_id_on_the_clipboard() {
    let (mut app, _main) = app_with_part_menu((100.0, 100.0));
    let mut driver = crate::task_driver::TaskDriver::new();
    let copy = part(PartPanelMsg::LibraryIdCopyPicked("lib:sym".into()));
    driver.send(&mut app, copy).expect("the copy settled");
    assert_eq!(driver.clipboard_text(), Some("lib:sym"));
}

#[test]
fn closing_every_context_menu_closes_the_part_menu() {
    let (mut app, main) = app_with_part_menu((100.0, 100.0));
    assert!(!app.part_menu_overlay(main).is_empty());
    app.close_all_context_menus();
    assert_eq!(app.document_view.panel_ctx.part_panel.menu_for, None);
    assert!(app.part_menu_overlay(main).is_empty());
}

/// A Properties panel floated into a window of its own opens the menu in
/// that window, at the press, and not in the main window.
#[test]
fn a_detached_properties_window_opens_the_menu_in_itself() {
    let (mut app, main) = app_with_part_menu((120.0, 160.0));
    let panel = iced::window::Id::unique();
    app.ui_state.windows.insert(
        panel,
        crate::app::state::WindowKind::DetachedPanel(PanelKind::Properties),
    );
    assert!(
        app.part_menu_overlay(main).is_empty(),
        "not in the main window"
    );
    let texts = lay_out_texts(app.view(panel), WINDOW);
    let row = find(&texts, "Open Datasheet").bounds;
    assert!(
        (row.y - 160.0).abs() < 40.0,
        "level with the press: {row:?}"
    );
    let main_texts = lay_out_texts(app.view(main), WINDOW);
    assert!(
        !main_texts.iter().any(|t| t.text == "Open Datasheet"),
        "the main window paints no part menu"
    );
    // Esc typed in that window closes the menu it shows (#3251).
    escape_in(&mut app, panel);
    assert_eq!(app.document_view.panel_ctx.part_panel.menu_for, None);
}

fn escape_in(app: &mut Signex, window: iced::window::Id) {
    let _ = app.update(Message::Input(crate::app::InputMsg::EscapePressed {
        window: Some(window),
    }));
}

/// #3251: Esc in the main window does not close the part menu a detached
/// Properties window shows; Esc in that window does.
#[test]
fn esc_closes_the_part_menu_only_in_the_window_that_shows_it() {
    let (mut app, main) = app_with_part_menu((120.0, 160.0));
    let panel = iced::window::Id::unique();
    app.ui_state.windows.insert(
        panel,
        crate::app::state::WindowKind::DetachedPanel(PanelKind::Properties),
    );
    assert!(
        app.escape_overlay_message().is_none(),
        "the main window's ladder does not reach it"
    );
    escape_in(&mut app, main);
    assert_eq!(
        app.document_view.panel_ctx.part_panel.menu_for,
        Some(PART),
        "Esc in main left it open"
    );
    escape_in(&mut app, panel);
    assert_eq!(app.document_view.panel_ctx.part_panel.menu_for, None);
}

/// An undocked document window showing `other.snxsch`, with the part
/// selected on its canvas.
fn undock_a_document(app: &mut Signex) -> iced::window::Id {
    let window = iced::window::Id::unique();
    app.ui_state.windows.insert(
        window,
        crate::app::state::WindowKind::UndockedTab {
            path: std::path::PathBuf::from("other.snxsch"),
            title: "other".to_string(),
        },
    );
    let mut slot = crate::canvas::CanvasSlot::new();
    slot.selected = vec![signex_types::schematic::SelectedItem::new(
        PART,
        signex_types::schematic::SelectedKind::Symbol,
    )];
    app.interaction_state.canvases.insert(window, slot);
    window
}

fn window_menu_for(app: &Signex, window: iced::window::Id) -> Option<uuid::Uuid> {
    app.document_view.window_panel_ctx[&window]
        .part_panel
        .menu_for
}

/// #3275: Esc in the main window does not close the part menu an undocked
/// document window shows; Esc in that window does.
#[test]
fn esc_in_main_leaves_an_undocked_document_windows_part_menu_open() {
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let main = app.ui_state.main_window_id.expect("the main window");
    let window = undock_a_document(&mut app);
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.selected_uuid = Some(PART);
    ctx.part_panel.menu_for = Some(PART);
    app.document_view.window_panel_ctx.insert(window, ctx);
    assert_eq!(
        app.part_menu_site().map(|site| site.window),
        Some(window),
        "the window shows the menu"
    );
    assert!(
        app.escape_overlay_message().is_none(),
        "the main window's ladder does not reach it"
    );
    escape_in(&mut app, main);
    assert_eq!(
        window_menu_for(&app, window),
        Some(PART),
        "Esc in main left it open"
    );
    escape_in(&mut app, window);
    assert_eq!(window_menu_for(&app, window), None);
}

/// #3275: Esc in an undocked document window does not close the part menu
/// the main window shows; Esc in main does.
#[test]
fn esc_in_an_undocked_document_window_leaves_mains_part_menu_open() {
    let (mut app, main) = app_with_part_menu((120.0, 160.0));
    let window = undock_a_document(&mut app);
    escape_in(&mut app, window);
    assert_eq!(
        app.document_view.panel_ctx.part_panel.menu_for,
        Some(PART),
        "Esc in the undocked window left it open"
    );
    escape_in(&mut app, main);
    assert_eq!(app.document_view.panel_ctx.part_panel.menu_for, None);
}

/// Opening the ⋯ menu closes the menu that was open, as every other menu's
/// open handler does, and the menu still opens.
#[test]
fn opening_the_part_menu_closes_another_open_menu() {
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.interaction_state.tab_context_menu = Some(crate::app::TabContextMenuState {
        x: 10.0,
        y: 10.0,
        tab_idx: 0,
    });
    app.ui_state.tab_overflow_menu_open = true;
    let _ = app.update(part(PartPanelMsg::MenuToggled(PART)));
    assert!(app.interaction_state.tab_context_menu.is_none());
    assert!(!app.ui_state.tab_overflow_menu_open);
    assert_eq!(app.document_view.panel_ctx.part_panel.menu_for, Some(PART));
    // The same toggle again closes it.
    let _ = app.update(part(PartPanelMsg::MenuToggled(PART)));
    assert_eq!(app.document_view.panel_ctx.part_panel.menu_for, None);
}
