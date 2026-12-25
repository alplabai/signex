//! The full-window extension surface (#3070), driven through
//! `Signex::update`: entering and leaving puts the workspace back exactly
//! (#3069), Esc leaves, one surface is on screen at a time, and the
//! surface's messages reach its own update hook.

use std::sync::{Arc, Mutex};

use iced::{Element, Task, Widget as _};
use signex_widgets::{button, text};

use crate::app::command::CommandArgs;
use crate::app::command::bridge::core_to_message;
use crate::app::{InputMsg, Message, Signex};
use crate::dock::{DockMessage, PanelPosition};
use crate::extension::points::{FullWindowSurfaceKind, RegisterError};
use crate::extension::{
    Extension, ExtensionHost, ExtensionId, ExtensionMsg, ExtensionPoints, ExtensionView,
    InstallError, ViewContext,
};
use crate::keymap::AppCommandId;
use crate::panels::PanelKind;

pub(super) const FOCUS: &str = "ext.focus.review";
const OTHER: &str = "ext.focus.compare";
const TITLE: signex_i18n::MessageId = signex_i18n::ids::PANELS_KIND_TODO;

#[derive(Debug, Clone, PartialEq)]
struct Pressed;

/// A surface that counts the presses its button sends.
struct Surface {
    owner: ExtensionId,
    key: &'static str,
    presses: Arc<Mutex<u32>>,
}

impl ExtensionView for Surface {
    fn view<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        let press = ExtensionMsg::for_view(self.owner.clone(), self.key, Pressed);
        button(text(signex_i18n::t!(cx.i18n, TITLE)))
            .on_press(press)
            .boxed()
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        if message.payload::<Pressed>().is_some() {
            *self.presses.lock().expect("presses") += 1;
        }
        Task::none()
    }
}

struct Focus {
    presses: Arc<Mutex<u32>>,
}

impl Extension for Focus {
    fn name(&self) -> &str {
        "focus"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        for key in [FOCUS, OTHER] {
            let surface = Surface {
                owner: points.owner().clone(),
                key,
                presses: Arc::clone(&self.presses),
            };
            points
                .full_window
                .add(key, TITLE, surface)
                .expect("the surface");
        }
    }
}

pub(super) fn app_with_focus() -> (Signex, Arc<Mutex<u32>>) {
    let presses = Arc::new(Mutex::new(0));
    let focus = Focus {
        presses: Arc::clone(&presses),
    };
    let host = ExtensionHost::install(vec![Box::new(focus)]).expect("installs");
    let (mut app, _boot) = Signex::new();
    let dock = &mut app.document_view.dock;
    dock.add_panel(PanelPosition::Left, PanelKind::Projects);
    dock.add_panel(PanelPosition::Right, PanelKind::Properties);
    dock.set_preferred_width(PanelPosition::Left, 250.0);
    app.ui_state.first_run_tour_open = false;
    (app.with_extensions(host), presses)
}

/// `app` with `FOCUS` installed, for a fixture built some other way.
pub(super) fn with_focus(app: Signex) -> Signex {
    let focus = Focus {
        presses: Arc::default(),
    };
    let host = ExtensionHost::install(vec![Box::new(focus)]).expect("installs");
    app.with_extensions(host)
}

pub(super) fn surface(app: &Signex, key: &str) -> FullWindowSurfaceKind {
    app.extensions()
        .full_window_surface(key)
        .expect("registered")
}

fn press_escape(app: &mut Signex) {
    let window = app.ui_state.main_window_id;
    let _ = app.update(Message::Input(InputMsg::EscapePressed { window }));
}

/// Change the workspace the way a mode might while it is on screen.
fn change_the_workspace(app: &mut Signex) {
    let dock = &mut app.document_view.dock;
    dock.update(DockMessage::ToggleCollapse(PanelPosition::Left));
    dock.close_panel(PanelKind::Properties);
    dock.add_panel(PanelPosition::Bottom, PanelKind::Messages);
    app.document_view
        .dock
        .set_preferred_width(PanelPosition::Left, 420.0);
    app.ui_state.bottom_height = 60.0;
}

#[test]
fn entering_and_leaving_puts_the_workspace_back_exactly() {
    let (mut app, _) = app_with_focus();
    let kind = surface(&app, FOCUS);
    let before = app.capture_workspace_snapshot();

    let _ = app.update(kind.enter_message());
    assert_eq!(app.full_window_surface(), Some(kind));
    change_the_workspace(&mut app);

    let _ = app.update(FullWindowSurfaceKind::leave_message());
    assert_eq!(app.full_window_surface(), None);
    let after = app.capture_workspace_snapshot();
    assert!(after == before, "{after:?}\n!=\n{before:?}");
}

#[test]
fn escape_leaves_the_surface_and_restores_the_workspace() {
    let (mut app, _) = app_with_focus();
    let before = app.capture_workspace_snapshot();
    let _ = app.update(surface(&app, FOCUS).enter_message());
    change_the_workspace(&mut app);

    press_escape(&mut app);
    assert_eq!(app.full_window_surface(), None);
    assert!(app.capture_workspace_snapshot() == before);
}

#[test]
fn the_leave_command_leaves_the_surface() {
    let (mut app, _) = app_with_focus();
    let before = app.capture_workspace_snapshot();
    let _ = app.update(surface(&app, FOCUS).enter_message());
    change_the_workspace(&mut app);
    let command = AppCommandId::new("leave_full_window_surface").expect("a catalog id");
    let msg = core_to_message(&command, &CommandArgs::none()).expect("bridged");
    let _ = app.update(msg);
    assert_eq!(app.full_window_surface(), None);
    assert!(app.capture_workspace_snapshot() == before);
}

#[test]
fn escape_closes_an_open_dialog_before_it_leaves_the_surface() {
    let (mut app, _) = app_with_focus();
    let _ = app.update(surface(&app, FOCUS).enter_message());
    app.ui_state.keyboard_shortcuts_open = true;
    press_escape(&mut app);
    assert!(!app.ui_state.keyboard_shortcuts_open);
    assert!(
        app.full_window_surface().is_some(),
        "the dialog took the Esc"
    );
    press_escape(&mut app);
    assert_eq!(app.full_window_surface(), None);
}

#[test]
fn only_one_surface_is_on_screen_and_leaving_goes_back_to_before_the_first() {
    let (mut app, _) = app_with_focus();
    let first = surface(&app, FOCUS);
    let second = surface(&app, OTHER);
    let before = app.capture_workspace_snapshot();

    let _ = app.update(first.enter_message());
    change_the_workspace(&mut app);
    let _ = app.update(second.enter_message());
    assert_eq!(
        app.full_window_surface(),
        Some(second),
        "the second replaced the first"
    );

    let _ = app.update(FullWindowSurfaceKind::leave_message());
    assert_eq!(app.full_window_surface(), None, "one leave leaves the mode");
    assert!(app.capture_workspace_snapshot() == before);
}

#[test]
fn leaving_with_no_surface_on_screen_changes_nothing() {
    let (mut app, _) = app_with_focus();
    let before = app.capture_workspace_snapshot();
    let _ = app.update(FullWindowSurfaceKind::leave_message());
    press_escape(&mut app);
    assert!(app.capture_workspace_snapshot() == before);
}

#[test]
fn a_surface_no_installed_extension_adds_is_not_entered() {
    let (mut app, _) = app_with_focus();
    let kind = surface(&app, FOCUS);
    let (mut bare, _boot) = Signex::new();
    let _ = bare.update(kind.enter_message());
    assert_eq!(bare.full_window_surface(), None);
    let _ = app.update(kind.enter_message());
    assert_eq!(app.full_window_surface(), Some(kind));
}

#[test]
fn the_surface_messages_reach_its_update_hook() {
    let (mut app, presses) = app_with_focus();
    let _ = app.update(surface(&app, FOCUS).enter_message());
    let owner = app.extensions().ids().next().expect("installed").clone();
    let _ = app.update(Message::Extension(ExtensionMsg::for_view(
        owner, FOCUS, Pressed,
    )));
    assert_eq!(*presses.lock().expect("presses"), 1);
}

#[test]
fn the_main_window_draws_the_surface_in_place_of_the_documents() {
    let (mut app, _) = app_with_focus();
    assert!(app.view_full_window_surface().is_none());
    let _ = app.update(surface(&app, FOCUS).enter_message());
    assert!(app.view_full_window_surface().is_some());
}

struct Clash;

impl Extension for Clash {
    fn name(&self) -> &str {
        "clash"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let owner = points.owner().clone();
        let view = |key| Surface {
            owner: owner.clone(),
            key,
            presses: Arc::default(),
        };
        let _ = points.panels.add(
            "ext.clash.shared",
            TITLE,
            PanelPosition::Right,
            view("ext.clash.shared"),
        );
        let _ = points
            .full_window
            .add("ext.clash.shared", TITLE, view("ext.clash.shared"));
    }
}

#[test]
fn a_surface_key_a_panel_uses_is_refused() {
    let refused = ExtensionHost::install(vec![Box::new(Clash)]).err();
    assert_eq!(
        refused,
        Some(InstallError::Refused {
            extension: "clash".into(),
            error: RegisterError::Duplicate("ext.clash.shared".into()),
        })
    );
}
