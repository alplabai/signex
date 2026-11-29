//! The tab strip's marks as the app builds them (mockup row 5, #2697): when
//! the main strip shows Find a tab, which tabs the "+N" menu lists under a
//! filter, and the pin a pinned Project tab shows in place of its cross.

use super::*;

use std::collections::HashSet;
use std::path::PathBuf;

use iced::{Point, Size};

use crate::app::state::WindowKind;
use crate::app::{ProjectId, Signex, TabContextAction, TabInfo, TabKind};
use crate::layout_probe::{LaidOutText, lay_out_texts, messages_on_click_at};
use crate::tab_bar::TabMessage;

fn footprint_tab(name: &str) -> TabInfo {
    TabInfo {
        title: name.to_string(),
        path: PathBuf::from(name),
        project_id: None,
        kind: TabKind::FootprintEditor(PathBuf::from(name)),
    }
}

/// A Graphite app whose main strip holds footprint tabs `names`, the first
/// active, and its main window.
fn app_with_tabs(names: &[&str]) -> (Signex, iced::window::Id) {
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.ui_state.theme_id = ThemeId::GraphiteLight;
    app.ui_state.preferences_draft_theme = ThemeId::GraphiteLight;
    app.sync_panel_theme();
    let main = app.ui_state.main_window_id.expect("the main window");
    app.document_state.tabs = names.iter().copied().map(footprint_tab).collect();
    app.document_state.active_tab = 0;
    (app, main)
}

/// The Find a tab text the strip of `window` shows, `None` with no field.
fn find_query_of(app: &Signex, window: iced::window::Id) -> Option<String> {
    let none = HashSet::new();
    app.tab_strip_marks(window, &none, &none)
        .find_query
        .map(str::to_string)
}

/// The field is on the main strip once it holds two tabs, and while a
/// filter is on; an undocked tab has left that strip and does not count,
/// and another window's strip never shows the field.
#[test]
fn the_main_strip_shows_find_a_tab_from_two_tabs_or_while_a_filter_is_on() {
    let (mut app, main) = app_with_tabs(&["power.snxfpt"]);
    assert_eq!(find_query_of(&app, main), None, "one tab: no field");
    app.document_state.tabs.push(footprint_tab("usb.snxfpt"));
    assert_eq!(
        find_query_of(&app, main).as_deref(),
        Some(""),
        "two tabs: the field"
    );
    let other = iced::window::Id::unique();
    app.ui_state.windows.insert(
        other,
        WindowKind::UndockedTab {
            path: PathBuf::from("usb.snxfpt"),
            title: String::new(),
        },
    );
    assert_eq!(
        find_query_of(&app, other),
        None,
        "an undocked window: no field"
    );
    assert_eq!(
        find_query_of(&app, main),
        None,
        "the undocked tab left the main strip"
    );
    app.ui_state.tab_find.query = "pow".into();
    assert_eq!(
        find_query_of(&app, main).as_deref(),
        Some("pow"),
        "a filter keeps the field so it can be cleared"
    );
    assert_eq!(find_query_of(&app, other), None);
}

/// With a filter on, the "+N" menu lists only the hidden tabs that match it:
/// the strip and the menu read the same filtered tabs.
#[test]
fn the_overflow_menu_lists_only_the_hidden_tabs_the_filter_matches() {
    let names: Vec<String> = (1..=12)
        .flat_map(|n| [format!("usb-{n:02}.snxfpt"), format!("power-{n:02}.snxfpt")])
        .collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let (mut app, main) = app_with_tabs(&refs);
    let window = Size::new(640.0, 900.0);
    app.ui_state.window_size = (window.width, window.height);
    app.ui_state.tab_overflow_menu_open = true;
    app.ui_state.tab_find.query = "usb".into();
    let texts: Vec<String> = app
        .tab_overflow_menu_overlay(main)
        .into_iter()
        .flat_map(|layer| lay_out_texts(layer, window))
        .map(|text| text.text)
        .collect();
    let listed: Vec<&String> = texts
        .iter()
        .filter(|text| text.contains("usb-") || text.contains("power-"))
        .collect();
    assert!(
        !listed.is_empty(),
        "matching tabs hide behind +N: {texts:?}"
    );
    assert!(
        listed.iter().all(|text| text.contains("usb-")),
        "the menu lists a tab the filter hides: {texts:?}"
    );
}

/// The laid-out text holding `needle`.
fn text_with<'t>(texts: &'t [LaidOutText], needle: &str) -> &'t LaidOutText {
    texts
        .iter()
        .find(|text| text.text.contains(needle))
        .unwrap_or_else(|| panic!("no text holding {needle:?}: {texts:#?}"))
}

/// What clicks just right of the title holding `needle` send, over the
/// width of the tab's close square, on the main strip as the app builds it.
fn clicks_right_of(app: &Signex, main: iced::window::Id, needle: &str) -> Vec<TabMessage> {
    let none = HashSet::new();
    let marks = app.tab_strip_marks(main, &none, &none);
    let tabs = &app.document_state.tabs;
    let paths: HashSet<PathBuf> = tabs.iter().map(|tab| tab.path.clone()).collect();
    let tokens = &app.document_view.panel_ctx.tokens;
    let active = app.document_state.active_tab;
    let strip = || crate::tab_bar::view(tabs, active, None, &paths, true, &marks, tokens);
    let window = Size::new(1400.0, 40.0);
    let title = text_with(&lay_out_texts(strip(), window), needle).bounds;
    let y = title.y + title.height / 2.0;
    (0..48)
        .flat_map(|dx| {
            let at = Point::new(title.x + title.width + dx as f32, y);
            messages_on_click_at(strip(), window, None, at)
        })
        .collect()
}

/// After Pin Tab the app's strip marks the Project tab pinned, and the
/// strip draws its pin where the cross was: a click there closes nothing,
/// while the same clicks beside another tab hit its cross.
#[test]
fn a_pinned_project_tab_shows_its_pin_on_the_app_strip() {
    let (mut app, main) = app_with_tabs(&["a.snxfpt", "b.snxfpt"]);
    let id = ProjectId::test_id(1);
    app.document_state.tabs.push(TabInfo {
        title: "proj — Project".to_string(),
        path: PathBuf::from("/w/proj/proj.snxprj"),
        project_id: Some(id),
        kind: TabKind::Project(id),
    });
    app.document_view.project_tabs.entry(id).or_default();
    let _ = app.handle_tab_context_action(TabContextAction::TogglePin(2));
    let none = HashSet::new();
    assert_eq!(app.tab_strip_marks(main, &none, &none).pinned_tabs, vec![0]);
    let closes = |sent: &[TabMessage], idx: usize| {
        sent.iter()
            .any(|m| matches!(m, TabMessage::CloseClicked(i) if *i == idx))
    };
    let beside_sheet = clicks_right_of(&app, main, "a.snxfpt");
    assert!(
        closes(&beside_sheet, 1),
        "the sheet's cross closes it: {beside_sheet:?}"
    );
    let beside_pinned = clicks_right_of(&app, main, "Project");
    assert!(
        !closes(&beside_pinned, 0),
        "the pin closes nothing: {beside_pinned:?}"
    );
}
