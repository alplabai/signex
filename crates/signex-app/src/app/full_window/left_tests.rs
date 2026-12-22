//! A full-window surface is told when it stops being on screen (#4178): by
//! Esc, the header's Leave, the command, `leave_message()` or another
//! surface replacing it, once, through its own view `update`.

use std::sync::{Arc, Mutex};

use iced::{Element, Task, Widget as _};
use signex_widgets::text;

use crate::app::command::CommandArgs;
use crate::app::command::bridge::core_to_message;
use crate::app::{FullWindowMsg, InputMsg, Message, Signex, WindowMsg};
use crate::dock::{DockMessage, PanelPosition};
use crate::extension::points::FullWindowSurfaceKind;
use crate::extension::{
    Extension, ExtensionHost, ExtensionId, ExtensionMsg, ExtensionPoints, ExtensionView,
    FullWindowSurfaceLeft, ViewContext,
};
use crate::keymap::AppCommandId;
use crate::panels::PanelKind;

const FIRST: &str = "ext.visit.first";
const SECOND: &str = "ext.visit.second";
const TITLE: signex_i18n::MessageId = signex_i18n::ids::PANELS_KIND_TODO;

/// The Esc a surface takes when it answers `Some`.
#[derive(Debug, Clone, PartialEq)]
struct EscTaken;

/// What the extension and its surfaces received.
#[derive(Debug, Default)]
struct Log {
    /// Each notice a surface's view `update` got: the view's key and the
    /// surface the notice names.
    left: Vec<(&'static str, &'static str)>,
    /// Each notice the extension's own `update` got.
    extension_left: u32,
    /// The Esc messages a surface took.
    escapes_taken: u32,
}

/// A surface that records the notices its `update` receives.
struct Surface {
    owner: ExtensionId,
    key: &'static str,
    takes_escape: bool,
    log: Arc<Mutex<Log>>,
}

impl ExtensionView for Surface {
    fn view<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(signex_i18n::t!(cx.i18n, TITLE)).boxed()
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        let mut log = self.log.lock().expect("log");
        if let Some(left) = message.payload::<FullWindowSurfaceLeft>() {
            log.left.push((self.key, left.surface.key()));
        }
        if message.payload::<EscTaken>().is_some() {
            log.escapes_taken += 1;
        }
        Task::none()
    }

    fn escape(&self, _cx: ViewContext<'_>) -> Option<ExtensionMsg> {
        self.takes_escape
            .then(|| ExtensionMsg::for_view(self.owner.clone(), self.key, EscTaken))
    }
}

struct Visit {
    takes_escape: bool,
    log: Arc<Mutex<Log>>,
}

impl Extension for Visit {
    fn name(&self) -> &str {
        "visit"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        for key in [FIRST, SECOND] {
            let surface = Surface {
                owner: points.owner().clone(),
                key,
                takes_escape: self.takes_escape,
                log: Arc::clone(&self.log),
            };
            points
                .full_window
                .add(key, TITLE, surface)
                .expect("the surface");
        }
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        if message.payload::<FullWindowSurfaceLeft>().is_some() {
            self.log.lock().expect("log").extension_left += 1;
        }
        Task::none()
    }
}

fn app_where_escape_is_taken(takes_escape: bool) -> (Signex, Arc<Mutex<Log>>) {
    let log = Arc::new(Mutex::new(Log::default()));
    let visit = Visit {
        takes_escape,
        log: Arc::clone(&log),
    };
    let host = ExtensionHost::install(vec![Box::new(visit)]).expect("installs");
    let (mut app, _boot) = Signex::new();
    let dock = &mut app.document_view.dock;
    dock.add_panel(PanelPosition::Left, PanelKind::Projects);
    dock.add_panel(PanelPosition::Right, PanelKind::Properties);
    app.ui_state.first_run_tour_open = false;
    (app.with_extensions(host), log)
}

fn app() -> (Signex, Arc<Mutex<Log>>) {
    app_where_escape_is_taken(false)
}

fn surface(app: &Signex, key: &str) -> FullWindowSurfaceKind {
    app.extensions()
        .full_window_surface(key)
        .expect("registered")
}

fn left(log: &Arc<Mutex<Log>>) -> Vec<(&'static str, &'static str)> {
    log.lock().expect("log").left.clone()
}

/// Enter `key`, change the workspace while it is on screen, run `leave`,
/// and check the workspace is back and the surface got one notice.
fn assert_one_notice_for(leave: impl FnOnce(&mut Signex)) {
    let (mut app, log) = app();
    let before = app.capture_workspace_snapshot();
    let _ = app.update(surface(&app, FIRST).enter_message());
    let dock = &mut app.document_view.dock;
    dock.update(DockMessage::ToggleCollapse(PanelPosition::Left));
    dock.close_panel(PanelKind::Properties);
    assert!(left(&log).is_empty(), "entering tells nobody");

    leave(&mut app);
    assert_eq!(app.full_window_surface(), None);
    assert!(
        app.capture_workspace_snapshot() == before,
        "the workspace is back"
    );
    assert_eq!(
        left(&log),
        vec![(FIRST, FIRST)],
        "one notice, to the surface"
    );
    assert_eq!(log.lock().expect("log").extension_left, 0);
}

fn press_escape(app: &mut Signex) {
    let window = app.ui_state.main_window_id;
    let _ = app.update(Message::Input(InputMsg::EscapePressed { window }));
}

#[test]
fn escape_tells_the_surface_it_left() {
    assert_one_notice_for(press_escape);
}

#[test]
fn the_headers_leave_tells_the_surface_it_left() {
    assert_one_notice_for(|app| {
        // What the header's Leave button sends.
        let pressed = Message::Window(WindowMsg::FullWindow(FullWindowMsg::LeaveRequested));
        let _ = app.update(pressed);
    });
}

#[test]
fn the_leave_command_tells_the_surface_it_left() {
    assert_one_notice_for(|app| {
        let command = AppCommandId::new("leave_full_window_surface").expect("a catalog id");
        let msg = core_to_message(&command, &CommandArgs::none()).expect("bridged");
        let _ = app.update(msg);
    });
}

#[test]
fn the_leave_message_tells_the_surface_it_left() {
    assert_one_notice_for(|app| {
        let _ = app.update(FullWindowSurfaceKind::leave_message());
    });
}

#[test]
fn a_replaced_surface_is_told_and_the_entered_one_is_not() {
    let (mut app, log) = app();
    let _ = app.update(surface(&app, FIRST).enter_message());
    let _ = app.update(surface(&app, SECOND).enter_message());
    assert_eq!(app.full_window_surface(), Some(surface(&app, SECOND)));
    assert_eq!(left(&log), vec![(FIRST, FIRST)], "only the first is told");

    let _ = app.update(FullWindowSurfaceKind::leave_message());
    assert_eq!(left(&log), vec![(FIRST, FIRST), (SECOND, SECOND)]);
    assert_eq!(log.lock().expect("log").extension_left, 0);
}

#[test]
fn entering_the_surface_on_screen_again_tells_nobody() {
    let (mut app, log) = app();
    let first = surface(&app, FIRST);
    let _ = app.update(first.enter_message());
    let _ = app.update(first.enter_message());
    assert_eq!(app.full_window_surface(), Some(first));
    assert!(left(&log).is_empty(), "{:?}", left(&log));
}

#[test]
fn a_leave_with_no_surface_on_screen_tells_nobody() {
    let (mut app, log) = app();
    let _ = app.update(FullWindowSurfaceKind::leave_message());
    press_escape(&mut app);
    assert!(left(&log).is_empty(), "{:?}", left(&log));
    assert_eq!(log.lock().expect("log").extension_left, 0);
}

#[test]
fn a_surface_that_takes_the_escape_stays_and_is_not_told() {
    let (mut app, log) = app_where_escape_is_taken(true);
    let first = surface(&app, FIRST);
    let _ = app.update(first.enter_message());
    press_escape(&mut app);
    assert_eq!(app.full_window_surface(), Some(first), "the surface stays");
    let log = log.lock().expect("log");
    assert_eq!(log.escapes_taken, 1, "the surface took the Esc");
    assert!(log.left.is_empty(), "{:?}", log.left);
}
