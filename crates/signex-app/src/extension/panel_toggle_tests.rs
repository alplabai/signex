//! #4039: `ExtensionPanelKind::toggle_message` toggles the extension's own
//! panel as a panel shortcut does; the host drops a toggle of another
//! extension's panel.

use std::sync::{Arc, Mutex};

use iced::widget::Space;
use iced::{Element, Task, Widget as _};

use super::task_guard::guard;
use crate::app::{Message, OverlayMsg, Signex, UiMsg};
use crate::dock::PanelPosition;
use crate::extension::points::ExtensionPanelKind;
use crate::extension::{
    Extension, ExtensionHost, ExtensionId, ExtensionMsg, ExtensionPoints, ExtensionView,
    ViewContext,
};
use crate::panels::PanelKind;
use crate::task_driver::TaskDriver;

const OWN: &str = "ext.owner.panel";
const TITLE: signex_i18n::MessageId = signex_i18n::ids::PANELS_KIND_TODO;

/// The payload that makes an extension send its toggle.
#[derive(Debug)]
struct Fired;

struct Blank;

impl ExtensionView for Blank {
    fn view<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        Space::new().boxed()
    }
}

/// The panel the extension toggles when fired; `None` toggles nothing.
type Target = Arc<Mutex<Option<ExtensionPanelKind>>>;

/// An extension that toggles `target` when fired, and adds `OWN` when it is
/// the owner.
struct Toggler {
    name: &'static str,
    target: Target,
}

impl Extension for Toggler {
    fn name(&self) -> &str {
        self.name
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        if self.name == "owner" {
            let kind = points
                .panels
                .add(OWN, TITLE, PanelPosition::Right, Blank)
                .expect("the panel");
            *self.target.lock().expect("target") = Some(kind);
        }
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        let target = *self.target.lock().expect("target");
        match (message.payload::<Fired>(), target) {
            (Some(Fired), Some(kind)) => Task::done(kind.toggle_message()),
            _ => Task::none(),
        }
    }
}

fn id(name: &str) -> ExtensionId {
    ExtensionId::new(name).expect("a valid name")
}

/// The owner and another extension, both aiming at the owner's panel.
fn app() -> Signex {
    let target: Target = Arc::default();
    let host = ExtensionHost::install(vec![
        Box::new(Toggler {
            name: "owner",
            target: Arc::clone(&target),
        }),
        Box::new(Toggler {
            name: "other",
            target: Arc::clone(&target),
        }),
    ])
    .expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.first_run_tour_open = false;
    app
}

/// Fire `name`, then run what its task sends through `update`.
fn fire(app: &mut Signex, name: &str) -> Vec<Message> {
    let task = app.route_extension_message(ExtensionMsg::new(id(name), Fired));
    let sent = TaskDriver::new().outputs(task).expect("the task runs");
    for message in sent.clone() {
        let _ = app.update(message);
    }
    sent
}

fn is_open(app: &Signex) -> bool {
    let kind = app.extensions().panel(OWN).expect("registered");
    app.is_panel_open(PanelKind::Extension(kind))
}

#[test]
fn the_toggle_message_names_the_panel_shortcut() {
    let app = app();
    let kind = app.extensions().panel(OWN).expect("registered");
    assert!(matches!(
        kind.toggle_message(),
        Message::Overlay(OverlayMsg::PanelToggled(PanelKind::Extension(toggled))) if toggled == kind
    ));
}

#[test]
fn an_extension_toggles_its_own_panel_open_and_closed() {
    let mut app = app();
    assert!(!is_open(&app), "fixture: closed");
    fire(&mut app, "owner");
    assert!(is_open(&app), "opened");
    fire(&mut app, "owner");
    assert!(!is_open(&app), "closed again");
}

#[test]
fn the_host_drops_a_toggle_of_another_extensions_panel() {
    let mut app = app();
    let sent = fire(&mut app, "other");
    assert!(
        matches!(sent.as_slice(), [Message::Ui(UiMsg::Noop)]),
        "{sent:?}"
    );
    assert!(!is_open(&app), "not opened");

    fire(&mut app, "owner");
    assert!(is_open(&app), "fixture: open");
    fire(&mut app, "other");
    assert!(is_open(&app), "not closed");

    // The guard alone: the owner's toggle passes, another's does not.
    let kind = app.extensions().panel(OWN).expect("registered");
    let run = |owner: &str| {
        TaskDriver::new()
            .outputs(guard(Task::done(kind.toggle_message()), false, &id(owner)))
            .expect("the task runs")
    };
    assert!(matches!(
        run("owner").as_slice(),
        [Message::Overlay(OverlayMsg::PanelToggled(_))]
    ));
    assert!(matches!(
        run("other").as_slice(),
        [Message::Ui(UiMsg::Noop)]
    ));
}
