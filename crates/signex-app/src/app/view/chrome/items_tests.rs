//! #3072: the title bar's trailing item slot. Empty by default, an item's
//! square sits after the theme toggle and before the window controls at
//! every width, the search never runs under it, and its popover opens below
//! it and closes on a press outside. One extension's items sit in the order
//! it added them (#3892).

use iced::{Element, Size, Widget as _};
use signex_i18n::{MessageId, ids, t};
use signex_types::document_id::DocumentId;
use signex_widgets::text;

use super::graphite::{RIGHT_CLUSTER_W, search_geometry};
use super::items::{ITEM_W, item_right_inset, items_width};
use super::search_field::SearchButton;
use crate::app::command::queries::tests::{SHEET, app_with, path, uid};
use crate::app::{Message, Signex};
use crate::extension::{
    DocumentContent, Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, TitleBarView,
    ViewContext,
};
use crate::layout_probe::{find, lay_out_texts, messages_on_click_at};

/// What the item's square shows.
const FACE: MessageId = ids::PANELS_KIND_TODO;
/// What its popover shows.
const POPOVER: MessageId = ids::PANELS_TODO_EMPTY_TITLE;
/// Its tooltip.
const TIP: MessageId = ids::MENU_BAR_SEARCH_BUTTON;

struct Badge;

impl TitleBarView for Badge {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, POPOVER)).boxed()
    }
}

struct WithBadge;

impl Extension for WithBadge {
    fn name(&self) -> &str {
        "badge"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points
            .title_bar
            .add("ext.badge.status", TIP, Badge)
            .expect("the item");
    }
}

fn app(extensions: ExtensionHost, width: f32) -> (Signex, iced::window::Id) {
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(extensions);
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    app.ui_state.window_size = (width, 900.0);
    (app, main)
}

fn with_badge(width: f32) -> (Signex, iced::window::Id) {
    let host = ExtensionHost::install(vec![Box::new(WithBadge)]).expect("installs");
    app(host, width)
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

#[test]
fn the_slot_is_empty_by_default_and_the_title_bar_unchanged() {
    let (app, main) = app(ExtensionHost::default(), 1440.0);
    assert!(app.extensions.title_bar_items().is_empty());
    assert!(app.title_bar_items_row(iced::Color::WHITE).is_none());
    assert!(app.title_bar_popover_overlay(main).is_none());
    assert_eq!(items_width(0), 0.0);
    // The search slot is the built-in one.
    let field_min = app.search_field_min_w();
    let button = SearchButton::at(app.ui_state.text_scale);
    let built_in = search_geometry(1440.0, 0.0, controls_w(&app), 0.0, field_min, button);
    let menu_w = crate::menu_bar::approx_graphite_menu_bar_width(&app.ui_state.i18n);
    let with_menu = search_geometry(1440.0, 0.0, controls_w(&app), menu_w, field_min, button);
    assert!(app.chrome_search_slot() == built_in || app.chrome_search_slot() == with_menu);
    let texts = lay_out_texts(chrome(&app), Size::new(1440.0, 900.0));
    assert!(!texts.iter().any(|laid_out| laid_out.text == says(FACE)));
}

/// The square sits right of the theme toggle and left of the window
/// controls, inside the strip, at wide and narrow widths.
#[test]
fn an_item_sits_before_the_window_controls_at_every_width() {
    for width in [1920.0_f32, 1280.0, 900.0, 640.0, 480.0] {
        let (app, _) = with_badge(width);
        let texts = lay_out_texts(chrome(&app), Size::new(width, 900.0));
        let face = find(&texts, &says(FACE)).bounds;
        let right = width - item_right_inset(0, 1, controls_w(&app));
        let centre = face.center();
        assert!(
            centre.x > right - ITEM_W && centre.x < right,
            "the item left its square at {width}: {face:?}, square ends at {right}"
        );
        assert!(
            centre.y < crate::menu_bar::MENU_BAR_HEIGHT,
            "the item left the strip at {width}: {face:?}"
        );
    }
}

/// The search field or button never runs under the items, however many
/// there are and however narrow the window.
#[test]
fn the_search_clears_the_items_at_every_width() {
    let controls = 138.0;
    for count in [1_usize, 2, 4] {
        let items_left = |width: f32| width - controls - items_width(count) - RIGHT_CLUSTER_W;
        for width in [700.0_f32, 900.0, 1280.0, 1920.0] {
            // Any field minimum (#4153): the app measures its own.
            let trailing = controls + items_width(count);
            let button = SearchButton::at(crate::styles::TextScale::DEFAULT);
            let slot = search_geometry(width, 0.0, trailing, 440.0, 160.0, button);
            let (x, w) = slot.anchor();
            let end = x + w;
            assert!(
                end <= items_left(width) + 0.01,
                "the search runs under {count} items at {width}: {slot:?}"
            );
        }
    }
}

#[test]
fn a_press_opens_the_popover_below_the_item_and_a_press_outside_closes_it() {
    let width = 1280.0;
    let (mut app, main) = with_badge(width);
    let pressed = app.extensions.title_bar_items()[0].pressed();
    let _ = app.update(pressed);
    assert_eq!(
        app.extensions.open_title_bar_item(),
        Some("ext.badge.status")
    );
    assert!(
        app.extensions.open_title_bar_dismissal().is_some(),
        "Esc has a rung"
    );

    let window = Size::new(width, 900.0);
    let layer = app.title_bar_popover_overlay(main).expect("the popover");
    let texts = lay_out_texts(layer, window);
    let body = find(&texts, &says(POPOVER)).bounds;
    assert!(body.y >= crate::menu_bar::MENU_BAR_HEIGHT, "{body:?}");
    assert!(
        body.x + body.width <= width - item_right_inset(0, 1, controls_w(&app)),
        "the popover passes the item's right edge: {body:?}"
    );

    // A press far from the card closes it.
    let layer = app.title_bar_popover_overlay(main).expect("the popover");
    let sent = messages_on_click_at(layer, window, None, iced::Point::new(20.0, 600.0));
    assert_eq!(sent.len(), 1, "one press, one message");
    for message in sent {
        let _ = app.update(message);
    }
    assert_eq!(app.extensions.open_title_bar_item(), None);
    assert!(app.title_bar_popover_overlay(main).is_none());

    // A second press of the square opens it, a third closes it.
    let pressed = app.extensions.title_bar_items()[0].pressed();
    let _ = app.update(pressed.clone());
    assert!(app.extensions.open_title_bar_item().is_some());
    let _ = app.update(pressed);
    assert_eq!(app.extensions.open_title_bar_item(), None);
}

/// A popover that shows how many wires the open sheet has, read through its
/// view context (#3891).
struct WireBadge;

impl TitleBarView for WireBadge {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        let id = DocumentId::from_uuid(uid(SHEET)).expect("a sheet id");
        let shown = match cx.documents.read(id).map(|read| read.content) {
            Some(DocumentContent::Sheet(sheet)) => format!("{} wires", sheet.wires.len()),
            _ => "nothing read".to_string(),
        };
        text(signex_i18n::UserText::new(shown)).boxed()
    }
}

struct WithWireBadge;

impl Extension for WithWireBadge {
    fn name(&self) -> &str {
        "wires"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points
            .title_bar
            .add("ext.wires.status", TIP, WireBadge)
            .expect("the item");
    }
}

#[test]
fn a_popover_reads_the_open_documents() {
    let host = ExtensionHost::install(vec![Box::new(WithWireBadge)]).expect("installs");
    let mut app = app_with(&[("a.snxsch", SHEET)]).with_extensions(host);
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    app.ui_state.window_size = (1280.0, 900.0);
    let pressed = app.extensions.title_bar_items()[0].pressed();
    let _ = app.update(pressed);
    let wires = app.document_state.engines[&path("a.snxsch")]
        .document()
        .wires
        .len();
    assert!(wires > 0, "the fixture sheet has wires");

    let layer = app.title_bar_popover_overlay(main).expect("the popover");
    let texts = lay_out_texts(layer, Size::new(1280.0, 900.0));
    assert!(
        texts
            .iter()
            .any(|laid| laid.text == format!("{wires} wires")),
        "{texts:?}"
    );
}

/// What the second item's square shows: no other text of the title bar.
const NEXT_FACE: MessageId = ids::PANELS_TODO_EMPTY_TITLE;

/// An item whose square shows its message.
struct Face(MessageId);

impl TitleBarView for Face {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, self.0)).boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, POPOVER)).boxed()
    }
}

struct TwoItems;

impl Extension for TwoItems {
    fn name(&self) -> &str {
        "pair"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points
            .title_bar
            .add("ext.pair.mode", TIP, Face(FACE))
            .expect("the first");
        points
            .title_bar
            .add_next("ext.pair.action", TIP, Face(NEXT_FACE))
            .expect("the next");
    }
}

/// #3892: two items of one extension each sit in their own square, in the
/// order the extension added them, before the window controls.
#[test]
fn two_items_of_one_extension_sit_in_the_order_added() {
    let width = 1280.0;
    let host = ExtensionHost::install(vec![Box::new(TwoItems)]).expect("installs");
    let (app, _) = app(host, width);
    let texts = lay_out_texts(chrome(&app), Size::new(width, 900.0));
    let controls = controls_w(&app);
    for (index, face) in [FACE, NEXT_FACE].into_iter().enumerate() {
        let centre = find(&texts, &says(face)).bounds.center();
        let right = width - item_right_inset(index, 2, controls);
        assert!(
            centre.x > right - ITEM_W && centre.x < right,
            "item {index} left its square: {centre:?}, square ends at {right}"
        );
    }
}
