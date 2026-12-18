//! #4039: a split item's menu arrow can have a tooltip and name of its own;
//! without one it takes the item's label, and the body always does.

use iced::{Element, Size, Widget as _};
use signex_i18n::{MessageId, ids, t};
use signex_widgets::text;

use super::item_sizes::ARROW_W;
use super::items::ITEM_W;
use crate::app::{Message, Signex};
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, TitleBarItemShape, TitleBarView,
    ViewContext,
};
use crate::layout_probe::Capture;

const NAMED: &str = "ext.arrows.named";
const PLAIN: &str = "ext.arrows.plain";
const FACE: MessageId = ids::PANELS_KIND_ERC;
/// The items' label, and the named arrow's own.
const LABEL: MessageId = ids::MENU_BAR_SEARCH_BUTTON;
const MENU_LABEL: MessageId = ids::PANELS_KIND_FILTER;
const WIDTH: f32 = 1280.0;

struct Face;

impl TitleBarView for Face {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
    }
}

/// A split item whose arrow has its own label, then one whose arrow has
/// none.
struct Arrows;

impl Extension for Arrows {
    fn name(&self) -> &str {
        "arrows"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let split = TitleBarItemShape::SQUARE.split();
        points
            .title_bar
            .add_shaped(NAMED, LABEL, split.with_menu_label(MENU_LABEL), Face)
            .expect("the named");
        points
            .title_bar
            .add_next_shaped(PLAIN, LABEL, split, Face)
            .expect("the plain");
    }
}

fn app() -> Signex {
    let host = ExtensionHost::install(vec![Box::new(Arrows)]).expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.ui_state.window_size = (WIDTH, 900.0);
    app
}

fn says(id: MessageId) -> String {
    signex_i18n::I18n::en_us().message(id, &[]).into_string()
}

/// The tooltip shown with the pointer at `x` in the strip.
fn tooltip_at(app: &Signex, x: f32) -> Vec<String> {
    let chrome = app.view_graphite_window_chrome(None, &app.document_view.panel_ctx.tokens);
    let mut capture = Capture::new(chrome, Size::new(WIDTH, 900.0));
    let y = crate::menu_bar::MENU_BAR_HEIGHT / 2.0;
    let _moved = capture.move_to(iced::Point::new(x, y));
    capture
        .overlay_texts()
        .into_iter()
        .map(|laid| laid.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

#[test]
fn the_menu_label_reads_back_and_defaults_to_the_items_label() {
    let shape = TitleBarItemShape::SQUARE.split();
    assert_eq!(shape.menu_label(), None);
    assert_eq!(
        shape.with_menu_label(MENU_LABEL).menu_label(),
        Some(MENU_LABEL)
    );
    let app = app();
    let items = app.extensions.title_bar_items();
    assert_eq!((items[0].key, items[0].menu_label()), (NAMED, MENU_LABEL));
    assert_eq!((items[1].key, items[1].menu_label()), (PLAIN, LABEL));
}

#[test]
fn the_arrow_shows_its_own_tooltip_and_the_body_the_items() {
    let app = app();
    let sizes = app.title_bar_item_sizes(None);
    let controls = super::buttons::extents_for(&app.window_controls_layout(), false, true).1;
    let (label, menu_label) = (says(LABEL), says(MENU_LABEL));
    for (index, arrow_says) in [(0, &menu_label), (1, &label)] {
        let right = WIDTH - sizes.right_inset(index, controls);
        let left = right - sizes.width(index);
        let on_body = tooltip_at(&app, left + ITEM_W / 2.0);
        assert!(on_body.contains(&label), "item {index} body: {on_body:?}");
        assert!(
            !on_body.contains(&menu_label),
            "item {index} body: {on_body:?}"
        );
        let on_arrow = tooltip_at(&app, right - ARROW_W / 2.0);
        assert!(
            on_arrow.contains(arrow_says),
            "item {index} arrow: {on_arrow:?}"
        );
    }
    // Only the named arrow says the menu label.
    let right = WIDTH - sizes.right_inset(1, controls);
    assert!(!tooltip_at(&app, right - ARROW_W / 2.0).contains(&menu_label));
}
