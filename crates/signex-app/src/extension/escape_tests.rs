//! #4039: Esc asks the extension's surface on screen. The host's popovers
//! and dialogs go first; then the full-window surface on screen, whose
//! answer replaces leaving it; with no surface up, a shown panel after the
//! host's menus and before the tool reset. `None` keeps the Esc as before.

use std::sync::{Arc, Mutex};

use iced::widget::Space;
use iced::{Element, Task, Widget as _};

use crate::app::{InputMsg, Message, Signex, Tool};
use crate::dock::PanelPosition;
use crate::extension::{
    Extension, ExtensionHost, ExtensionId, ExtensionMsg, ExtensionPoints, ExtensionView,
    TitleBarView, ViewContext,
};

const SURFACE: &str = "ext.esc.surface";
const PANEL: &str = "ext.esc.panel";
const ITEM: &str = "ext.esc.item";
/// A second panel in the same region, opened in front of `PANEL`.
const FRONT: &str = "ext.esc.front";
/// The other extension's panel, in the left region.
const OTHER: &str = "ext.other.panel";
const TITLE: signex_i18n::MessageId = signex_i18n::ids::PANELS_KIND_TODO;

/// The message a surface's Esc answer carries.
#[derive(Debug)]
struct EscTaken;

/// Which surfaces were asked, and which received their answer.
#[derive(Debug, Default)]
struct Log {
    asked: Vec<&'static str>,
    taken: Vec<&'static str>,
}

type Shared = Arc<Mutex<Log>>;

/// A surface or panel that answers Esc when `takes` holds.
struct Answer {
    owner: ExtensionId,
    key: &'static str,
    takes: bool,
    log: Shared,
}

impl ExtensionView for Answer {
    fn view<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        Space::new().boxed()
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        if message.payload::<EscTaken>().is_some() {
            self.log.lock().expect("log").taken.push(self.key);
        }
        Task::none()
    }

    fn escape(&self, _cx: ViewContext<'_>) -> Option<ExtensionMsg> {
        self.log.lock().expect("log").asked.push(self.key);
        self.takes
            .then(|| ExtensionMsg::for_view(self.owner.clone(), self.key, EscTaken))
    }
}

struct Blank;

impl TitleBarView for Blank {
    fn control<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        Space::new().boxed()
    }

    fn popover<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        Space::new().boxed()
    }
}

struct Esc {
    takes: bool,
    log: Shared,
}

impl Extension for Esc {
    fn name(&self) -> &str {
        "esc"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let answer = |key| Answer {
            owner: points.owner().clone(),
            key,
            takes: self.takes,
            log: Arc::clone(&self.log),
        };
        let (surface, panel, front) = (answer(SURFACE), answer(PANEL), answer(FRONT));
        points
            .full_window
            .add(SURFACE, TITLE, surface)
            .expect("the surface");
        points
            .panels
            .add(PANEL, TITLE, PanelPosition::Right, panel)
            .expect("the panel");
        points
            .panels
            .add(FRONT, TITLE, PanelPosition::Right, front)
            .expect("the front panel");
        points.title_bar.add(ITEM, TITLE, Blank).expect("the item");
    }
}

/// The app with the extension installed and the wire tool armed, which a
/// fall-through Esc resets.
fn app(takes: bool) -> (Signex, Shared) {
    let log = Shared::default();
    let host = ExtensionHost::install(vec![Box::new(Esc {
        takes,
        log: Arc::clone(&log),
    })])
    .expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.first_run_tour_open = false;
    app.interaction_state.current_tool = Tool::Wire;
    (app, log)
}

fn esc(app: &mut Signex) {
    let _ = app.update(Message::Input(InputMsg::EscapePressed { window: None }));
}

fn enter_surface(app: &mut Signex) {
    let kind = app
        .extensions()
        .full_window_surface(SURFACE)
        .expect("registered");
    let _ = app.update(kind.enter_message());
    assert!(app.full_window_surface().is_some(), "fixture: surface up");
}

fn open_panel(app: &mut Signex) {
    let kind = app.extensions().panel(PANEL).expect("registered");
    let _ = app.update(kind.open_message());
}

fn close_panel(app: &mut Signex) {
    let kind = app.extensions().panel(PANEL).expect("registered");
    let _ = app.update(kind.close_message());
}

/// Takes the log so far, leaving it empty.
fn take(log: &Shared) -> Log {
    std::mem::take(&mut *log.lock().expect("log"))
}

#[test]
fn with_no_answer_esc_leaves_the_surface_and_resets_the_tool_as_before() {
    let (mut app, log) = app(false);
    enter_surface(&mut app);
    esc(&mut app);
    assert!(app.full_window_surface().is_none(), "the surface left");
    assert_eq!(app.interaction_state.current_tool, Tool::Wire, "one step");
    let seen = take(&log);
    assert_eq!(seen.asked, [SURFACE], "asked once");
    assert!(seen.taken.is_empty());

    open_panel(&mut app);
    esc(&mut app);
    assert_eq!(app.interaction_state.current_tool, Tool::Select, "reset");
    let seen = take(&log);
    assert_eq!(seen.asked, [PANEL], "the shown panel was asked");
    assert!(seen.taken.is_empty());
}

#[test]
fn the_surface_on_screen_takes_esc_instead_of_leaving() {
    let (mut app, log) = app(true);
    // Open, but docked under the surface: not on screen, not asked.
    open_panel(&mut app);
    enter_surface(&mut app);
    let kind = app.extensions().panel(PANEL).expect("registered");
    assert!(
        app.is_panel_open(crate::panels::PanelKind::Extension(kind)),
        "fixture: the panel is open in the dock"
    );
    assert!(
        !app.extensions.shown.panels.contains(&PANEL),
        "fixture: the surface hides it"
    );
    esc(&mut app);
    assert!(app.full_window_surface().is_some(), "the surface stays");
    assert_eq!(app.interaction_state.current_tool, Tool::Wire);
    let seen = take(&log);
    assert_eq!(seen.asked, [SURFACE], "one ask per press");
    assert_eq!(seen.taken, [SURFACE], "routed to the surface's update");
}

#[test]
fn the_hosts_title_bar_popover_takes_esc_before_the_surface() {
    let (mut app, log) = app(true);
    enter_surface(&mut app);
    let pressed = app.extensions.title_bar_items()[0].pressed();
    let _ = app.update(pressed);
    assert_eq!(
        app.extensions.open_title_bar_item(),
        Some(ITEM),
        "fixture: the popover is open"
    );
    esc(&mut app);
    assert_eq!(app.extensions.open_title_bar_item(), None, "closed first");
    assert!(app.full_window_surface().is_some());
    let seen = take(&log);
    assert!(seen.asked.is_empty(), "the surface was not asked: {seen:?}");

    esc(&mut app);
    assert_eq!(take(&log).taken, [SURFACE], "then the surface");
}

#[test]
fn a_shown_panels_answer_stops_the_tool_reset() {
    let (mut app, log) = app(true);
    open_panel(&mut app);
    esc(&mut app);
    assert_eq!(app.interaction_state.current_tool, Tool::Wire, "no reset");
    let seen = take(&log);
    assert_eq!(seen.asked, [PANEL]);
    assert_eq!(seen.taken, [PANEL]);
}

/// A panel detached into a window of its own is that window's: an Esc in
/// the main window does not ask it, an Esc typed in its window does.
#[test]
fn a_detached_panel_answers_only_in_its_own_window() {
    let (mut app, log) = app(true);
    let kind = app.extensions().panel(PANEL).expect("registered");
    let window = iced::window::Id::unique();
    app.ui_state.windows.insert(
        window,
        crate::app::WindowKind::DetachedPanel(crate::panels::PanelKind::Extension(kind)),
    );
    let _ = app.update(Message::noop());
    assert!(
        app.extensions.shown.panels.contains(&PANEL),
        "fixture: on screen in its window"
    );

    esc(&mut app);
    assert_eq!(app.interaction_state.current_tool, Tool::Select, "reset");
    assert!(
        take(&log).asked.is_empty(),
        "not asked from the main window"
    );

    app.interaction_state.current_tool = Tool::Wire;
    let _ = app.update(Message::Input(InputMsg::EscapePressed {
        window: Some(window),
    }));
    let seen = take(&log);
    assert_eq!(seen.asked, [PANEL], "asked in its own window");
    assert_eq!(seen.taken, [PANEL]);
    assert_eq!(app.interaction_state.current_tool, Tool::Wire);
}

#[test]
fn a_panel_not_on_screen_is_not_asked() {
    let (mut app, log) = app(true);
    open_panel(&mut app);
    close_panel(&mut app);
    esc(&mut app);
    assert_eq!(app.interaction_state.current_tool, Tool::Select, "reset");
    let seen = take(&log);
    assert!(seen.asked.is_empty(), "{seen:?}");
}

fn panel_kind(app: &Signex, key: &str) -> crate::panels::PanelKind {
    crate::panels::PanelKind::Extension(app.extensions().panel(key).expect("registered"))
}

#[test]
fn a_panel_docked_behind_another_tab_is_not_asked() {
    let (mut app, log) = app(true);
    open_panel(&mut app);
    let front = app.extensions().panel(FRONT).expect("registered");
    let _ = app.update(front.open_message());
    assert!(
        !app.document_view.dock.is_frontmost(panel_kind(&app, PANEL)),
        "fixture: behind the front tab"
    );
    esc(&mut app);
    let seen = take(&log);
    assert_eq!(seen.asked, [FRONT], "only the tab in front was asked");
    assert_eq!(seen.taken, [FRONT]);
}

#[test]
fn a_panel_in_a_collapsed_region_is_not_asked() {
    let (mut app, log) = app(true);
    open_panel(&mut app);
    app.document_view
        .dock
        .update(crate::dock::DockMessage::ToggleCollapse(
            PanelPosition::Right,
        ));
    let _ = app.update(Message::noop());
    assert!(
        app.document_view.dock.is_collapsed(PanelPosition::Right),
        "fixture: the region is collapsed"
    );
    esc(&mut app);
    assert_eq!(app.interaction_state.current_tool, Tool::Select, "reset");
    assert!(take(&log).asked.is_empty());
}

#[test]
fn a_host_dialog_takes_esc_before_a_shown_panel() {
    let (mut app, log) = app(true);
    open_panel(&mut app);
    app.ui_state.keyboard_shortcuts_open = true;
    esc(&mut app);
    assert!(!app.ui_state.keyboard_shortcuts_open, "the dialog closed");
    assert!(take(&log).asked.is_empty(), "the panel was not asked");
    assert_eq!(app.interaction_state.current_tool, Tool::Wire);

    esc(&mut app);
    assert_eq!(take(&log).taken, [PANEL], "then the panel");
}

#[test]
fn a_host_panel_menu_takes_esc_before_a_shown_extension_panel() {
    // #4135: boots with no other test's saved dock, so History is where the
    // default layout puts it.
    let _scope = crate::test_scope::TestScope::begin();
    let (mut app, log) = app(true);
    open_panel(&mut app);
    let history = crate::panels::PanelKind::History;
    app.document_view
        .dock
        .show_panel_at(PanelPosition::Left, history);
    app.document_view.history.ui.switcher_open = true;
    let _ = app.update(Message::noop());
    assert!(
        app.document_view.dock.is_frontmost(history)
            && app.extensions.shown.panels.contains(&PANEL),
        "fixture: both panels in front"
    );
    esc(&mut app);
    assert!(
        !app.document_view.history.ui.switcher_open,
        "the menu closed"
    );
    assert!(take(&log).asked.is_empty(), "the panel was not asked");

    esc(&mut app);
    assert_eq!(take(&log).taken, [PANEL], "then the panel");
}

/// A second extension whose panel, in the left region, answers every Esc.
struct Other(Shared);

impl Extension for Other {
    fn name(&self) -> &str {
        "other"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let view = Answer {
            owner: points.owner().clone(),
            key: OTHER,
            takes: true,
            log: Arc::clone(&self.0),
        };
        points
            .panels
            .add(OTHER, TITLE, PanelPosition::Left, view)
            .expect("the panel");
    }
}

#[test]
fn of_two_answering_panels_only_the_first_installed_is_routed_once() {
    let (first, second) = (Shared::default(), Shared::default());
    let host = ExtensionHost::install(vec![
        Box::new(Esc {
            takes: true,
            log: Arc::clone(&first),
        }),
        Box::new(Other(Arc::clone(&second))),
    ])
    .expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.first_run_tour_open = false;
    let other = app.extensions().panel(OTHER).expect("registered");
    let _ = app.update(other.open_message());
    open_panel(&mut app);
    assert!(
        app.extensions.shown.panels.contains(&PANEL)
            && app.extensions.shown.panels.contains(&OTHER),
        "fixture: both on screen"
    );
    esc(&mut app);
    let seen = take(&first);
    assert_eq!(seen.asked, [PANEL]);
    assert_eq!(seen.taken, [PANEL], "routed once");
    let seen = take(&second);
    assert!(seen.asked.is_empty() && seen.taken.is_empty(), "{seen:?}");
}
