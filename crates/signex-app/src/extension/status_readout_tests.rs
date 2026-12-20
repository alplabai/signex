//! #4109: while a full-window surface covers the window, the status bar's
//! zoom and cursor readouts come from the surface, never from the editor
//! canvas behind it. A surface that says nothing reads as having no camera.

use std::sync::{Arc, Mutex};

use iced::widget::Space;
use iced::{Element, Widget as _};

use crate::app::{Message, Signex};
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, ExtensionView, StatusReadout,
    ViewContext,
};

const SURFACE: &str = "ext.readout.surface";
const TITLE: signex_i18n::MessageId = signex_i18n::ids::PANELS_KIND_TODO;
/// What the status bar shows over a view with no camera.
const NO_CAMERA_ZOOM: f64 = 100.0;

type Said = Arc<Mutex<Option<StatusReadout>>>;

/// A surface that says `said` of its own view.
struct Surface {
    said: Said,
}

impl ExtensionView for Surface {
    fn view<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        Space::new().boxed()
    }

    fn status_readout(&self, _cx: ViewContext<'_>) -> Option<StatusReadout> {
        self.said.lock().expect("said").clone()
    }
}

struct Readout {
    said: Said,
}

impl Extension for Readout {
    fn name(&self) -> &str {
        "readout"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let surface = Surface {
            said: Arc::clone(&self.said),
        };
        points
            .full_window
            .add(SURFACE, TITLE, surface)
            .expect("the surface");
    }
}

/// The main window of an app with the extension installed, its editor canvas
/// zoomed away from the no-camera value and its cursor at (7, 8).
fn app(said: Option<StatusReadout>) -> (Signex, iced::window::Id, Said) {
    let said: Said = Arc::new(Mutex::new(said));
    let host = ExtensionHost::install(vec![Box::new(Readout {
        said: Arc::clone(&said),
    })])
    .expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    let window = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(window);
    app.ui_state.cursor_x = 7.0;
    app.ui_state.cursor_y = 8.0;
    let viewport = iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(800.0, 600.0));
    app.interaction_state.canvas.set_viewport(viewport);
    assert!(app.interaction_state.canvas.zoom_about_centre(true, 1.5));
    (app, window, said)
}

fn enter(app: &mut Signex) {
    let kind = app
        .extensions()
        .full_window_surface(SURFACE)
        .expect("registered");
    let _ = app.update(kind.enter_message());
    assert!(app.full_window_surface().is_some(), "fixture: surface up");
}

fn leave(app: &mut Signex) {
    let _ = app.update(Message::Window(crate::app::WindowMsg::FullWindow(
        crate::app::FullWindowMsg::LeaveRequested,
    )));
    assert!(app.full_window_surface().is_none(), "fixture: surface left");
}

#[test]
fn a_surface_that_says_nothing_reads_as_having_no_camera() {
    let (mut app, window, _said) = app(None);
    let editor = app.status_zoom(window);
    assert_ne!(editor, NO_CAMERA_ZOOM, "fixture: the editor is zoomed");
    enter(&mut app);
    assert_eq!(app.status_zoom(window), NO_CAMERA_ZOOM);
    assert_eq!(app.status_cursor(window), (0.0, 0.0));
}

#[test]
fn a_surface_that_supplies_a_zoom_and_cursor_reads_them() {
    let said = StatusReadout::new()
        .with_zoom_percent(42.0)
        .with_cursor_mm(3.0, 4.0);
    let (mut app, window, _said) = app(Some(said));
    enter(&mut app);
    assert_eq!(app.status_zoom(window), 42.0);
    assert_eq!(app.status_cursor(window), (3.0, 4.0));
}

#[test]
fn a_value_the_surface_leaves_out_reads_as_no_camera() {
    let (mut app, window, _said) = app(Some(StatusReadout::new().with_zoom_percent(42.0)));
    enter(&mut app);
    assert_eq!(app.status_zoom(window), 42.0);
    assert_eq!(app.status_cursor(window), (0.0, 0.0));
}

#[test]
fn the_readout_follows_what_the_surface_says_now() {
    let (mut app, window, said) = app(Some(StatusReadout::new().with_zoom_percent(42.0)));
    enter(&mut app);
    assert_eq!(app.status_zoom(window), 42.0);
    *said.lock().expect("said") = Some(StatusReadout::new().with_zoom_percent(250.0));
    assert_eq!(app.status_zoom(window), 250.0);
}

#[test]
fn leaving_the_surface_gives_the_editors_readout_back() {
    let (mut app, window, _said) = app(Some(
        StatusReadout::new()
            .with_zoom_percent(42.0)
            .with_cursor_mm(3.0, 4.0),
    ));
    let (zoom, cursor) = (app.status_zoom(window), app.status_cursor(window));
    assert_ne!(zoom, NO_CAMERA_ZOOM, "fixture: the editor is zoomed");
    assert_eq!(cursor, (7.0, 8.0), "fixture: the editor's cursor");
    enter(&mut app);
    assert_ne!(app.status_zoom(window), zoom, "the surface's own");
    leave(&mut app);
    assert_eq!(app.status_zoom(window), zoom);
    assert_eq!(app.status_cursor(window), cursor);
}

#[test]
fn another_window_keeps_reading_its_own_canvas() {
    let (mut app, _main, _said) = app(None);
    enter(&mut app);
    let other = iced::window::Id::unique();
    let sheet = crate::canvas::CanvasSlot::new();
    sheet.set_viewport(iced::Rectangle::new(
        iced::Point::ORIGIN,
        iced::Size::new(800.0, 600.0),
    ));
    assert!(sheet.zoom_about_centre(false, 1.5));
    let own = sheet.zoom_percent();
    app.interaction_state.canvases.insert(other, sheet);
    assert_ne!(own, NO_CAMERA_ZOOM, "fixture: its own zoom stands out");
    assert_eq!(app.status_zoom(other), own, "its own canvas");
}

fn said_text(text: &str) -> signex_i18n::Translatable {
    signex_i18n::Translatable::verbatim(signex_i18n::UserText::new(text.to_owned()))
}

/// The bar's texts and flags reach it written out, and a value the surface
/// leaves out is not on the bar.
#[test]
fn a_surfaces_texts_and_values_reach_the_bar() {
    let said = StatusReadout::new()
        .with_left(said_text("Supply"))
        .with_right(said_text("Ready"))
        .with_zoom_percent(42.0);
    let (mut app, window, _said) = app(Some(said));
    enter(&mut app);
    let bar = app.status_extension(window).expect("a surface covers it");
    assert_eq!(bar.left.as_deref(), Some("Supply"));
    assert_eq!(bar.right.as_deref(), Some("Ready"));
    assert!(bar.has_zoom && !bar.has_cursor, "{bar:?}");
}

/// A surface that supplies nothing has a bar with nothing on it.
#[test]
fn a_surface_that_supplies_nothing_has_nothing_on_its_bar() {
    let (mut app, window, _said) = app(None);
    enter(&mut app);
    let bar = app.status_extension(window).expect("a surface covers it");
    assert_eq!(bar, crate::status_bar::ExtensionReadout::default());
}

/// Leaving the surface brings the editor's bar back: no surface readout.
#[test]
fn leaving_the_surface_brings_the_editors_bar_back() {
    let (mut app, window, _said) = app(Some(StatusReadout::new().with_left(said_text("Supply"))));
    assert!(app.status_extension(window).is_none(), "before entering");
    enter(&mut app);
    assert!(app.status_extension(window).is_some(), "while entered");
    leave(&mut app);
    assert!(app.status_extension(window).is_none(), "after leaving");
}
