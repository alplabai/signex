//! An extension hides its panel wherever it is, and its views read which
//! panels and which full-window surface are on screen (#4039).

use std::sync::{Arc, Mutex};

use iced::widget::Space;
use iced::{Element, Widget as _};

use crate::app::{Message, Signex};
use crate::dock::{DockMessage, PanelPosition, PanelSite};
use crate::extension::points::ExtensionPanelKind;
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, ExtensionView, ViewContext,
};
use crate::panels::PanelKind;

const PANEL: &str = "ext.watcher.panel";
const SURFACE: &str = "ext.watcher.review";
const TITLE: signex_i18n::MessageId = signex_i18n::ids::PANELS_KIND_TODO;

/// What a view read: whether the panel is shown, and the surface on screen.
type Seen = Arc<Mutex<Vec<(bool, Option<&'static str>)>>>;

/// A view that records what its view context says each time it is drawn.
struct Watch {
    seen: Seen,
}

impl ExtensionView for Watch {
    fn view<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        let read = (cx.panel_shown(PANEL), cx.surface);
        self.seen.lock().expect("seen").push(read);
        Space::new().boxed()
    }
}

struct Watcher {
    seen: Seen,
}

impl Extension for Watcher {
    fn name(&self) -> &str {
        "watcher"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let panel = Watch {
            seen: Arc::clone(&self.seen),
        };
        let surface = Watch {
            seen: Arc::clone(&self.seen),
        };
        points
            .panels
            .add(PANEL, TITLE, PanelPosition::Right, panel)
            .expect("the panel");
        points
            .full_window
            .add(SURFACE, TITLE, surface)
            .expect("the surface");
    }
}

fn app_with_watcher() -> (Signex, Seen) {
    let seen: Seen = Arc::default();
    let watcher = Watcher {
        seen: Arc::clone(&seen),
    };
    let host = ExtensionHost::install(vec![Box::new(watcher)]).expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.first_run_tour_open = false;
    (app, seen)
}

fn panel(app: &Signex) -> ExtensionPanelKind {
    app.extensions().panel(PANEL).expect("registered")
}

fn kind(app: &Signex) -> PanelKind {
    PanelKind::Extension(panel(app))
}

fn is_open(app: &Signex) -> bool {
    app.is_panel_open(kind(app))
}

fn send(app: &mut Signex, message: Message) {
    let _ = app.update(message);
}

fn open(app: &mut Signex) {
    let message = panel(app).open_message();
    send(app, message);
}

fn close(app: &mut Signex) {
    let message = panel(app).close_message();
    send(app, message);
}

/// Draw the panel and give back what its view context said.
fn read_in_panel(app: &Signex, seen: &Seen) -> (bool, Option<&'static str>) {
    let tokens = &app.document_view.panel_ctx.tokens;
    let now = app.extensions().agent_connections();
    let cx = ViewContext::new(tokens, app.ui_state.i18n.as_ref(), now);
    let drawn = app.extensions().view_panel(panel(app), cx);
    drop(drawn);
    seen.lock()
        .expect("seen")
        .pop()
        .expect("the view was drawn")
}

/// Open the panel, then dock another panel in its region in front of it.
fn open_behind_another_tab(app: &mut Signex) {
    open(app);
    let watched = kind(app);
    let Some(PanelSite::Docked(position, _)) = app.document_view.dock.locate(watched) else {
        panic!("the panel docks");
    };
    let other = PanelKind::History;
    let dock = &mut app.document_view.dock;
    dock.close_panel(other);
    dock.add_panel(position, other);
    dock.show_panel(other);
    assert!(!dock.is_frontmost(watched), "fixture: behind");
}

#[test]
fn close_message_hides_the_panel_in_front_or_behind_another_tab() {
    let (mut app, _) = app_with_watcher();
    open(&mut app);
    assert!(is_open(&app), "fixture: open");
    close(&mut app);
    assert!(!is_open(&app), "in front");

    open_behind_another_tab(&mut app);
    close(&mut app);
    assert!(!is_open(&app), "behind another tab");

    // Nothing to hide: nothing changes.
    close(&mut app);
    assert!(!is_open(&app));
}

#[test]
fn close_message_hides_a_floating_panel() {
    let (mut app, _) = app_with_watcher();
    open(&mut app);
    let watched = kind(&app);
    let Some(PanelSite::Docked(position, index)) = app.document_view.dock.locate(watched) else {
        panic!("the panel docks");
    };
    app.document_view
        .dock
        .update(DockMessage::UndockPanel(position, index));
    assert!(matches!(
        app.document_view.dock.locate(watched),
        Some(PanelSite::Floating(_))
    ));
    close(&mut app);
    assert!(!is_open(&app));
}

#[test]
fn close_message_closes_a_detached_panels_window() {
    let (mut app, _) = app_with_watcher();
    let watched = kind(&app);
    let id = iced::window::Id::unique();
    app.ui_state
        .windows
        .insert(id, crate::app::WindowKind::DetachedPanel(watched));
    let message = panel(&app).close_message();
    let task = app.update(message);
    assert_ne!(
        task.units(),
        0,
        "the window is closed, as the person's close does"
    );
}

/// #4039: once the OS reports the closed window gone, the panel is not
/// docked again: hidden wherever it was. The person's close of a detached
/// panel's window still docks it again.
#[test]
fn close_message_on_a_detached_panel_leaves_it_hidden_after_the_window_closes() {
    use crate::app::WindowMsg;
    let (mut app, _) = app_with_watcher();
    let watched = kind(&app);
    app.document_view.dock.close_panel(watched);
    let id = iced::window::Id::unique();
    app.ui_state
        .windows
        .insert(id, crate::app::WindowKind::DetachedPanel(watched));
    close(&mut app);
    send(
        &mut app,
        Message::Window(WindowMsg::SecondaryWindowClosed(id)),
    );
    assert!(!is_open(&app), "hidden, not docked again");
    assert!(app.document_view.dock.locate(watched).is_none());
    assert!(app.extensions.panel_windows_closing.is_empty());

    // Control: the person's own close of the window docks it again.
    let id = iced::window::Id::unique();
    app.ui_state
        .windows
        .insert(id, crate::app::WindowKind::DetachedPanel(watched));
    send(
        &mut app,
        Message::Window(WindowMsg::SecondaryWindowClosed(id)),
    );
    assert!(is_open(&app), "docked again after the person's close");
}

/// #4039: the close is kept by window. A window `close_message` closed
/// whose close the OS never reports does not hide the panel when the
/// person later closes another window of it: that one docks again.
#[test]
fn an_unreported_close_does_not_hide_a_later_window_of_the_panel() {
    use crate::app::WindowMsg;
    let (mut app, _) = app_with_watcher();
    let watched = kind(&app);
    app.document_view.dock.close_panel(watched);
    let first = iced::window::Id::unique();
    app.ui_state
        .windows
        .insert(first, crate::app::WindowKind::DetachedPanel(watched));
    close(&mut app);
    assert_eq!(app.extensions.panel_windows_closing, vec![first]);
    // The OS never reports `first` gone; the person detaches the panel
    // again into a window of its own.
    app.ui_state.windows.remove(&first);
    let later = iced::window::Id::unique();
    app.ui_state
        .windows
        .insert(later, crate::app::WindowKind::DetachedPanel(watched));
    send(
        &mut app,
        Message::Window(WindowMsg::SecondaryWindowClosed(later)),
    );
    assert!(is_open(&app), "the person's close docks it again");
    assert!(app.document_view.dock.locate(watched).is_some());
}

#[test]
fn a_view_reads_whether_the_panel_is_shown_and_the_surface_on_screen() {
    let (mut app, seen) = app_with_watcher();
    send(&mut app, Message::noop());
    assert_eq!(read_in_panel(&app, &seen), (false, None), "not open");

    open(&mut app);
    assert_eq!(read_in_panel(&app, &seen), (true, None), "open, in front");

    open_behind_another_tab(&mut app);
    send(&mut app, Message::noop());
    assert_eq!(read_in_panel(&app, &seen), (false, None), "behind a tab");

    open(&mut app);
    let surface = app
        .extensions()
        .full_window_surface(SURFACE)
        .expect("registered");
    send(&mut app, surface.enter_message());
    assert_eq!(
        read_in_panel(&app, &seen),
        (false, Some(SURFACE)),
        "the surface takes the docks' place"
    );

    send(
        &mut app,
        crate::extension::points::FullWindowSurfaceKind::leave_message(),
    );
    assert_eq!(read_in_panel(&app, &seen), (true, None), "back");
}
