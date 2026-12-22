//! A title bar item may carry its own control width, and every hook of the
//! item reads whether its popover is open (`ViewContext::item_open`), so a
//! control can draw its own open look. An item added without a control
//! width is sized exactly as before, and every other view reads it closed.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::{Element, Size, Widget as _};
use signex_i18n::{MessageId, ids, t};
use signex_widgets::text;

use super::item_sizes::{ARROW_W, TEXT_PAD_R, control_w, item_width, square_h};
use super::items::ITEM_W;
use crate::app::{Message, Signex};
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, TitleBarItemShape, TitleBarView,
    ViewContext,
};
use crate::layout_probe::messages_on_click_at;
use crate::styles::ChromeMetrics;

const PLAIN: &str = "ext.ring.plain";
const SIDED: &str = "ext.ring.sided";
const FACE: MessageId = ids::PANELS_KIND_ERC;
const TIP: MessageId = ids::MENU_BAR_SEARCH_BUTTON;
const TEXT: MessageId = ids::PANELS_KIND_VARIANTS;
/// A control width wider than the default 28 px, so a press past a
/// default square's edge tells the two apart; within the 38 px bar.
const SIDE: u16 = 34;
const WIDTH: f32 = 1280.0;

/// What an item's control and popover last read as `item_open`.
#[derive(Default)]
struct Seen {
    control: AtomicBool,
    popover: AtomicBool,
}

struct Ring(Arc<Seen>);

impl TitleBarView for Ring {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        self.0.control.store(cx.item_open, Ordering::SeqCst);
        text(t!(cx.i18n, FACE))
            .size(crate::styles::TypeScale::DEFAULT.badge)
            .boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        self.0.popover.store(cx.item_open, Ordering::SeqCst);
        text(t!(cx.i18n, FACE)).boxed()
    }
}

struct RingItems {
    plain: Arc<Seen>,
    sided: Arc<Seen>,
}

impl Extension for RingItems {
    fn name(&self) -> &str {
        "ring"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points
            .title_bar
            .add(PLAIN, TIP, Ring(Arc::clone(&self.plain)))
            .expect("the plain square");
        points
            .title_bar
            .add_next_shaped(
                SIDED,
                TIP,
                TitleBarItemShape::SQUARE.with_control_width(SIDE),
                Ring(Arc::clone(&self.sided)),
            )
            .expect("the sided square");
    }
}

fn app() -> (Signex, Arc<Seen>, Arc<Seen>) {
    let plain = Arc::new(Seen::default());
    let sided = Arc::new(Seen::default());
    let host = ExtensionHost::install(vec![Box::new(RingItems {
        plain: Arc::clone(&plain),
        sided: Arc::clone(&sided),
    })])
    .expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.ui_state.window_size = (WIDTH, 900.0);
    (app, plain, sided)
}

fn chrome(app: &Signex) -> Element<'_, Message> {
    app.view_graphite_window_chrome(None, &app.document_view.panel_ctx.tokens)
}

fn controls_w(app: &Signex) -> f32 {
    super::buttons::extents_for(&app.window_controls_layout(), false, true).1
}

/// The press of the item `key`'s square.
fn press(app: &Signex, key: &str) -> Message {
    app.extensions
        .visible_title_bar_items()
        .into_iter()
        .find(|item| item.key == key)
        .expect("the item")
        .pressed()
}

#[test]
fn an_item_without_a_control_width_is_sized_as_before() {
    let square = TitleBarItemShape::SQUARE;
    assert_eq!(square.control_width(), None);
    assert!(!square.is_round(), "a default item is not round");
    assert_eq!(control_w(square), ITEM_W);
    assert_eq!(square_h(square), ChromeMetrics::DEFAULT.field);
    assert_eq!(item_width(square, None), ITEM_W);
    // #4171: 8 to the icon, the 14 px icon, 5 to the text, 8 after it.
    assert_eq!(item_width(square.with_text(TEXT), Some(40.0)), 40.0 + 35.0);
    assert_eq!(item_width(square.split(), None), ITEM_W + ARROW_W);
    let (app, _, _) = app();
    assert_eq!(app.title_bar_item_sizes(None).width(0), ITEM_W);
}

#[test]
fn an_item_added_with_a_control_width_is_that_wide_in_every_shape() {
    let sided = TitleBarItemShape::SQUARE.with_control_width(SIDE);
    let side = f32::from(SIDE);
    assert_eq!(sided.control_width(), Some(SIDE));
    assert_eq!(control_w(sided), side);
    assert_eq!(square_h(sided), side, "a bare control is as high as wide");
    assert_eq!(item_width(sided, None), side);
    // #4171: the control's cell gives up 1 px beside a text, as the
    // default square's does (28 to 27).
    assert_eq!(
        item_width(sided.with_text(TEXT), Some(40.0)),
        side - 1.0 + 40.0 + TEXT_PAD_R
    );
    assert_eq!(item_width(sided.split(), None), side + ARROW_W);
    let (app, _, _) = app();
    let sizes = app.title_bar_item_sizes(None);
    assert_eq!(sizes.width(0), ITEM_W, "the plain item keeps its square");
    assert_eq!(sizes.width(1), side);
}

/// Out-of-range widths clamp: 0 and anything below the minimum to the
/// minimum, anything past the bar's room to the maximum, which a 2 px ring
/// above and below still fits in the title bar.
#[test]
fn a_control_width_is_clamped_to_its_limits() {
    let min = TitleBarItemShape::MIN_CONTROL_WIDTH;
    let max = TitleBarItemShape::MAX_CONTROL_WIDTH;
    let width = |w| {
        TitleBarItemShape::SQUARE
            .with_control_width(w)
            .control_width()
    };
    assert_eq!(width(0), Some(min));
    assert_eq!(width(min - 1), Some(min));
    assert_eq!(width(min), Some(min));
    assert_eq!(width(28), Some(28));
    assert_eq!(width(max), Some(max));
    assert_eq!(width(max + 1), Some(max));
    assert_eq!(width(38), Some(max), "the bar's own height");
    assert_eq!(width(u16::MAX), Some(max));
    assert!(f32::from(max) + 4.0 <= ChromeMetrics::DEFAULT.menu);
    assert!(f32::from(max) + 4.0 <= crate::menu_bar::MENU_BAR_HEIGHT);
}

/// The sided square takes a press across its whole width, past where a
/// default square would end.
#[test]
fn a_sided_item_takes_a_press_across_its_width() {
    let (mut app, _, _) = app();
    let sizes = app.title_bar_item_sizes(None);
    let right = WIDTH - sizes.right_inset(1, controls_w(&app));
    let x = right - f32::from(SIDE) + 3.0;
    assert!(right - x > ITEM_W, "fixture: outside a default square");
    let y = crate::menu_bar::MENU_BAR_HEIGHT / 2.0;
    let window = Size::new(WIDTH, 900.0);
    let sent = messages_on_click_at(chrome(&app), window, None, iced::Point::new(x, y));
    assert_eq!(sent.len(), 1, "one press at {x}");
    for message in sent {
        let _ = app.update(message);
    }
    assert_eq!(app.extensions.open_title_bar_item(), Some(SIDED));
}

#[test]
fn the_control_and_popover_read_whether_the_item_is_open() {
    let (mut app, plain, sided) = app();
    let _ = chrome(&app);
    assert!(!plain.control.load(Ordering::SeqCst), "closed by default");
    assert!(!sided.control.load(Ordering::SeqCst), "closed by default");

    let message = press(&app, SIDED);
    let _ = app.update(message);
    assert_eq!(app.extensions.open_title_bar_item(), Some(SIDED));
    let _ = chrome(&app);
    assert!(
        sided.control.load(Ordering::SeqCst),
        "the open item reads open"
    );
    assert!(
        !plain.control.load(Ordering::SeqCst),
        "the other stays closed"
    );
    let window = app.ui_state.main_window_id.expect("main window");
    assert!(app.title_bar_popover_overlay(window).is_some());
    assert!(
        sided.popover.load(Ordering::SeqCst),
        "its popover reads open"
    );

    let message = press(&app, SIDED);
    let _ = app.update(message);
    let _ = chrome(&app);
    assert!(!sided.control.load(Ordering::SeqCst), "closed again");
}

#[test]
fn a_view_outside_the_title_bar_reads_no_item_open() {
    let (app, _, _) = app();
    let cx = ViewContext::new(
        &app.document_view.panel_ctx.tokens,
        app.ui_state.i18n.as_ref(),
        app.extensions.agent_connections(),
    );
    assert!(!cx.item_open);
}
