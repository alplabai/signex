//! #4039: an item shaped `with_min_text` is as wide as the wider of the
//! text it shows and its minimum text, so a text that changes does not move
//! its neighbours; dropped back to its square in a narrow window it is the
//! square, and the width budget still drops the text before the search
//! field shrinks under 330 px.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::Element;
use iced::Widget as _;
use signex_i18n::{Localized, MessageId, ids, t};
use signex_widgets::text;

use super::graphite::{SEARCH_TEXT_MIN_W, SearchSlot};
use super::item_sizes::{ITEM_TEXT_SIZE, item_width};
use super::items::ITEM_W;
use super::search_frame_tests::stage;
use super::title_bar_order_tests::{NARROWEST, each_menu_layout};
use crate::app::Signex;
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, TitleBarItemShape, TitleBarView,
    ViewContext,
};

const FACE: MessageId = ids::PANELS_KIND_ERC;
/// The text the item was added with, and the longer one its view swaps in.
const SHORT: MessageId = ids::PANELS_KIND_ERC;
const LONG: MessageId = ids::PANELS_KIND_VARIANTS;
const TIP: MessageId = ids::MENU_BAR_SEARCH_BUTTON;
const WIDTH: f32 = 1600.0;

fn shape() -> TitleBarItemShape {
    TitleBarItemShape::SQUARE
        .with_text(SHORT)
        .with_min_text(LONG)
}

/// An item that shows `LONG` while `long` holds, else the added text.
struct Swapping(Arc<AtomicBool>);

impl TitleBarView for Swapping {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
    }

    fn text(&self, cx: ViewContext<'_>) -> Option<Localized> {
        self.0.load(Ordering::SeqCst).then(|| t!(cx.i18n, LONG))
    }
}

struct Square;

impl TitleBarView for Square {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
    }
}

/// The swapping item in its shape, then a square neighbour.
struct MinText(Arc<AtomicBool>, TitleBarItemShape);

impl Extension for MinText {
    fn name(&self) -> &str {
        "mintext"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let added = [
            points.title_bar.add_shaped(
                "ext.mintext.mode",
                TIP,
                self.1,
                Swapping(Arc::clone(&self.0)),
            ),
            points.title_bar.add_next("ext.mintext.next", TIP, Square),
        ];
        assert!(added.iter().all(Result::is_ok), "{added:?}");
    }
}

fn app() -> (Signex, Arc<AtomicBool>) {
    app_with(shape())
}

fn app_with(shape: TitleBarItemShape) -> (Signex, Arc<AtomicBool>) {
    let long = Arc::new(AtomicBool::new(false));
    let host = ExtensionHost::install(vec![Box::new(MinText(Arc::clone(&long), shape))])
        .expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.ui_state.window_size = (WIDTH, 900.0);
    (app, long)
}

fn text_w(app: &Signex, id: MessageId) -> f32 {
    let says = signex_i18n::I18n::en_us().message(id, &[]).into_string();
    crate::dock::measure::text_width_in(&says, ITEM_TEXT_SIZE, app.chrome_ui_font()).ceil()
}

fn controls_w(app: &Signex) -> f32 {
    super::buttons::extents_for(&app.window_controls_layout(), false, true).1
}

#[test]
fn an_item_whose_text_changes_keeps_its_width_and_its_neighbours_stay() {
    let (app, long) = app();
    let (short_w, long_w) = (text_w(&app, SHORT), text_w(&app, LONG));
    assert!(long_w > short_w, "fixture: {long_w} > {short_w}");

    let before = app.title_bar_item_sizes(None);
    assert!(before.with_text(), "fixture: the item shows its text");
    assert_eq!(
        before.width(0),
        item_width(shape(), Some(long_w)),
        "the short text is sized as the minimum"
    );
    long.store(true, Ordering::SeqCst);
    let after = app.title_bar_item_sizes(None);
    assert!(after.with_text());
    assert_eq!(after.width(0), before.width(0), "the item kept its width");
    assert_eq!(after.total(), before.total(), "the items kept their room");
    let controls = controls_w(&app);
    for index in 0..2 {
        assert_eq!(
            after.right_inset(index, controls),
            before.right_inset(index, controls),
            "item {index} stayed"
        );
    }
}

/// From 1920 px down, one pixel at a time and in each menu layout: the item
/// keeps its text only while the search field keeps at least 330 px or the
/// search is its button (#4153), without its text it is its square, and the
/// stages only move forward. The text itself may come back once, beside the
/// button, where the field shrank under 330 px first.
#[test]
fn the_collapsed_square_is_unaffected_and_the_budget_holds() {
    for app in each_menu_layout(|| app().0) {
        budget_holds(app);
    }
}

fn budget_holds(mut app: Signex) {
    let mut last = 0;
    for step in (NARROWEST..=1920).rev() {
        let width = step as f32;
        app.ui_state.window_size = (width, 900.0);
        let sizes = app.title_bar_item_sizes(None);
        let slot = app.chrome_search_slot();
        let now = stage(&sizes, slot);
        assert!(now >= last, "stage {now} after {last} at {width}: {slot:?}");
        last = now;
        if sizes.with_text() {
            // Beside the search button the text may stay (#4153).
            assert!(
                matches!(slot, SearchSlot::Field { w, .. } if w >= SEARCH_TEXT_MIN_W)
                    || matches!(slot, SearchSlot::Button { .. }),
                "the field shrank while the item kept its text at {width}: {slot:?}"
            );
        } else {
            assert_eq!(sizes.width(0), ITEM_W, "the square at {width}");
            assert_eq!(sizes.width(1), ITEM_W, "the neighbour at {width}");
        }
    }
    assert_eq!(last, 3, "no width left the button beside the bare square");
}

/// The widest window, to the pixel, at which the item has dropped its text.
/// Scanned from the wide end, not bisected: the text the item drops for the
/// field can come back beside the button on a narrower window (#4153).
fn collapse_width(app: &mut Signex) -> u32 {
    let mut dropped = |width: u32| {
        app.ui_state.window_size = (width as f32, 900.0);
        !app.title_bar_item_sizes(None).with_text()
    };
    assert!(!dropped(1920), "fixture: 1920 px keeps the text");
    (NARROWEST..1920)
        .rev()
        .find(|&width| dropped(width))
        .expect("a window narrow enough to drop the text")
}

/// The budget counts the minimum text: showing the short text, the item
/// drops it at a wider window than the same item without a minimum text,
/// wider by as much as the minimum text is longer.
#[test]
fn the_minimum_text_moves_the_collapse_to_a_wider_window() {
    let with_min = each_menu_layout(|| app().0);
    let without = each_menu_layout(|| app_with(TitleBarItemShape::SQUARE.with_text(SHORT)).0);
    for (mut with_min, mut without) in with_min.into_iter().zip(without) {
        let longer = text_w(&with_min, LONG) - text_w(&with_min, SHORT);
        let (min_w, plain_w) = (collapse_width(&mut with_min), collapse_width(&mut without));
        assert!(
            min_w > plain_w,
            "with the minimum text it collapses below {min_w} px, without below {plain_w} px"
        );
        assert_eq!((min_w - plain_w) as f32, longer, "{min_w} px, {plain_w} px");
    }
}
