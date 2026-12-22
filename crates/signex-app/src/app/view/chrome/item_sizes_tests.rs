//! #4039: title bar items sized to their content, and split items. On the
//! common window widths the search field stays a field and both items keep
//! their text; in a narrower window the field shrinks to 330 px before the
//! items drop their text; the items stay inside the strip down to 480 px; a split
//! item's arrow opens the popover and its body reaches the item's `update`.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use iced::{Element, Size, Task, Widget as _};
use signex_i18n::{MessageId, ids, t};
use signex_widgets::text;

use super::graphite::{RIGHT_CLUSTER_W, SEARCH_MAX_W, SEARCH_TEXT_MIN_W, SearchSlot};
use super::item_sizes::{ARROW_W, ItemMeasure, ItemSizes, item_width};
use super::items::ITEM_W;
use super::search_field::SearchButton;
use super::search_frame_tests::stage;
use super::title_bar_order_tests::{NARROWEST, each_menu_layout};
use crate::app::view::{CHROME_SEARCH_LEFT_GAP, CHROME_SEARCH_RIGHT_GAP};
use crate::app::{Message, Signex};
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, TitleBarBodyPressed,
    TitleBarItemShape, TitleBarView, ViewContext,
};
use crate::layout_probe::{find, lay_out_texts, messages_on_click_at};

/// The squares' faces.
const MODE_FACE: MessageId = ids::PANELS_KIND_ERC;
const RUN_FACE: MessageId = ids::PANELS_KIND_DRC;
/// The texts after them.
const MODE_TEXT: MessageId = ids::PANELS_KIND_VARIANTS;
const RUN_TEXT: MessageId = ids::PANELS_KIND_SNIPPETS;
/// The popover and the tooltip.
const POPOVER: MessageId = ids::PANELS_TODO_EMPTY_TITLE;
const TIP: MessageId = ids::MENU_BAR_SEARCH_BUTTON;

const MODE: &str = "ext.shaped.mode";
const RUN: &str = "ext.shaped.run";

/// An item showing `face`, counting the body presses it receives.
struct Counted {
    face: MessageId,
    bodies: Arc<AtomicUsize>,
}

impl TitleBarView for Counted {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, self.face)).boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, POPOVER)).boxed()
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        if message.payload::<TitleBarBodyPressed>().is_some() {
            self.bodies.fetch_add(1, Ordering::SeqCst);
        }
        Task::none()
    }
}

/// A content-sized item, then a content-sized split one.
struct Shaped {
    bodies: Arc<AtomicUsize>,
}

impl Extension for Shaped {
    fn name(&self) -> &str {
        "shaped"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let item = |face| Counted {
            face,
            bodies: Arc::clone(&self.bodies),
        };
        points
            .title_bar
            .add_shaped(
                MODE,
                TIP,
                TitleBarItemShape::SQUARE.with_text(MODE_TEXT),
                item(MODE_FACE),
            )
            .expect("the first");
        points
            .title_bar
            .add_next_shaped(
                RUN,
                TIP,
                TitleBarItemShape::SQUARE.with_text(RUN_TEXT).split(),
                item(RUN_FACE),
            )
            .expect("the next");
    }
}

fn app(width: f32) -> (Signex, Arc<AtomicUsize>) {
    let bodies = Arc::new(AtomicUsize::new(0));
    let shaped = Shaped {
        bodies: Arc::clone(&bodies),
    };
    let host = ExtensionHost::install(vec![Box::new(shaped)]).expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.ui_state.window_size = (width, 900.0);
    (app, bodies)
}

fn says(id: MessageId) -> String {
    signex_i18n::I18n::en_us().message(id, &[]).into_string()
}

fn chrome(app: &Signex) -> Element<'_, Message> {
    app.view_graphite_window_chrome(None, &app.document_view.panel_ctx.tokens)
}

fn controls_w(app: &Signex) -> f32 {
    super::buttons::extents_for(&app.window_controls_layout(), false, true).1
}

/// Left edge of the leftmost item.
fn items_left(app: &Signex, sizes: &ItemSizes) -> f32 {
    app.ui_state.window_size.0 - controls_w(app) - sizes.total() - RIGHT_CLUSTER_W
}

#[test]
fn an_item_is_its_square_plus_its_text_and_a_split_item_adds_its_arrow() {
    let square = TitleBarItemShape::SQUARE;
    assert_eq!(item_width(square, None), ITEM_W);
    assert_eq!(item_width(square.with_text(MODE_TEXT), None), ITEM_W);
    assert!(item_width(square.with_text(MODE_TEXT), Some(40.0)) > ITEM_W + 40.0);
    assert_eq!(item_width(square.split(), None), ITEM_W + ARROW_W);
    // Squares alone are sized as before, whatever the window.
    let squares = [ItemMeasure {
        shape: square,
        text_w: None,
    }; 3];
    let sizes = ItemSizes::fit(&squares, 480.0, 0.0, 138.0, 440.0);
    assert_eq!(sizes.total(), super::items::items_width(3));
    assert_eq!(
        sizes.right_inset(0, 138.0),
        super::items::item_right_inset(0, 3, 138.0)
    );
}

#[test]
fn on_common_widths_the_field_stays_and_both_items_keep_their_text() {
    for width in [1400.0_f32, 1600.0, 1920.0] {
        let (app, _) = app(width);
        let sizes = app.title_bar_item_sizes(None);
        assert!(sizes.with_text(), "the items dropped their text at {width}");
        let slot = app.chrome_search_slot();
        let SearchSlot::Field { x, w } = slot else {
            panic!("expected the field at {width}, got {slot:?}");
        };
        assert_eq!(w, SEARCH_MAX_W, "the field shrank at {width}");
        assert!(
            x + w <= items_left(&app, &sizes) + 0.01,
            "the field runs under the items at {width}: {slot:?}"
        );
        texts_are_drawn_as_sized(&app);
    }
}

/// Laid out in its window, `app` draws both items' texts, each inside its
/// item, where they are sized with their text, and neither where not.
fn texts_are_drawn_as_sized(app: &Signex) {
    let width = app.ui_state.window_size.0;
    let sizes = app.title_bar_item_sizes(None);
    let texts = lay_out_texts(chrome(app), Size::new(width, 900.0));
    for (index, id) in [MODE_TEXT, RUN_TEXT].into_iter().enumerate() {
        if !sizes.with_text() {
            assert!(
                !texts.iter().any(|laid| laid.text == says(id)),
                "item {index} draws the text it dropped at {width}"
            );
            continue;
        }
        let shown = find(&texts, &says(id)).bounds;
        let right = width - sizes.right_inset(index, controls_w(app));
        let left = right - sizes.width(index);
        assert!(
            shown.x >= left && shown.x + shown.width <= right + 0.5,
            "item {index}'s text left its item at {width}: {shown:?}, item {left}..{right}"
        );
    }
}

/// From 1920 px down, one pixel at a time and in each menu layout: beside
/// the field the items keep their text exactly while the room for the field
/// beside the texted items is at least 330 px (#4039; the search's own
/// measured minimum plays no part, #4153), beside the button while the
/// button still clears the menu row; the stages only move forward, and the
/// field (or its button) never runs under the items. On both sides of each
/// width where the text goes or comes back, the bar draws what was sized.
#[test]
fn a_narrow_window_drops_the_item_text_below_330_px_of_room() {
    for app in each_menu_layout(|| app(1920.0).0) {
        text_follows_the_room(app);
    }
}

fn text_follows_the_room(mut app: Signex) {
    let full = ItemSizes::of(&super::title_bar_item_measures(&app), true).total();
    let mut last = 0;
    let mut had_text = true;
    for step in (NARROWEST..=1920).rev() {
        let width = step as f32;
        app.ui_state.window_size = (width, 900.0);
        let (leading, trailing, menu_w) = super::chrome_room(&app, None, true);
        // As `search_geometry` counts it beside the texted items.
        let right_limit = width - (trailing + full + RIGHT_CLUSTER_W + CHROME_SEARCH_RIGHT_GAP);
        let menu_end = leading + menu_w + CHROME_SEARCH_LEFT_GAP;
        let room = right_limit - menu_end;
        let sizes = app.title_bar_item_sizes(None);
        let slot = app.chrome_search_slot();
        // Beside the search button the text stays while the button, left of
        // the texted items, still clears the menu row (#4153).
        let button = SearchButton::at(crate::styles::TextScale::DEFAULT);
        let button_x = right_limit + CHROME_SEARCH_RIGHT_GAP - button.gap - button.w;
        let with_text = match slot {
            SearchSlot::Field { .. } => room >= SEARCH_TEXT_MIN_W,
            SearchSlot::Button { .. } => button_x >= menu_end,
        };
        assert_eq!(
            sizes.with_text(),
            with_text,
            "the item text at {width} px with {room} px of room: {slot:?}"
        );
        let now = stage(&sizes, slot);
        assert!(now >= last, "stage {now} after {last} at {width}: {slot:?}");
        last = now;
        let (x, w) = slot.anchor();
        assert!(
            x + w <= items_left(&app, &sizes) + 0.01,
            "the search runs under the items at {width}: {slot:?}"
        );
        if sizes.with_text() != had_text {
            had_text = sizes.with_text();
            texts_are_drawn_as_sized(&app);
            app.ui_state.window_size = (width + 1.0, 900.0);
            texts_are_drawn_as_sized(&app);
        }
    }
    assert_eq!(last, 3, "no width dropped the text beside the button");
}

#[test]
fn the_items_stay_inside_the_strip_down_to_480() {
    for width in [1920.0_f32, 1280.0, 900.0, 640.0, 480.0] {
        let (app, _) = app(width);
        let sizes = app.title_bar_item_sizes(None);
        let texts = lay_out_texts(chrome(&app), Size::new(width, 900.0));
        for (index, face) in [MODE_FACE, RUN_FACE].into_iter().enumerate() {
            let centre = find(&texts, &says(face)).bounds.center();
            let right = width - sizes.right_inset(index, controls_w(&app));
            let left = right - sizes.width(index);
            assert!(
                centre.x > left && centre.x < right && left >= 0.0,
                "item {index} left its place at {width}: {centre:?}, item {left}..{right}"
            );
            assert!(
                centre.y < crate::menu_bar::MENU_BAR_HEIGHT,
                "item {index} left the strip at {width}: {centre:?}"
            );
        }
    }
}

#[test]
fn the_split_arrow_opens_the_popover_and_the_body_reaches_update() {
    let width = 1600.0;
    let (mut app, bodies) = app(width);
    let window = Size::new(width, 900.0);
    let sizes = app.title_bar_item_sizes(None);
    let right = width - sizes.right_inset(1, controls_w(&app));
    let y = crate::menu_bar::MENU_BAR_HEIGHT / 2.0;

    // The arrow: the last ARROW_W of the item.
    let arrow = iced::Point::new(right - ARROW_W / 2.0, y);
    let sent = messages_on_click_at(chrome(&app), window, None, arrow);
    assert_eq!(sent.len(), 1, "one press, one message");
    for message in sent {
        let _ = app.update(message);
    }
    assert_eq!(app.extensions.open_title_bar_item(), Some(RUN));
    assert_eq!(bodies.load(Ordering::SeqCst), 0);
    let pressed = app.extensions.title_bar_items()[1].pressed();
    let _ = app.update(pressed);
    assert_eq!(app.extensions.open_title_bar_item(), None);

    // The body: just right of its square's left edge.
    let body = iced::Point::new(right - sizes.width(1) + ITEM_W / 2.0, y);
    let sent = messages_on_click_at(chrome(&app), window, None, body);
    assert_eq!(sent.len(), 1, "one press, one message");
    for message in sent {
        let _ = app.update(message);
    }
    assert_eq!(bodies.load(Ordering::SeqCst), 1);
    assert_eq!(app.extensions.open_title_bar_item(), None);

    // The content-sized item that is not split opens its popover on a press
    // anywhere on it.
    let mode_right = width - sizes.right_inset(0, controls_w(&app));
    let on_text = iced::Point::new(mode_right - 4.0, y);
    let sent = messages_on_click_at(chrome(&app), window, None, on_text);
    for message in sent {
        let _ = app.update(message);
    }
    assert_eq!(app.extensions.open_title_bar_item(), Some(MODE));
    assert_eq!(bodies.load(Ordering::SeqCst), 1);
}
