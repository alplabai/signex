//! A title bar item's popover card pads its content as before, unless the
//! item was added without popover padding: then the content sits against
//! the card's edge and the card clips it to its bounds.

use iced::{Element, Padding, Widget as _};
use signex_i18n::{MessageId, ids, t};
use signex_widgets::text;

use super::SP;
use super::items::popover_frame;
use crate::app::Signex;
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, TitleBarItemShape, TitleBarView,
    ViewContext,
};
use crate::layout_probe::{lay_out_frames, lay_out_texts, smallest_frame_holding};

const PADDED: &str = "ext.pop.padded";
const BARE: &str = "ext.pop.bare";
const FACE: MessageId = ids::PANELS_KIND_ERC;
const TIP: MessageId = ids::MENU_BAR_SEARCH_BUTTON;

struct Face;

impl TitleBarView for Face {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE))
            .size(crate::styles::TypeScale::DEFAULT.badge)
            .boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
    }
}

struct Pops;

impl Extension for Pops {
    fn name(&self) -> &str {
        "pop"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points.title_bar.add(PADDED, TIP, Face).expect("the padded");
        points
            .title_bar
            .add_next_shaped(
                BARE,
                TIP,
                TitleBarItemShape::SQUARE.without_popover_padding(),
                Face,
            )
            .expect("the bare");
    }
}

fn open(app: &mut Signex, key: &str) {
    let message = app
        .extensions
        .visible_title_bar_items()
        .into_iter()
        .find(|item| item.key == key)
        .expect("the item")
        .pressed();
    let _ = app.update(message);
    assert_eq!(app.extensions.open_title_bar_item(), Some(key));
}

#[test]
fn a_popover_is_padded_and_unclipped_by_default() {
    let square = TitleBarItemShape::SQUARE;
    assert!(square.has_popover_padding());
    assert_eq!(popover_frame(square), (Padding::from(SP.m), false));
    let split = square.split().with_text(FACE);
    assert_eq!(popover_frame(split), (Padding::from(SP.m), false));
}

#[test]
fn a_popover_without_padding_is_bare_and_clipped() {
    let bare = TitleBarItemShape::SQUARE.without_popover_padding();
    assert!(!bare.has_popover_padding());
    assert_eq!(popover_frame(bare), (Padding::ZERO, true));
}

/// How far the popover's content sits from its card's left and top edges,
/// laid out headless: the card is the smallest frame that holds the text.
fn content_inset(key: &str) -> (f32, f32) {
    let host = ExtensionHost::install(vec![Box::new(Pops)]).expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    let window = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(window);
    app.ui_state.window_size = (1280.0, 900.0);
    open(&mut app, key);
    let size = iced::Size::new(1280.0, 900.0);
    let overlay = || app.title_bar_popover_overlay(window).expect("the popover");
    let texts = lay_out_texts(overlay(), size);
    assert_eq!(texts.len(), 1, "the popover's one text");
    let text = texts[0].bounds;
    // A bare card hugs its text exactly, so not `frame_around`.
    let card = smallest_frame_holding(&lay_out_frames(overlay(), size), text);
    (text.x - card.x, text.y - card.y)
}

/// The overlay builds its card from `popover_frame`: the padded popover's
/// content sits `SP.m` from the card's edge, the bare one's against it.
#[test]
fn the_popover_overlay_pads_its_content_by_its_frame() {
    let near = |got: (f32, f32), want: f32| {
        assert!(
            (got.0 - want).abs() < 1e-3 && (got.1 - want).abs() < 1e-3,
            "{got:?} != {want}"
        );
    };
    near(content_inset(PADDED), SP.m);
    near(content_inset(BARE), 0.0);
}

#[test]
fn both_popovers_draw() {
    let host = ExtensionHost::install(vec![Box::new(Pops)]).expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    let window = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(window);
    app.ui_state.window_size = (1280.0, 900.0);
    for key in [PADDED, BARE] {
        open(&mut app, key);
        assert!(app.title_bar_popover_overlay(window).is_some(), "{key}");
    }
}
