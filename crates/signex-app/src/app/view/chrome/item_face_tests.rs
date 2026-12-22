//! #4171: the lengths and faces of a shaped title bar item and of its
//! popover card. A shaped item with its text is 8 from its frame to the
//! 14 px icon, 5 from the icon to the text and 8 after the text; a split
//! item's arrow is 23 px with a 14 px glyph; an item that is on has no
//! outline; the popover card is the raised fill at the card radius, its top
//! 34 px from the window's top.

use iced::{Element, Size, Widget as _};
use signex_i18n::{MessageId, ids, t};
use signex_types::theme::{ThemeId, theme_tokens};
use signex_widgets::text;

use super::item_faces::{arrow_chevron_font, shaped_outline};
use super::item_sizes::{ARROW_GLYPH, ARROW_W, ICON_GAP, item_width, text_cell_w};
use super::items::{ITEM_W, POPOVER_TOP};
use crate::app::{Message, Signex};
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, TitleBarItemShape, TitleBarView,
    ViewContext,
};
use crate::layout_probe::lay_out_texts;
use crate::styles::tokens::resolve;
use crate::styles::{HAIRLINE, Radii};

const CONTENT: &str = "ext.spaced.content";
const SPLIT: &str = "ext.spaced.split";
const FACE: MessageId = ids::PANELS_KIND_ERC;
const TEXT: MessageId = ids::PANELS_KIND_VARIANTS;
const TIP: MessageId = ids::MENU_BAR_SEARCH_BUTTON;
const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
const WIDTH: f32 = 1600.0;

#[test]
fn a_shaped_item_with_text_is_its_text_plus_35_and_a_split_one_23_more() {
    let shape = TitleBarItemShape::SQUARE.with_text(TEXT);
    for w in [0.0, 40.0, 57.5] {
        assert_eq!(item_width(shape, Some(w)), w + 35.0, "text {w}");
        assert_eq!(
            item_width(shape.split(), Some(w)),
            w + 35.0 + 23.0,
            "split, text {w}"
        );
    }
    // Without its text the item is its square, as before.
    assert_eq!(item_width(shape, None), ITEM_W);
    assert_eq!(ITEM_W, 28.0);
}

/// A control width narrower than the 14 px icon with 5 px either side is
/// raised to that cell beside the text, so the icon is never clipped: the
/// item is the default's text + 35. A wider one keeps the 1 px rule.
#[test]
fn a_narrow_control_width_beside_its_text_never_clips_the_icon() {
    let cell = |side: u16| {
        let shape = TitleBarItemShape::SQUARE
            .with_control_width(side)
            .with_text(TEXT);
        (text_cell_w(shape), item_width(shape, Some(40.0)))
    };
    for side in [TitleBarItemShape::MIN_CONTROL_WIDTH, 20, 27, 28] {
        let (cell_w, width) = cell(side);
        assert!(cell_w >= ARROW_GLYPH + 2.0 * ICON_GAP, "{side}: {cell_w}");
        assert_eq!(width, 40.0 + 35.0, "{side}");
    }
    let wide = TitleBarItemShape::MAX_CONTROL_WIDTH;
    assert_eq!(cell(wide).1, f32::from(wide) - 1.0 + 40.0 + 8.0);
}

#[test]
fn the_split_arrow_is_23_px_with_a_14_px_glyph() {
    assert_eq!(ARROW_W, 23.0);
    assert_eq!(ARROW_GLYPH, 14.0);
    let side = signex_widgets::chevron::side(arrow_chevron_font());
    assert!((side - 14.0).abs() < 1e-4, "the chevron box is {side}");
}

/// Off, the frame's hairline in the field border; on, no outline.
#[test]
fn an_item_that_is_on_draws_no_outline() {
    for id in THEMES {
        let tokens = theme_tokens(id);
        let theme = iced::Theme::Light;
        let off = shaped_outline(&tokens, false)(&theme);
        assert_eq!(off.border.width, HAIRLINE, "{id:?} off");
        assert_eq!(
            off.border.color,
            crate::styles::tokens::input_border(&tokens),
            "{id:?} off"
        );
        let on = shaped_outline(&tokens, true)(&theme);
        assert_eq!(on.border.width, 0.0, "{id:?} on");
        assert_eq!(on.background, None, "{id:?} on");
    }
}

/// The popover card is the floating menus' card: the raised fill, the card
/// radius, a 1 px border and the floating shadow, in both themes.
#[test]
fn the_popover_card_is_the_raised_fill_at_the_card_radius() {
    for id in THEMES {
        let tokens = theme_tokens(id);
        let face = crate::kit::chrome_faces::strips::floating_card_face(&tokens);
        let style = face(&iced::Theme::Light);
        assert_eq!(
            style.background,
            Some(iced::Background::Color(resolve(&tokens).raised)),
            "{id:?}"
        );
        assert_eq!(style.border.radius, Radii::GRAPHITE.card.into(), "{id:?}");
        assert_eq!(Radii::GRAPHITE.card, 10.0);
        assert_eq!(style.border.width, HAIRLINE, "{id:?}");
        assert_eq!(
            style.shadow,
            crate::styles::floating_shadow(&tokens),
            "{id:?}"
        );
    }
}

#[test]
fn the_popover_card_top_is_34_px_from_the_window_top() {
    assert_eq!(POPOVER_TOP, 34.0);
    assert_eq!(crate::menu_bar::MENU_BAR_HEIGHT - POPOVER_TOP, 4.0);
}

struct Spaced;

impl TitleBarView for Spaced {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE))
            .size(crate::styles::TypeScale::DEFAULT.badge)
            .boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
    }
}

struct Spacing;

impl Extension for Spacing {
    fn name(&self) -> &str {
        "spaced"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let shape = TitleBarItemShape::SQUARE.with_text(TEXT);
        let added = [
            points.title_bar.add_shaped(CONTENT, TIP, shape, Spaced),
            points
                .title_bar
                .add_next_shaped(SPLIT, TIP, shape.split(), Spaced),
        ];
        assert!(added.iter().all(Result::is_ok), "{added:?}");
    }
}

fn app() -> Signex {
    let host = ExtensionHost::install(vec![Box::new(Spacing)]).expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.ui_state.window_size = (WIDTH, 900.0);
    app
}

fn chrome(app: &Signex) -> Element<'_, Message> {
    app.view_graphite_window_chrome(None, &app.document_view.panel_ctx.tokens)
}

fn says(id: MessageId) -> String {
    signex_i18n::I18n::en_us().message(id, &[]).into_string()
}

/// Left and right edge of item `index`.
fn span(app: &Signex, index: usize) -> (f32, f32) {
    let sizes = app.title_bar_item_sizes(None);
    assert!(sizes.with_text(), "fixture: the items show their text");
    let controls = super::buttons::extents_for(&app.window_controls_layout(), false, true).1;
    let right = WIDTH - sizes.right_inset(index, controls);
    (right - sizes.width(index), right)
}

/// Laid out: the control centred on the 14 px icon's place, 8 + 7 from
/// the frame; the text 8 + 14 + 5 from it; 8 after the text to the frame
/// or to a split item's divider (the text is measured rounded up to a
/// pixel, so up to one more).
#[test]
fn a_shaped_items_icon_and_text_sit_8_5_and_8_apart() {
    let app = app();
    let texts = lay_out_texts(chrome(&app), Size::new(WIDTH, 900.0));
    let shown: Vec<_> = texts
        .iter()
        .filter(|laid| laid.text == says(TEXT))
        .map(|laid| laid.bounds)
        .collect();
    let faces: Vec<_> = texts
        .iter()
        .filter(|laid| laid.text == says(FACE))
        .map(|laid| laid.bounds)
        .collect();
    assert_eq!((shown.len(), faces.len()), (2, 2), "{texts:#?}");
    for (index, arrow) in [(0, 0.0), (1, ARROW_W)] {
        let (left, right) = span(&app, index);
        let (face, label) = (faces[index], shown[index]);
        let near = |got: f32, want: f32, what: &str| {
            assert!(
                (got - want).abs() < 0.01,
                "item {index} {what}: {got} != {want}"
            );
        };
        near(face.center().x - left, 8.0 + 7.0, "icon centre");
        near(label.x - left, 8.0 + 14.0 + 5.0, "text start");
        // The drawn text may shape a hair narrower than the measure.
        let after = right - arrow - (label.x + label.width);
        assert!(
            (7.5..9.5).contains(&after),
            "item {index}: {after} after the text"
        );
    }
}
