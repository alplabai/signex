//! #3693: a row or context menu opened in a detached panel window paints in
//! that window only, its pick acts on the document the panel shows (the main
//! window's), and it closes with the window, as in an undocked document
//! window (#1910, #2037).

use super::*;
use crate::app::ContextMenuMsg;
use crate::app::state::WindowKind;
use crate::dock::DockMessage;
use crate::layout_probe::{find, lay_out_texts, messages_for_events, messages_on_click};
use crate::library::LibraryMessage;
use crate::library::state::{ComponentsPanelRowKey, ComponentsRowAction};

const SIZE: iced::Size = iced::Size::new(900.0, 700.0);
const PROJECT_ROW: &str = "Validate Project";
const COMPONENTS_ROW: &str = "Edit Component";

struct Fixture {
    app: Signex,
    main: iced::window::Id,
    detached: iced::window::Id,
}

/// `app` with a main window and `kind` detached into a window of its own.
fn fixture(mut app: Signex, kind: PanelKind) -> Fixture {
    app.ui_state.first_run_tour_open = false;
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    app.document_view.dock.close_panel(kind);
    let detached = iced::window::Id::unique();
    app.ui_state
        .windows
        .insert(detached, WindowKind::DetachedPanel(kind));
    Fixture {
        app,
        main,
        detached,
    }
}

fn has(app: &Signex, window: iced::window::Id, label: &str) -> bool {
    lay_out_texts(app.view(window), SIZE)
        .iter()
        .any(|t| t.text == label)
}

/// Projects detached, with the project `ProjectA` open.
fn projects() -> Fixture {
    let dir = tempfile::tempdir().unwrap().keep();
    let app = crate::app::handlers::menu::export::tests::app_workspace(
        &dir.to_string_lossy(),
        &["a.snxsch"],
    );
    let mut f = fixture(app, PanelKind::Projects);
    f.app.refresh_panel_ctx();
    f
}

/// Right-click the project card in the detached window, through its view.
fn right_click_the_project(f: &mut Fixture) {
    let texts = lay_out_texts(f.app.view(f.detached), SIZE);
    let at = find(&texts, "ProjectA").bounds.center();
    let right = iced::mouse::Event::ButtonPressed(iced::mouse::Button::Right);
    let sent = messages_for_events(
        f.app.view(f.detached),
        SIZE,
        at,
        &[iced::Event::Mouse(right)],
    );
    assert!(!sent.is_empty(), "the right-click published nothing");
    for message in sent {
        let _ = f.app.update(message);
    }
}

#[test]
fn a_projects_menu_opened_in_a_detached_panel_paints_there_only() {
    let mut f = projects();
    right_click_the_project(&mut f);
    let menu = f.app.interaction_state.project_tree_context_menu.as_ref();
    assert_eq!(menu.map(|m| m.window), Some(Some(f.detached)));
    assert!(has(&f.app, f.detached, PROJECT_ROW), "not in its window");
    assert!(!has(&f.app, f.main, PROJECT_ROW), "painted in main");
}

/// The detached Projects panel shows the main window's projects, so a pick
/// runs as one made in main: a pick tagged with the panel's window would be
/// dropped, as that window shows no sheet.
#[test]
fn a_projects_menu_pick_in_a_detached_panel_runs_as_main() {
    let mut f = projects();
    right_click_the_project(&mut f);
    let picked = messages_on_click(f.app.view(f.detached), SIZE, PROJECT_ROW);
    assert!(
        picked.iter().any(|m| matches!(
            m,
            Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(_))
        )),
        "the pick was not sent as main's: {picked:?}"
    );
}

#[test]
fn closing_the_detached_panel_window_drops_its_projects_menu() {
    let mut f = projects();
    right_click_the_project(&mut f);
    assert!(f.app.interaction_state.project_tree_context_menu.is_some());
    let _ = f
        .app
        .update(Message::Window(WindowMsg::SecondaryWindowClosed(
            f.detached,
        )));
    assert!(f.app.interaction_state.project_tree_context_menu.is_none());
    assert!(!has(&f.app, f.main, PROJECT_ROW), "moved to main");
}

/// The + Add New action, pressed in the detached window's title bar and, where
/// the OS decorates the window, in the action row over the body.
#[test]
fn the_title_add_new_in_a_detached_panel_records_its_window() {
    use crate::kit::metrics::{ICON_BUTTON_SIZE, PANEL_CLOSE_WIDTH, PANEL_TITLE_HEIGHT};
    let title_right = SIZE.width - PANEL_CLOSE_WIDTH - ICON_BUTTON_SIZE;
    let in_title_bar = iced::Point::new(title_right - 4.0, PANEL_TITLE_HEIGHT / 2.0);
    let in_action_row = iced::Point::new(SIZE.width - SP.xs - 4.0, SP.xs + 4.0);
    for (borderless, at) in [(true, in_title_bar), (false, in_action_row)] {
        let mut f = projects();
        if borderless {
            f.app.ui_state.borderless_dialog_windows.insert(f.detached);
        }
        let view = f.app.view(f.detached);
        for message in crate::layout_probe::messages_on_click_at(view, SIZE, None, at) {
            let _ = f.app.update(message);
        }
        let menu = f.app.interaction_state.project_tree_context_menu.as_ref();
        assert_eq!(
            menu.map(|m| (m.add_new_only, m.window)),
            Some((true, Some(f.detached))),
            "borderless: {borderless}"
        );
    }
}

fn escape_in(app: &mut Signex, window: iced::window::Id) {
    let _ = app.update(Message::Input(crate::app::InputMsg::EscapePressed {
        window: Some(window),
    }));
}

/// Another detached panel window, which opened no menu.
fn detach_messages(app: &mut Signex) -> iced::window::Id {
    let window = iced::window::Id::unique();
    app.ui_state
        .windows
        .insert(window, WindowKind::DetachedPanel(PanelKind::Messages));
    window
}

#[test]
fn esc_in_the_detached_panel_window_closes_its_projects_menu() {
    let mut f = projects();
    right_click_the_project(&mut f);
    let open = |f: &Fixture| f.app.interaction_state.project_tree_context_menu.is_some();
    let other = detach_messages(&mut f.app);
    escape_in(&mut f.app, other);
    assert!(open(&f), "Esc in another detached window closed it");
    escape_in(&mut f.app, f.detached);
    assert!(!open(&f), "Esc in its window left it open");
}

#[test]
fn esc_in_the_detached_panel_window_closes_its_components_row_menu() {
    let mut f = components_with_a_row_menu();
    let open = |f: &Fixture| f.app.library.components_panel.row_menu.is_some();
    let other = detach_messages(&mut f.app);
    escape_in(&mut f.app, other);
    assert!(open(&f), "Esc in another detached window closed it");
    escape_in(&mut f.app, f.detached);
    assert!(!open(&f), "Esc in its window left it open");
}

fn row_key() -> ComponentsPanelRowKey {
    ComponentsPanelRowKey {
        library_path: "lib.snxlib".into(),
        table: "t".into(),
        row_id: signex_library::RowId::from_uuid(uuid::Uuid::from_u128(1)),
    }
}

/// Components detached, a row right-clicked in its window: the message the
/// detached window's view sends for the right-click.
fn components_with_a_row_menu() -> Fixture {
    let (app, _boot) = Signex::new();
    let mut f = fixture(app, PanelKind::Components);
    let right_click =
        DockMessage::Library(LibraryMessage::ComponentsPanelRowRightClicked(row_key()));
    let _ = f.app.update(Message::Dock(DockMessage::ScopedToWindow(
        f.detached,
        Box::new(right_click),
    )));
    f
}

#[test]
fn a_components_row_menu_opened_in_a_detached_panel_paints_there_only() {
    let f = components_with_a_row_menu();
    let menu = f.app.library.components_panel.row_menu.as_ref();
    assert_eq!(menu.map(|m| m.window), Some(Some(f.detached)));
    assert!(has(&f.app, f.detached, COMPONENTS_ROW), "not in its window");
    assert!(!has(&f.app, f.main, COMPONENTS_ROW), "painted in main");
}

/// A pick runs as one made in main, whose document the panel shows.
#[test]
fn a_components_row_menu_pick_in_a_detached_panel_runs_as_main() {
    let f = components_with_a_row_menu();
    let picked = messages_on_click(f.app.view(f.detached), SIZE, COMPONENTS_ROW);
    assert!(
        picked.iter().any(|m| matches!(
            m,
            Message::Library(LibraryMessage::ComponentsPanelRowMenuPicked(
                ComponentsRowAction::Open
            ))
        )),
        "the pick was not sent as main's: {picked:?}"
    );
}

#[test]
fn closing_the_detached_panel_window_drops_its_components_row_menu() {
    let mut f = components_with_a_row_menu();
    assert!(f.app.library.components_panel.row_menu.is_some());
    let _ = f
        .app
        .update(Message::Window(WindowMsg::SecondaryWindowClosed(
            f.detached,
        )));
    assert!(f.app.library.components_panel.row_menu.is_none());
    assert!(!has(&f.app, f.main, COMPONENTS_ROW), "moved to main");
}

const MODULE_ROW: &str = "Delete Module";

/// Modules detached, a module right-clicked in its window (#3666): the
/// message the detached window's view sends for the right-click.
fn modules_with_a_row_menu() -> Fixture {
    use crate::app::schematic_layout::RowMenuTarget;
    let (app, _boot) = Signex::new();
    let mut f = fixture(app, PanelKind::Modules);
    let target = RowMenuTarget::Module("buck_1".into());
    let right_click = DockMessage::Panel(crate::panels::modules::row_menu(target));
    let sent = detached_panel_menu_message(f.detached, &right_click);
    let _ = f.app.update(sent.unwrap_or(Message::Dock(right_click)));
    f
}

#[test]
fn a_layout_row_menu_opened_in_a_detached_panel_paints_there_only() {
    let f = modules_with_a_row_menu();
    let menu = f.app.ui_state.schematic_layout.row_menu.as_ref();
    assert_eq!(menu.map(|m| m.window), Some(Some(f.detached)));
    assert!(has(&f.app, f.detached, MODULE_ROW), "not in its window");
    assert!(!has(&f.app, f.main, MODULE_ROW), "painted in main");
}

/// A pick runs as one made in main, whose document the panel shows.
#[test]
fn a_layout_row_menu_pick_in_a_detached_panel_runs_as_main() {
    use crate::app::ErcMsg;
    use crate::app::schematic_layout::LayoutRulesMsg;
    let f = modules_with_a_row_menu();
    let picked = messages_on_click(f.app.view(f.detached), SIZE, MODULE_ROW);
    assert!(
        picked.iter().any(|m| matches!(
            m,
            Message::Erc(ErcMsg::Layout(LayoutRulesMsg::RowMenuPicked(_)))
        )),
        "the pick was not sent as main's: {picked:?}"
    );
}

#[test]
fn esc_in_the_detached_panel_window_closes_its_layout_row_menu() {
    let mut f = modules_with_a_row_menu();
    let open = |f: &Fixture| f.app.ui_state.schematic_layout.row_menu.is_some();
    let other = detach_messages(&mut f.app);
    escape_in(&mut f.app, other);
    assert!(open(&f), "Esc in another detached window closed it");
    escape_in(&mut f.app, f.detached);
    assert!(!open(&f), "Esc in its window left it open");
}

#[test]
fn closing_the_detached_panel_window_drops_its_layout_row_menu() {
    let mut f = modules_with_a_row_menu();
    assert!(f.app.ui_state.schematic_layout.row_menu.is_some());
    let _ = f
        .app
        .update(Message::Window(WindowMsg::SecondaryWindowClosed(
            f.detached,
        )));
    assert!(f.app.ui_state.schematic_layout.row_menu.is_none());
    assert!(!has(&f.app, f.main, MODULE_ROW), "moved to main");
}
