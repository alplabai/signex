//! #4039: an extension's catalog commands reach both parts of its title bar
//! items through `TitleBarItemInvoked`: the menu opens and closes the
//! popover, a split item's body reaches its `update`, a body of an item that
//! is not split toggles the popover, and a key the extension did not add is
//! dropped.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use iced::{Element, Task, Widget as _};
use signex_commands::catalog::{CommandFlags, CommandMetadata};
use signex_i18n::{MessageId, ids, t};
use signex_widgets::text;

use super::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, TitleBarBodyPressed,
    TitleBarItemInvoked, TitleBarItemPart, TitleBarItemShape, TitleBarView, ViewContext,
};
use crate::app::command::CommandArgs;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

const LABEL: MessageId = ids::MENU_BAR_SEARCH_BUTTON;
const MODE: &str = "ext.keys.mode";
const RUN: &str = "ext.keys.run";

const fn row(id: &'static str) -> CommandMetadata {
    CommandMetadata {
        id,
        category: "keys",
        flags: CommandFlags::GUI_ONLY,
        ..CommandMetadata::DEFAULT
    }
}

static PRESS_RUN: CommandMetadata = row("ext.keys.press_run");
static OPEN_RUN_MENU: CommandMetadata = row("ext.keys.open_run_menu");
static PRESS_MODE: CommandMetadata = row("ext.keys.press_mode");
static PRESS_NOTHING: CommandMetadata = row("ext.keys.press_nothing");

/// An item counting the body presses it receives.
struct Counted(Arc<AtomicUsize>);

impl TitleBarView for Counted {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, LABEL)).boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, LABEL)).boxed()
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        if message.payload::<TitleBarBodyPressed>().is_some() {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
        Task::none()
    }
}

/// A square item and a split one, and a command per press.
struct Keys {
    bodies: Arc<AtomicUsize>,
    /// What reached the extension's own `update`.
    reached: Arc<AtomicUsize>,
}

impl Extension for Keys {
    fn name(&self) -> &str {
        "keys"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let bodies = || Counted(Arc::clone(&self.bodies));
        let added = [
            points.title_bar.add(MODE, LABEL, bodies()),
            points.title_bar.add_next_shaped(
                RUN,
                LABEL,
                TitleBarItemShape::SQUARE.split(),
                bodies(),
            ),
            points
                .commands
                .add(&PRESS_RUN, |_| Ok(TitleBarItemInvoked::body(RUN))),
            points
                .commands
                .add(&OPEN_RUN_MENU, |_| Ok(TitleBarItemInvoked::menu(RUN))),
            points
                .commands
                .add(&PRESS_MODE, |_| Ok(TitleBarItemInvoked::body(MODE))),
            points.commands.add(&PRESS_NOTHING, |_| {
                Ok(TitleBarItemInvoked::menu("ext.keys.nothing"))
            }),
        ];
        assert!(added.iter().all(Result::is_ok), "{added:?}");
    }

    fn update(&mut self, _message: ExtensionMsg) -> Task<Message> {
        self.reached.fetch_add(1, Ordering::SeqCst);
        Task::none()
    }
}

struct Counts {
    bodies: Arc<AtomicUsize>,
    reached: Arc<AtomicUsize>,
}

fn app() -> (Signex, Counts) {
    let counts = Counts {
        bodies: Arc::new(AtomicUsize::new(0)),
        reached: Arc::new(AtomicUsize::new(0)),
    };
    let keys = Keys {
        bodies: Arc::clone(&counts.bodies),
        reached: Arc::clone(&counts.reached),
    };
    let host = ExtensionHost::install(vec![Box::new(keys)]).expect("installs");
    let (app, _boot) = Signex::new();
    (app.with_extensions(host), counts)
}

fn run(app: &mut Signex, command: &str) {
    let id = AppCommandId::new(command).expect("command id");
    let _task = app.dispatch_command(&id, CommandArgs::none(), None);
}

#[test]
fn the_invoked_press_names_its_item_and_part() {
    let body = TitleBarItemInvoked::body(RUN);
    assert_eq!((body.key(), body.part()), (RUN, TitleBarItemPart::Body));
    let menu = TitleBarItemInvoked::menu(RUN);
    assert_eq!((menu.key(), menu.part()), (RUN, TitleBarItemPart::Menu));
}

#[test]
fn a_command_opens_and_closes_a_split_items_menu() {
    let (mut app, counts) = app();
    run(&mut app, "ext.keys.open_run_menu");
    assert_eq!(app.extensions.open_title_bar_item(), Some(RUN));
    run(&mut app, "ext.keys.open_run_menu");
    assert_eq!(app.extensions.open_title_bar_item(), None);
    assert_eq!(counts.bodies.load(Ordering::SeqCst), 0);
    assert_eq!(counts.reached.load(Ordering::SeqCst), 0, "the host acted");
}

#[test]
fn a_command_presses_a_split_items_body_as_the_mouse_does() {
    let (mut app, counts) = app();
    run(&mut app, "ext.keys.press_run");
    assert_eq!(counts.bodies.load(Ordering::SeqCst), 1);
    assert_eq!(app.extensions.open_title_bar_item(), None);

    // The mouse's body press reaches the same `update`.
    let pressed = app.extensions.title_bar_items()[1].body_pressed();
    let _ = app.update(pressed);
    assert_eq!(counts.bodies.load(Ordering::SeqCst), 2);
    assert_eq!(counts.reached.load(Ordering::SeqCst), 0);
}

#[test]
fn a_body_command_on_an_item_that_is_not_split_toggles_its_popover() {
    let (mut app, counts) = app();
    run(&mut app, "ext.keys.press_mode");
    assert_eq!(app.extensions.open_title_bar_item(), Some(MODE));
    run(&mut app, "ext.keys.press_mode");
    assert_eq!(app.extensions.open_title_bar_item(), None);
    assert_eq!(counts.bodies.load(Ordering::SeqCst), 0);
}

#[test]
fn a_command_naming_no_item_of_the_extension_is_dropped() {
    let (mut app, counts) = app();
    run(&mut app, "ext.keys.press_nothing");
    assert_eq!(app.extensions.open_title_bar_item(), None);
    assert_eq!(counts.bodies.load(Ordering::SeqCst), 0);
    assert_eq!(counts.reached.load(Ordering::SeqCst), 0);
}
