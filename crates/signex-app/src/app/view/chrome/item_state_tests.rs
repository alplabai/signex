//! #4039: a title bar item's text and visibility follow its view context.
//! The text drawn and the width the budget gives are the view's current
//! text; a hidden item takes no width, draws nothing, its popover closes and
//! no press reaches it, from the mouse or from a command.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use iced::widget::Space;
use iced::{Element, Size, Task, Widget as _};
use signex_commands::catalog::{CommandFlags, CommandMetadata};
use signex_i18n::{Localized, MessageId, ids, t};
use signex_widgets::text;

use super::item_sizes::{ITEM_TEXT_SIZE, item_width};
use super::items::ITEM_GAP;
use crate::app::command::CommandArgs;
use crate::app::{Message, Signex};
use crate::dock::PanelPosition;
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, ExtensionView, TitleBarBodyPressed,
    TitleBarItemInvoked, TitleBarItemShape, TitleBarView, ViewContext,
};
use crate::keymap::AppCommandId;
use crate::layout_probe::lay_out_texts;

const PANEL: &str = "ext.state.panel";
const MODE: &str = "ext.state.mode";
const RUN: &str = "ext.state.run";

const PANEL_TITLE: MessageId = ids::PANELS_KIND_HISTORY;
const MODE_FACE: MessageId = ids::PANELS_KIND_ERC;
const RUN_FACE: MessageId = ids::PANELS_KIND_DRC;
/// The text the mode item was added with, and the one its view gives while
/// the panel is shown.
const ADDED_TEXT: MessageId = ids::PANELS_KIND_VARIANTS;
const PANEL_TEXT: MessageId = ids::PANELS_TODO_EMPTY_TITLE;
const POPOVER: MessageId = ids::PANELS_KIND_FILTER;
const TIP: MessageId = ids::MENU_BAR_SEARCH_BUTTON;

const fn row(id: &'static str) -> CommandMetadata {
    CommandMetadata {
        id,
        category: "state",
        flags: CommandFlags::GUI_ONLY,
        ..CommandMetadata::DEFAULT
    }
}

static PRESS_RUN: CommandMetadata = row("ext.state.press_run");
static OPEN_RUN_MENU: CommandMetadata = row("ext.state.open_run_menu");

struct Blank;

impl ExtensionView for Blank {
    fn view<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        Space::new().boxed()
    }
}

/// The mode item: its text says whether the panel is shown.
struct Mode;

impl TitleBarView for Mode {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, MODE_FACE)).boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, POPOVER)).boxed()
    }

    fn text(&self, cx: ViewContext<'_>) -> Option<Localized> {
        cx.panel_shown(PANEL).then(|| t!(cx.i18n, PANEL_TEXT))
    }
}

/// The run item: hidden while the panel is shown, counting its body
/// presses.
struct Run(Arc<AtomicUsize>);

impl TitleBarView for Run {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, RUN_FACE)).boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, POPOVER)).boxed()
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        if message.payload::<TitleBarBodyPressed>().is_some() {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
        Task::none()
    }

    fn is_hidden(&self, cx: ViewContext<'_>) -> bool {
        cx.panel_shown(PANEL)
    }
}

struct State(Arc<AtomicUsize>);

impl Extension for State {
    fn name(&self) -> &str {
        "state"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points
            .panels
            .add(PANEL, PANEL_TITLE, PanelPosition::Right, Blank)
            .expect("the panel");
        let added = [
            points.title_bar.add_shaped(
                MODE,
                TIP,
                TitleBarItemShape::SQUARE.with_text(ADDED_TEXT),
                Mode,
            ),
            points.title_bar.add_next_shaped(
                RUN,
                TIP,
                TitleBarItemShape::SQUARE.split(),
                Run(Arc::clone(&self.0)),
            ),
            points
                .commands
                .add(&PRESS_RUN, |_| Ok(TitleBarItemInvoked::body(RUN))),
            points
                .commands
                .add(&OPEN_RUN_MENU, |_| Ok(TitleBarItemInvoked::menu(RUN))),
        ];
        assert!(added.iter().all(Result::is_ok), "{added:?}");
    }
}

const WIDTH: f32 = 1920.0;

fn app() -> (Signex, Arc<AtomicUsize>) {
    let bodies = Arc::new(AtomicUsize::new(0));
    let host =
        ExtensionHost::install(vec![Box::new(State(Arc::clone(&bodies)))]).expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.first_run_tour_open = false;
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.ui_state.window_size = (WIDTH, 900.0);
    let _ = app.update(Message::noop());
    (app, bodies)
}

fn says(id: MessageId) -> String {
    signex_i18n::I18n::en_us().message(id, &[]).into_string()
}

fn texts(app: &Signex) -> Vec<String> {
    let chrome = app.view_graphite_window_chrome(None, &app.document_view.panel_ctx.tokens);
    lay_out_texts(chrome, Size::new(WIDTH, 900.0))
        .into_iter()
        .map(|laid| laid.text)
        .collect()
}

fn panel_message(app: &Signex, open: bool) -> Message {
    let kind = app.extensions().panel(PANEL).expect("registered");
    if open {
        kind.open_message()
    } else {
        kind.close_message()
    }
}

fn show_panel(app: &mut Signex, open: bool) {
    let message = panel_message(app, open);
    let _ = app.update(message);
}

fn run(app: &mut Signex, command: &str) {
    let id = AppCommandId::new(command).expect("command id");
    let _task = app.dispatch_command(&id, CommandArgs::none(), None);
}

/// The width of the mode item showing `id`.
fn mode_width(app: &Signex, id: MessageId) -> f32 {
    let font = app.chrome_ui_font();
    let text_w = crate::dock::measure::text_width_in(&says(id), ITEM_TEXT_SIZE, font).ceil();
    item_width(
        TitleBarItemShape::SQUARE.with_text(ADDED_TEXT),
        Some(text_w),
    )
}

#[test]
fn the_text_drawn_and_measured_follows_the_view_context() {
    let (mut app, _) = app();
    let sizes = app.title_bar_item_sizes(None);
    assert!(sizes.with_text(), "fixture: the items show their text");
    assert_eq!(
        sizes.width(0),
        mode_width(&app, ADDED_TEXT),
        "the added text"
    );
    let shown = texts(&app);
    assert!(shown.contains(&says(ADDED_TEXT)), "{shown:?}");
    assert!(!shown.contains(&says(PANEL_TEXT)), "{shown:?}");

    show_panel(&mut app, true);
    let sizes = app.title_bar_item_sizes(None);
    assert!(sizes.with_text(), "the items keep their text");
    assert_eq!(
        sizes.width(0),
        mode_width(&app, PANEL_TEXT),
        "measured anew"
    );
    assert_ne!(mode_width(&app, PANEL_TEXT), mode_width(&app, ADDED_TEXT));
    let shown = texts(&app);
    assert!(shown.contains(&says(PANEL_TEXT)), "{shown:?}");
    assert!(!shown.contains(&says(ADDED_TEXT)), "{shown:?}");

    show_panel(&mut app, false);
    let shown = texts(&app);
    assert!(shown.contains(&says(ADDED_TEXT)), "back: {shown:?}");
}

#[test]
fn a_hidden_item_takes_no_width_and_gets_no_press() {
    let (mut app, bodies) = app();
    let both = app.title_bar_item_sizes(None);
    assert_eq!(app.extensions.visible_title_bar_items().len(), 2);
    assert!(texts(&app).contains(&says(RUN_FACE)));
    // Its popover is open when it hides.
    let pressed = app.extensions.title_bar_items()[1].pressed();
    let _ = app.update(pressed);
    assert_eq!(app.extensions.open_title_bar_item(), Some(RUN));

    show_panel(&mut app, true);
    assert_eq!(
        app.extensions.open_title_bar_item(),
        None,
        "the popover closed"
    );
    let visible: Vec<_> = (app.extensions.visible_title_bar_items().iter())
        .map(|item| item.key)
        .collect();
    assert_eq!(visible, [MODE]);
    let one = app.title_bar_item_sizes(None);
    assert_eq!(one.total(), one.width(0) + ITEM_GAP, "no width for it");
    assert!(one.total() < both.total());
    assert!(!texts(&app).contains(&says(RUN_FACE)), "it draws nothing");

    // No press reaches it: not the square's, the body's, nor a command's.
    let item = app.extensions.title_bar_items()[1];
    let (pressed, body) = (item.pressed(), item.body_pressed());
    let _ = app.update(pressed);
    let _ = app.update(body);
    run(&mut app, "ext.state.press_run");
    run(&mut app, "ext.state.open_run_menu");
    assert_eq!(app.extensions.open_title_bar_item(), None);
    assert_eq!(bodies.load(Ordering::SeqCst), 0);

    // Shown again, the same presses reach it.
    show_panel(&mut app, false);
    assert_eq!(app.extensions.visible_title_bar_items().len(), 2);
    run(&mut app, "ext.state.press_run");
    assert_eq!(bodies.load(Ordering::SeqCst), 1);
    run(&mut app, "ext.state.open_run_menu");
    assert_eq!(app.extensions.open_title_bar_item(), Some(RUN));
}
