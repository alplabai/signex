//! #4039: a press-only item sized to its content. It has no arrow, a press
//! anywhere on it reaches its `update` as `TitleBarBodyPressed`, as a split
//! item's body press does, and its popover never opens, from the mouse or
//! from a command.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use iced::{Element, Size, Task, Widget as _};
use signex_commands::catalog::{CommandFlags, CommandMetadata};
use signex_i18n::{MessageId, ids, t};
use signex_widgets::text;

use super::item_sizes::{ITEM_TEXT_SIZE, item_width};
use super::items::ITEM_W;
use crate::app::command::CommandArgs;
use crate::app::{Message, Signex};
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, TitleBarBodyPressed,
    TitleBarItemInvoked, TitleBarItemShape, TitleBarView, ViewContext,
};
use crate::keymap::AppCommandId;
use crate::layout_probe::messages_on_click_at;

const SEND: &str = "ext.press.send";
const FACE: MessageId = ids::PANELS_KIND_ERC;
const TEXT: MessageId = ids::PANELS_KIND_VARIANTS;
const POPOVER: MessageId = ids::PANELS_KIND_FILTER;
const TIP: MessageId = ids::MENU_BAR_SEARCH_BUTTON;
const WIDTH: f32 = 1600.0;

const fn row(id: &'static str) -> CommandMetadata {
    CommandMetadata {
        id,
        category: "press",
        flags: CommandFlags::GUI_ONLY,
        ..CommandMetadata::DEFAULT
    }
}

static PRESS_SEND: CommandMetadata = row("ext.press.press_send");
static OPEN_SEND_MENU: CommandMetadata = row("ext.press.open_send_menu");

fn shape() -> TitleBarItemShape {
    TitleBarItemShape::SQUARE.with_text(TEXT).press_only()
}

struct Counted(Arc<AtomicUsize>);

impl TitleBarView for Counted {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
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
}

struct Press(Arc<AtomicUsize>);

impl Extension for Press {
    fn name(&self) -> &str {
        "press"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let added = [
            points
                .title_bar
                .add_shaped(SEND, TIP, shape(), Counted(Arc::clone(&self.0))),
            points
                .commands
                .add(&PRESS_SEND, |_| Ok(TitleBarItemInvoked::body(SEND))),
            points
                .commands
                .add(&OPEN_SEND_MENU, |_| Ok(TitleBarItemInvoked::menu(SEND))),
        ];
        assert!(added.iter().all(Result::is_ok), "{added:?}");
    }
}

fn app() -> (Signex, Arc<AtomicUsize>) {
    let presses = Arc::new(AtomicUsize::new(0));
    let host =
        ExtensionHost::install(vec![Box::new(Press(Arc::clone(&presses)))]).expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.ui_state.window_size = (WIDTH, 900.0);
    (app, presses)
}

fn chrome(app: &Signex) -> Element<'_, Message> {
    app.view_graphite_window_chrome(None, &app.document_view.panel_ctx.tokens)
}

fn controls_w(app: &Signex) -> f32 {
    super::buttons::extents_for(&app.window_controls_layout(), false, true).1
}

fn run(app: &mut Signex, command: &str) {
    let id = AppCommandId::new(command).expect("command id");
    let _task = app.dispatch_command(&id, CommandArgs::none(), None);
}

#[test]
fn the_press_only_shape_reads_back_and_drops_split() {
    let shape = shape();
    assert!(shape.is_press_only() && !shape.is_split());
    assert_eq!(shape.text(), Some(TEXT));
    // The last of the two wins.
    assert!(shape.split().is_split() && !shape.split().is_press_only());
    assert!(
        TitleBarItemShape::SQUARE
            .split()
            .press_only()
            .is_press_only()
    );
    assert!(!TitleBarItemShape::SQUARE.is_press_only());
}

#[test]
fn a_press_only_item_has_no_arrow_and_every_press_reaches_update() {
    let (mut app, presses) = app();
    let sizes = app.title_bar_item_sizes(None);
    assert!(sizes.with_text(), "fixture: the item shows its text");
    let says = signex_i18n::I18n::en_us().message(TEXT, &[]).into_string();
    let font = app.chrome_ui_font();
    let text_w = crate::dock::measure::text_width_in(&says, ITEM_TEXT_SIZE, font).ceil();
    assert_eq!(
        sizes.width(0),
        item_width(TitleBarItemShape::SQUARE.with_text(TEXT), Some(text_w)),
        "sized as content, no arrow"
    );

    let window = Size::new(WIDTH, 900.0);
    let right = WIDTH - sizes.right_inset(0, controls_w(&app));
    let left = right - sizes.width(0);
    let y = crate::menu_bar::MENU_BAR_HEIGHT / 2.0;
    // On the control's square, then on the text, then at the right end,
    // where a split item's arrow would be.
    let spots = [left + ITEM_W / 2.0, left + ITEM_W + 4.0, right - 4.0];
    for (count, x) in spots.into_iter().enumerate() {
        let sent = messages_on_click_at(chrome(&app), window, None, iced::Point::new(x, y));
        assert_eq!(sent.len(), 1, "one press, one message at {x}");
        for message in sent {
            let _ = app.update(message);
        }
        assert_eq!(presses.load(Ordering::SeqCst), count + 1, "at {x}");
        assert_eq!(app.extensions.open_title_bar_item(), None, "no popover");
    }
}

/// In a window narrow enough that the item drops its text, the item is its
/// square, and a press on the square still reaches `update` and opens no
/// popover.
#[test]
fn a_press_only_item_collapsed_to_its_square_still_reaches_update() {
    let (mut app, presses) = app();
    let width = (48..=160)
        .rev()
        .map(|step| step as f32 * 10.0)
        .find(|&width| {
            app.ui_state.window_size = (width, 900.0);
            !app.title_bar_item_sizes(None).with_text()
        })
        .expect("some width collapses the item to its square");
    app.ui_state.window_size = (width, 900.0);
    let sizes = app.title_bar_item_sizes(None);
    assert_eq!(sizes.width(0), ITEM_W, "collapsed to its square at {width}");

    let right = width - sizes.right_inset(0, controls_w(&app));
    let x = right - ITEM_W / 2.0;
    let y = crate::menu_bar::MENU_BAR_HEIGHT / 2.0;
    let window = Size::new(width, 900.0);
    let sent = messages_on_click_at(chrome(&app), window, None, iced::Point::new(x, y));
    assert_eq!(sent.len(), 1, "one press, one message at {width}");
    for message in sent {
        let _ = app.update(message);
    }
    assert_eq!(
        presses.load(Ordering::SeqCst),
        1,
        "the press reached update"
    );
    assert_eq!(app.extensions.open_title_bar_item(), None, "no popover");
}

#[test]
fn a_command_presses_a_press_only_item_and_opens_no_popover() {
    let (mut app, presses) = app();
    run(&mut app, "ext.press.press_send");
    assert_eq!(presses.load(Ordering::SeqCst), 1);
    run(&mut app, "ext.press.open_send_menu");
    assert_eq!(app.extensions.open_title_bar_item(), None);
    assert_eq!(presses.load(Ordering::SeqCst), 1);
}
