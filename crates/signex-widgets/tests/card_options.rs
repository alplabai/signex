//! #3879: the app kit's card, empty state and callout are drawn by the
//! shared ones, so the options they need (a content-width card, its text
//! ink, the dashed hint card, the block empty-state layout with actions, the
//! callout) are pinned here, from outside the crate.

use iced::Widget as _;
use iced::advanced::Widget as _;
use iced::advanced::layout::Limits;
use iced::advanced::renderer;
use iced::advanced::widget::Tree;
use iced::widget::Space;
use iced::{Background, Element, Font, Padding, Pixels, Size, Theme, Vector};
use signex_i18n::UserText;
use signex_types::theme::{ThemeId, theme_tokens};
use signex_widgets::Label;
use signex_widgets::callout;
use signex_widgets::cards::{
    CardMetrics, CardOptions, CardTone, CardWidth, EmptyLayout, EmptyState, card_padding,
    card_style, card_with, dashed_outline, empty_state, empty_state_with,
};
use signex_widgets::theme_ext::{
    LINE_HEIGHT, Radii, Spacing, TypeScale, border_color, text_primary, to_color,
};

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
const BODY: f32 = 12.0;
const WINDOW: Size = Size::new(300.0, 200.0);

fn sample(text: &str) -> Label<'static> {
    Label::from(UserText::new(text.to_owned()))
}

fn renderer() -> iced::Renderer {
    iced::Renderer::Secondary(iced_vello_cpu::Renderer::new(renderer::Settings {
        font: Font::DEFAULT,
        text_size: Pixels(BODY),
        ..renderer::Settings::default()
    }))
}

/// `element` laid out in [`WINDOW`]: its tree, with every size and offset.
fn laid_out(mut element: Element<'_, u8>) -> Tree {
    let renderer = renderer();
    let mut tree = Tree::new(&element);
    tree.diff(&mut element);
    element.layout(&mut tree, &renderer, &Limits::new(Size::ZERO, WINDOW));
    tree
}

fn boxed(width: f32, height: f32) -> Element<'static, u8> {
    Space::new().width(width).height(height).boxed()
}

/// The sizes the app kit had at a 12 px body (kit/metrics.rs), exactly, so
/// the kit drawn by the shared widgets keeps every pixel.
#[test]
fn the_shared_sizes_at_a_12_px_body_are_the_app_kits_exactly() {
    let m = CardMetrics::from_text_size(BODY);
    assert_eq!(card_padding(BODY), Padding::from([12.0, 14.0]));
    assert_eq!(m.empty_pad_v, 24.0);
    assert_eq!(m.empty_pad_h, 14.0);
    assert_eq!(m.empty_title_gap, 4.0);
    assert_eq!(m.gap, 6.0, "the gap between and above empty-state actions");
    assert_eq!(m.title_size, TypeScale::DEFAULT.label);
    assert_eq!(m.body_size, TypeScale::DEFAULT.body);
}

#[test]
fn the_default_card_options_are_the_neutral_full_width_card() {
    let o = CardOptions::default();
    assert_eq!(o.tone, CardTone::Neutral);
    assert_eq!(o.width, CardWidth::Fill);
    assert_eq!(o.text_color, None);
}

/// The style is the panel fill, a 1 px border-token edge at the card
/// radius, and the text ink only when asked for.
#[test]
fn the_card_style_hands_its_text_ink_only_when_asked() {
    for id in THEMES {
        let t = theme_tokens(id);
        let plain = card_style(&t, CardTone::Neutral, None)(&Theme::Dark);
        assert_eq!(
            plain.background,
            Some(Background::Color(to_color(&t.panel_bg)))
        );
        assert_eq!(plain.border.color, border_color(&t), "{id:?}");
        assert_eq!(plain.border.width, 1.0, "{id:?}");
        assert_eq!(plain.border.radius, Radii::GRAPHITE.card.into(), "{id:?}");
        assert_eq!(plain.text_color, None, "{id:?}");
        let inked = card_style(&t, CardTone::Neutral, Some(text_primary(&t)))(&Theme::Dark);
        assert_eq!(inked.text_color, Some(text_primary(&t)), "{id:?}");
        assert_eq!(inked.background, plain.background, "{id:?}");
        assert_eq!(inked.border, plain.border, "{id:?}");
    }
}

/// A content-width card is its content plus the padding; a full-width card
/// takes the room it is given.
#[test]
fn a_content_width_card_sizes_to_its_content() {
    let t = theme_tokens(ThemeId::GraphiteLight);
    let pad = card_padding(BODY);
    let content = |width| {
        let options = CardOptions::default().width(width);
        laid_out(card_with(boxed(40.0, 10.0), options, &t, BODY)).size
    };
    let shrunk = content(CardWidth::Content);
    assert_eq!(shrunk.width, 40.0 + pad.left + pad.right);
    assert_eq!(shrunk.height, 10.0 + pad.top + pad.bottom);
    assert_eq!(content(CardWidth::Fill).width, WINDOW.width);
}

/// The hint card's edge: 1 px dashed `line-strong` (the border token where
/// the theme leaves it unset), 3 px dashes 3 px apart, the card radius.
#[test]
fn the_dashed_outline_is_a_3_3_line_strong_hairline() {
    for id in THEMES {
        let t = theme_tokens(id);
        let o = dashed_outline(&t);
        let line_strong = t
            .extended
            .line_strong
            .map_or(border_color(&t), |c| to_color(&c));
        assert_eq!(o.color, line_strong, "{id:?}");
        assert_eq!(o.width, 1.0);
        assert_eq!(o.radius, Radii::GRAPHITE.card);
        assert_eq!(o.dash, [3.0, 3.0]);
    }
}

/// The text of an empty state: across the inner width in the fill layout,
/// no wider than its words in the block layout.
#[test]
fn the_block_layout_shrinks_its_lines_and_the_fill_layout_spans_them() {
    let t = theme_tokens(ThemeId::GraphiteLight);
    let m = CardMetrics::from_text_size(BODY);
    let inner = WINDOW.width - 2.0 * m.empty_pad_h;
    let heading_width = |layout| {
        let spec = EmptyState::<u8>::new(sample("No parts")).layout(layout);
        let tree = laid_out(empty_state_with(spec, &t, BODY));
        let column = &tree.children[0];
        assert_eq!(column.translation.y, m.empty_pad_v);
        column.children[0].size.width
    };
    assert_eq!(heading_width(EmptyLayout::Fill), inner);
    assert!(heading_width(EmptyLayout::Block) < inner);
}

/// Actions sit [`CardMetrics::gap`] under the text in either layout.
#[test]
fn empty_state_actions_sit_one_gap_under_the_text() {
    let t = theme_tokens(ThemeId::GraphiteDark);
    let m = CardMetrics::from_text_size(BODY);
    for layout in [EmptyLayout::Fill, EmptyLayout::Block] {
        let spec = EmptyState::new(sample("No parts"))
            .actions(vec![boxed(50.0, 24.0), boxed(30.0, 24.0)])
            .layout(layout);
        let tree = laid_out(empty_state_with(spec, &t, BODY));
        let column = &tree.children[0];
        let heading = &column.children[0];
        let actions = &column.children[1];
        let text_bottom = heading.translation.y + heading.size.height;
        let row_top = actions.translation.y + actions.children[0].translation.y;
        assert!((row_top - text_bottom - m.gap).abs() < 1e-3, "{layout:?}");
        let row = &actions.children[0];
        assert_eq!(row.children[1].translation.x, 50.0 + m.gap, "{layout:?}");
    }
}

/// The two-argument empty state is the fill layout with no actions.
#[test]
fn the_plain_empty_state_is_the_fill_layout() {
    let t = theme_tokens(ThemeId::GraphiteLight);
    let plain = laid_out(empty_state(sample("No sessions yet"), None, &t, BODY));
    let spec = EmptyState::<u8>::new(sample("No sessions yet"));
    let with = laid_out(empty_state_with(spec, &t, BODY));
    assert_eq!(plain.size, with.size);
    assert_eq!(plain.children[0].children.len(), 1);
    assert_eq!(
        plain.children[0].children[0].size,
        with.children[0].children[0].size
    );
}

/// The callout pads `SP.m` × [`callout::PAD_X`], the glyph is one body line
/// square, and the message follows it `SP.m` later, on the soft fill at the
/// button radius.
#[test]
fn the_callout_message_follows_the_glyph_on_the_soft_fill() {
    let sp = Spacing::DEFAULT;
    let side = TypeScale::DEFAULT.body * LINE_HEIGHT;
    assert_eq!(callout::padding(), Padding::from([sp.m, callout::PAD_X]));
    assert_eq!(callout::glyph_side(), side);
    for id in THEMES {
        let t = theme_tokens(id);
        let fill = to_color(&t.panel_bg);
        let ink = text_primary(&t);
        let handle = iced::widget::svg::Handle::from_memory(
            b"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1 1'/>".as_slice(),
        );
        let tree = laid_out(callout::callout(
            handle,
            (fill, ink),
            sample("Two files changed."),
            &t,
        ));
        assert_eq!(tree.size.width, WINDOW.width, "{id:?}");
        let row = &tree.children[0];
        assert_eq!(row.translation, Vector::new(callout::PAD_X, sp.m), "{id:?}");
        let (glyph, message) = (&row.children[0], &row.children[1]);
        assert_eq!(glyph.size, Size::new(side, side), "{id:?}");
        assert!(
            (message.translation.x - (side + sp.m)).abs() < 1e-3,
            "{id:?} {:?}",
            message.translation
        );
        let ground = callout::ground(fill)(&Theme::Dark);
        assert_eq!(ground.background, Some(Background::Color(fill)), "{id:?}");
        assert_eq!(
            ground.border.radius,
            Radii::GRAPHITE.button.into(),
            "{id:?}"
        );
        assert_eq!(ground.border.width, 0.0, "{id:?}");
        assert_eq!(ground.text_color, None, "{id:?}");
    }
}
