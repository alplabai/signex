//! #3705: hovering Drawing Policy in a net class's row menu opens its
//! submenu, through the tick `Signex::subscription` really returns, as it
//! does for the other right-click menus.

use std::time::{Duration, Instant};

use futures::{StreamExt, stream};
use iced::advanced::subscription::{Hasher, Recipe, into_recipes};
use iced::{Point, Size};

use super::window_subscriptions::submenu_hover_tick;
use crate::app::schematic_layout::RowMenuTarget;
use crate::app::schematic_layout::fixture_tests::sheet_app;
use crate::app::{ContextSubmenu, Message, Signex};
use crate::layout_probe::{find, lay_out_texts, messages_for_moves, messages_on_click};

const SIZE: Size = Size::new(1400.0, 900.0);
const LAUNCHER: &str = "Drawing Policy";
const FLYOUT_ROW: &str = "Use default";

fn identity(recipe: &dyn Recipe<Output = Message>) -> u64 {
    let mut hasher = Hasher::default();
    recipe.hash(&mut hasher);
    std::hash::Hasher::finish(&hasher)
}

/// The submenu tick the app subscribes to now, if it does.
fn live_tick(app: &Signex) -> Option<Box<dyn Recipe<Output = Message>>> {
    let wanted: Vec<u64> = into_recipes(submenu_hover_tick(true))
        .iter()
        .map(|recipe| identity(recipe.as_ref()))
        .collect();
    into_recipes(app.subscription())
        .into_iter()
        .find(|recipe| wanted.contains(&identity(recipe.as_ref())))
}

/// Run the app's submenu tick once, `waited` after the last hover change.
fn tick_after(app: &mut Signex, waited: Duration) {
    let back = |at: Instant| at.checked_sub(waited).expect("a running clock");
    let interaction = &mut app.interaction_state;
    if let Some((_, since)) = interaction.pending_submenu.as_mut() {
        *since = back(*since);
    }
    if let Some(since) = interaction.submenu_unhovered_since.as_mut() {
        *since = back(*since);
    }
    let recipe = live_tick(app).expect("the app ticks the open menu's submenu");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("a runtime");
    let message = runtime.block_on(async move {
        let mut ticks = recipe.stream(stream::empty().boxed());
        ticks.next().await
    });
    let _ = app.update(message.expect("a tick"));
}

/// The project's sheet in view, with the class PWR's row menu open in main.
fn app_with_a_class_menu(dir: &tempfile::TempDir) -> (Signex, iced::window::Id) {
    let mut app = sheet_app(dir);
    app.ui_state.first_run_tour_open = false;
    app.interaction_state.last_mouse_pos = (400.0, 300.0);
    let main = app.ui_state.main_window_id.expect("main window");
    let panel = crate::panels::modules::row_menu(RowMenuTarget::NetClass("PWR".into()));
    let _ = app.update(Message::Dock(crate::dock::DockMessage::Panel(panel)));
    (app, main)
}

fn centre(app: &Signex, window: iced::window::Id, label: &str) -> Point {
    let texts = lay_out_texts(app.view(window), SIZE);
    find(&texts, label).bounds.center()
}

/// Move the pointer through `points` over the window's view.
fn move_through(app: &mut Signex, window: iced::window::Id, points: &[Point]) {
    for message in messages_for_moves(app.view(window), SIZE, points) {
        let _ = app.update(message);
    }
}

fn open(app: &Signex) -> Option<ContextSubmenu> {
    app.interaction_state.context_submenu
}

#[test]
fn hovering_drawing_policy_opens_its_submenu_and_leaving_both_closes_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, main) = app_with_a_class_menu(&dir);
    let launcher = centre(&app, main, LAUNCHER);
    move_through(&mut app, main, &[launcher]);
    assert_eq!(open(&app), None, "a hover waits for the tick");
    tick_after(&mut app, Duration::from_millis(250));
    assert_eq!(open(&app), Some(ContextSubmenu::ClassPolicy));

    let row = centre(&app, main, FLYOUT_ROW);
    move_through(&mut app, main, &[launcher, row]);
    tick_after(&mut app, Duration::from_millis(250));
    assert_eq!(
        open(&app),
        Some(ContextSubmenu::ClassPolicy),
        "the pointer is in the submenu"
    );

    let away = Point::new(SIZE.width - 300.0, SIZE.height - 200.0);
    move_through(&mut app, main, &[row, away]);
    tick_after(&mut app, Duration::from_millis(250));
    assert_eq!(open(&app), None, "the pointer left the submenu");
    assert!(
        app.ui_state.schematic_layout.row_menu.is_some(),
        "the menu itself stays"
    );
}

#[test]
fn a_click_on_drawing_policy_still_opens_its_submenu_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, main) = app_with_a_class_menu(&dir);
    for message in messages_on_click(app.view(main), SIZE, LAUNCHER) {
        let _ = app.update(message);
    }
    assert_eq!(open(&app), Some(ContextSubmenu::ClassPolicy));
}

#[test]
fn the_submenu_tick_stops_when_the_row_menu_closes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _main) = app_with_a_class_menu(&dir);
    assert!(live_tick(&app).is_some());
    let esc = app.layout_row_menu_escape().expect("an open row menu");
    let _ = app.update(esc);
    assert!(live_tick(&app).is_none());
}
