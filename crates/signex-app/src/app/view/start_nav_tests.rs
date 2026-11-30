//! #2346 — the Home screen navigation in the running app's view: an icon
//! strip in a narrow window, the full column in a wide one, and a strip row
//! that drives `Signex::update` like its full row.

use super::*;
use crate::layout_probe::{find, lay_out_texts, messages_on_click_at};

const NARROW: iced::Size = iced::Size::new(700.0, 500.0);
const WIDE: iced::Size = iced::Size::new(1400.0, 900.0);
const HERO: &str = "What are you building?";

/// A Graphite start-screen app with the first-run tour closed.
fn start_screen_app() -> (Signex, iced::window::Id) {
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let main_window = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main_window);
    assert!(app.document_state.tabs.is_empty());
    (app, main_window)
}

#[test]
fn the_home_navigation_is_a_strip_when_narrow_and_full_when_wide() {
    let (app, window) = start_screen_app();
    let wide = lay_out_texts(app.view(window), WIDE);
    assert!(wide.iter().any(|t| t.text == "Parts search"), "{wide:#?}");

    // Decided 2026-11-19: the navigation has no Open Sample Project row in either form.
    assert!(
        wide.iter().all(|t| t.text != "Open Sample Project"),
        "{wide:#?}"
    );
    assert!(
        wide.iter().any(|t| t.text == "Keyboard Shortcuts"),
        "{wide:#?}"
    );

    let narrow = lay_out_texts(app.view(window), NARROW);
    assert!(narrow.iter().any(|t| t.text == HERO), "{narrow:#?}");
    for label in ["Parts search", "Keyboard Shortcuts"] {
        assert!(
            narrow.iter().all(|t| t.text != label),
            "{label:?} is drawn in a {NARROW:?} window"
        );
    }
}

#[test]
fn a_strip_row_opens_keyboard_shortcuts_through_update() {
    let (mut app, window) = start_screen_app();
    let texts = lay_out_texts(app.view(window), NARROW);
    let hero = find(&texts, HERO).bounds;
    let x = crate::start_screen::strip_centre_from_hero(hero.x);
    let step = crate::styles::Spacing::DEFAULT.m;
    let shortcuts = (0..)
        .map(|i| i as f32 * step)
        .take_while(|y| *y < NARROW.height)
        .flat_map(|y| messages_on_click_at(app.view(window), NARROW, None, iced::Point::new(x, y)))
        .find(|m| {
            matches!(
                m,
                Message::Menu(crate::menu_bar::MenuMessage::OpenKeyboardShortcuts)
            )
        })
        .expect("no strip row sends Keyboard Shortcuts");
    assert!(!app.ui_state.keyboard_shortcuts_open);
    let _ = app.update(shortcuts);
    assert!(app.ui_state.keyboard_shortcuts_open);
}

/// Mockup row 1: the Projects row drives `Signex::update` to the Projects page, whose
/// filter and switch are kept in the model; Home's hero is gone meanwhile.
#[test]
fn the_projects_row_opens_the_projects_page_through_update() {
    use crate::start_screen::{ProjectScope, StartPage, StartScreenMsg};
    let (mut app, window) = start_screen_app();
    // The docked Projects panel is labelled "Projects" too, further left:
    // the navigation row is the rightmost "Projects" left of the hero.
    let texts = lay_out_texts(app.view(window), WIDE);
    let hero_x = find(&texts, HERO).bounds.x;
    let row = texts
        .iter()
        .filter(|t| t.text == "Projects" && t.bounds.x < hero_x)
        .max_by(|a, b| a.bounds.x.total_cmp(&b.bounds.x))
        .expect("the navigation's Projects row")
        .bounds;
    let centre = iced::Point::new(row.center_x(), row.center_y());
    let page = messages_on_click_at(app.view(window), WIDE, None, centre)
        .into_iter()
        .find(|m| {
            matches!(
                m,
                Message::Project(crate::app::ProjectMsg::StartScreen(
                    StartScreenMsg::PageSelected(StartPage::Projects)
                ))
            )
        })
        .expect("the Projects row opens its page");
    let _ = app.update(page);
    assert_eq!(app.ui_state.start_screen.page, StartPage::Projects);
    let texts = lay_out_texts(app.view(window), WIDE);
    assert!(texts.iter().all(|t| t.text != HERO), "{texts:#?}");

    for msg in [
        StartScreenMsg::ProjectFilterChanged("motor".to_owned()),
        StartScreenMsg::ProjectScopePicked(ProjectScope::Pinned),
    ] {
        let _ = app.update(crate::start_screen::message(msg));
    }
    assert_eq!(app.ui_state.start_screen.project_filter, "motor");
    assert_eq!(
        app.ui_state.start_screen.project_scope,
        ProjectScope::Pinned
    );
    let _ = app.update(crate::start_screen::message(StartScreenMsg::FilterCleared));
    assert!(app.ui_state.start_screen.project_filter.is_empty());
    assert_eq!(
        app.ui_state.start_screen.project_scope,
        ProjectScope::Pinned,
        "Clear filter clears the text only"
    );
}

/// Caner 2026-11-30 (#2926; the 2026-11-08 dock-free Start screen holds):
/// the Start screen draws no dock, so no Navigator card; a sheet opened with
/// no project brings the docks, and the docked Navigator shows its No
/// project card.
#[test]
fn the_navigator_card_shows_docked_with_no_project_and_never_on_the_start_screen() {
    let (mut app, window) = start_screen_app();
    app.document_view
        .dock
        .show_panel(crate::panels::PanelKind::Navigator);
    let card = app
        .ui_state
        .i18n
        .message_plain(signex_i18n::ids::PANELS_NAVIGATOR_NO_PROJECT_BODY, &[]);
    let shown = |app: &Signex| {
        lay_out_texts(app.view(window), WIDE)
            .iter()
            .any(|t| t.text == card)
    };
    assert!(!shown(&app), "the Start screen has no dock");

    let path = std::path::PathBuf::from("loose.snxsch");
    let sheet = signex_types::schematic::SchematicSheet::default();
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "loose".to_string(),
        path: path.clone(),
        project_id: None,
        kind: crate::app::TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path);
    app.refresh_panel_ctx();
    assert!(app.document_state.projects.is_empty());
    assert!(!app.start_screen_shown());
    assert!(shown(&app), "the docked Navigator says no project is open");
}
