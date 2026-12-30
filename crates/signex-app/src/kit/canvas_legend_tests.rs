//! #4150: the legend sits in the bottom-left corner of the canvas it is
//! stacked on, whatever the canvas's size, and takes no click.

use signex_i18n::UserText;
use signex_types::theme::{ThemeId, theme_tokens};

use super::*;
use crate::layout_probe::{
    find, lay_out_frames, lay_out_texts, messages_on_click, smallest_frame_holding,
};

fn rows() -> Vec<LegendRow<'static>> {
    vec![
        LegendRow {
            glyph: LegendGlyph::Swatch,
            text: UserText::new("Added, not kept yet").into(),
            ink: Color::BLACK,
        },
        LegendRow {
            glyph: LegendGlyph::Swatch,
            text: UserText::new("Second").into(),
            ink: Color::BLACK,
        },
    ]
}

#[test]
fn the_legend_is_anchored_to_the_bottom_left_corner() {
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let scale = TextScale::DEFAULT;
    for size in [
        iced::Size::new(900.0, 600.0),
        iced::Size::new(1600.0, 400.0),
    ] {
        let legend = canvas_legend::<()>(&tokens, scale, rows());
        let texts = lay_out_texts(legend, size);
        let first = find(&texts, "Added, not kept yet").bounds;
        let second = find(&texts, "Second").bounds;
        let gap = scale.type_scale.body;
        assert!(first.x < size.width / 4.0, "{size:?}: {first:?}");
        assert!(first.y > size.height / 2.0, "{size:?}: {first:?}");
        assert!(
            second.y + second.height <= size.height - gap,
            "{size:?}: the last card is a body line above the bottom: {second:?}"
        );
        assert!(
            second.y + second.height > size.height - 4.0 * gap,
            "{size:?}: and near it: {second:?}"
        );
        assert!(first.y < second.y, "the first row is on top");
    }
}

/// #4150: the swatch wears the group mark's dashed line (4 / 3, 1 px),
/// with slightly rounded corners, in a box a little wider than tall.
#[test]
fn the_swatch_is_a_small_landscape_box_in_the_group_dash() {
    for base in [12.0, 16.0] {
        let scale = TextScale::from_base(base);
        let size = swatch_size(scale);
        assert!(size.width > size.height, "landscape: {size:?}");
        assert!(size.height > size.width / 2.0, "only a little: {size:?}");
        let outline = swatch_outline(Color::BLACK, scale);
        assert_eq!(outline.dash, GROUP_DASH_PX);
        assert_eq!(outline.dash, [4.0, 3.0]);
        assert_eq!(outline.width, GROUP_LINE_PX);
        assert!(
            outline.radius > 0.0 && outline.radius < size.height / 3.0,
            "slightly rounded: {}",
            outline.radius
        );
    }
}

/// #4150: the laid-out card puts the swatch one padding in from its left
/// edge and the text one gap past the swatch; the card is the taller of the
/// two plus the vertical padding above and below.
#[test]
fn a_card_spaces_its_swatch_and_text_by_the_spacing_scale() {
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let scale = TextScale::DEFAULT;
    let (gap, padding) = card_spacing(scale);
    assert!((5.0..=7.0).contains(&gap), "about 6 px: {gap}");
    assert!(
        (2.5..=3.5).contains(&padding.top),
        "about 3 px: {padding:?}"
    );
    assert!(gap > scale.spacing.s && padding.top > scale.spacing.xs);

    let window = iced::Size::new(900.0, 600.0);
    let label = find(
        &lay_out_texts(canvas_legend::<()>(&tokens, scale, rows()), window),
        "Second",
    )
    .bounds;
    let frames = lay_out_frames(canvas_legend::<()>(&tokens, scale, rows()), window);
    let size = swatch_size(scale);
    let swatch = frames
        .iter()
        .find(|f| {
            (f.width - size.width).abs() < 0.01
                && (f.height - size.height).abs() < 0.01
                && f.y > label.y - size.height
        })
        .copied()
        .unwrap_or_else(|| panic!("no swatch in {frames:#?}"));
    // The card's row reports a frame too, starting at the swatch; the card
    // is the smallest frame around the text that starts left of the swatch.
    let outside_the_row: Vec<iced::Rectangle> = frames
        .iter()
        .filter(|f| f.x < swatch.x - 0.01)
        .copied()
        .collect();
    let card = smallest_frame_holding(&outside_the_row, label);
    assert!(
        (card.width - (padding.left + size.width + gap + label.width + padding.right)).abs() < 0.5,
        "the card is its padded row: {card:?}"
    );
    assert!(
        (swatch.x - (card.x + padding.left)).abs() < 0.5,
        "{swatch:?} in {card:?}"
    );
    assert!(
        (label.x - (swatch.x + swatch.width + gap)).abs() < 0.5,
        "{label:?} after {swatch:?}"
    );
    let inner = label.height.max(size.height);
    assert!(
        (card.height - (inner + padding.top + padding.bottom)).abs() < 0.5,
        "{card:?}"
    );
}

/// #4150: the legend text is the theme's secondary ink, not the body ink,
/// in both Graphite themes.
#[test]
fn the_legend_text_is_the_secondary_ink() {
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(id);
        assert_eq!(legend_text_ink(&tokens), ti(tokens.text_secondary));
        assert_ne!(legend_text_ink(&tokens), ti(tokens.text));
    }
}

/// #4150: the card's corners are the chip radius (6 px), not the zoom
/// pill's button radius; the pill keeps its own.
#[test]
fn the_card_has_the_chip_radius() {
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let card = canvas_chip_shell(&tokens)(&iced::Theme::Dark);
    assert_eq!(
        card.border.radius,
        crate::styles::Radii::GRAPHITE.small.into()
    );
    assert_eq!(card.border.radius, 6.0.into());
    let pill = super::super::surface::canvas_shell(&tokens)(&iced::Theme::Dark);
    assert_eq!(
        pill.border.radius,
        crate::styles::Radii::GRAPHITE.button.into()
    );
    assert_eq!(card.background, pill.background);
    assert_eq!(card.border.color, pill.border.color);
}

#[test]
fn a_click_on_the_legend_publishes_nothing() {
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let legend = canvas_legend::<u8>(&tokens, TextScale::DEFAULT, rows());
    let size = iced::Size::new(900.0, 600.0);
    assert!(messages_on_click(legend, size, "Second").is_empty());
}

/// Stacked over a canvas, the legend lets a press on its own text through
/// to the canvas below.
#[test]
fn a_click_on_the_legend_reaches_the_canvas_below() {
    const CANVAS_PRESSED: u8 = 7;
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let canvas: Element<'_, u8> = iced::widget::mouse_area(
        iced::widget::Space::new()
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(CANVAS_PRESSED)
    .boxed();
    let legend = canvas_legend::<u8>(&tokens, TextScale::DEFAULT, rows());
    let stacked: Element<'_, u8> = iced::widget::Stack::new()
        .width(Length::Fill)
        .height(Length::Fill)
        .push(canvas)
        .push(legend)
        .boxed();
    let size = iced::Size::new(900.0, 600.0);
    assert_eq!(
        messages_on_click(stacked, size, "Second"),
        vec![CANVAS_PRESSED]
    );
}

/// A zoom pill's size and gap, as the canvas puts it in its bottom-right
/// corner.
const PILL: CornerWidget = CornerWidget {
    size: iced::Size::new(200.0, 28.0),
    edge_gap: 12.0,
};

/// The pill alone, in the bottom-right corner.
const RIGHT: LegendCorners = LegendCorners {
    bottom_right: Some(PILL),
    bottom_left: None,
};

/// An orientation tile's size and gap, as a board puts it in its
/// bottom-left corner.
const TILE: CornerWidget = CornerWidget {
    size: iced::Size::new(56.0, 64.0),
    edge_gap: 12.0,
};

/// #4350: with a tile in the bottom-left corner, the legend's room starts
/// one body size above the tile's top, on a wide canvas and a narrow one,
/// and still keeps clear of the pill. Before, the legend sat over the tile.
#[test]
fn the_legend_keeps_clear_of_a_tile_in_the_bottom_left_corner() {
    let (tokens, scale) = (theme_tokens(ThemeId::GraphiteDark), TextScale::DEFAULT);
    let body = scale.type_scale.body;
    let corners = LegendCorners {
        bottom_right: Some(PILL),
        bottom_left: Some(TILE),
    };
    for size in [
        iced::Size::new(1400.0, 600.0),
        iced::Size::new(460.0, 300.0),
    ] {
        let tile = iced::Rectangle::new(
            iced::Point::new(
                TILE.edge_gap,
                size.height - TILE.edge_gap - TILE.size.height,
            ),
            TILE.size,
        );
        let today = lay_out_texts(canvas_legend::<()>(&tokens, scale, rows()), size);
        let first = find(&today, "Second").bounds;
        assert!(
            first.intersects(&tile),
            "the case: today's card is on the tile"
        );

        let padding = legend_padding_in(size, scale, corners);
        assert_eq!(size.height - padding.bottom, tile.y - body, "{size:?}");
        let given = room(size, padding);
        assert!(!given.intersects(&tile) && !given.intersects(&pill_on(size)));
        let clear = canvas_legend_clear_of::<()>(&tokens, scale, rows(), corners);
        for text in lay_out_texts(clear, size) {
            assert!(!text.bounds.intersects(&tile), "{text:?} on the tile");
        }
    }
}

/// The pill's bounds on a canvas of `size`.
fn pill_on(size: iced::Size) -> iced::Rectangle {
    iced::Rectangle::new(
        iced::Point::new(
            size.width - PILL.edge_gap - PILL.size.width,
            size.height - PILL.edge_gap - PILL.size.height,
        ),
        PILL.size,
    )
}

/// The legend's room on a canvas of `size`: the canvas less `padding`.
fn room(size: iced::Size, padding: iced::Padding) -> iced::Rectangle {
    iced::Rectangle::new(
        iced::Point::new(padding.left, padding.top),
        iced::Size::new(
            size.width - padding.left - padding.right,
            size.height - padding.top - padding.bottom,
        ),
    )
}

/// #4191: on a canvas narrow enough that today's legend runs under the
/// pill, the room the legend is given stops one body size left of the
/// pill, and the laid-out cards stay clear of it.
#[test]
fn a_narrow_canvas_keeps_the_legend_clear_of_the_pill() {
    let (tokens, scale) = (theme_tokens(ThemeId::GraphiteDark), TextScale::DEFAULT);
    let size = iced::Size::new(460.0, 300.0);
    let pill = pill_on(size);
    let today = lay_out_texts(canvas_legend::<()>(&tokens, scale, long_rows()), size);
    let long = find(&today, LONG).bounds;
    assert!(
        long.intersects(&pill),
        "the case: today's row runs under the pill"
    );

    let padding = legend_padding(size, scale, Some(PILL));
    let body = scale.type_scale.body;
    assert_eq!(size.width - padding.right, pill.x - body, "beside the pill");
    assert!(!room(size, padding).intersects(&pill));
    let clear = lay_out_texts(
        canvas_legend_clear_of::<()>(&tokens, scale, long_rows(), RIGHT),
        size,
    );
    for text in &clear {
        assert!(!text.bounds.intersects(&pill), "{text:?} under the pill");
        let card_right = text.bounds.x + text.bounds.width + scale.spacing.m;
        assert!(card_right <= pill.x - body + 0.5, "{text:?} past the room");
    }
}

const LONG: &str = "Added by the layout planner, not kept yet: review before you save";

/// A legend with one row far longer than the room beside a pill.
fn long_rows() -> Vec<LegendRow<'static>> {
    vec![LegendRow {
        glyph: LegendGlyph::Swatch,
        text: UserText::new(LONG).into(),
        ink: Color::BLACK,
    }]
}

/// #4191: a canvas too narrow for any legend beside the pill puts the
/// legend over it, its bottom one body size above the pill's top.
#[test]
fn a_canvas_too_narrow_beside_the_pill_puts_the_legend_over_it() {
    let scale = TextScale::DEFAULT;
    let size = iced::Size::new(260.0, 300.0);
    let pill = pill_on(size);
    let padding = legend_padding(size, scale, Some(PILL));
    let body = scale.type_scale.body;
    assert_eq!(
        size.height - padding.bottom,
        pill.y - body,
        "above the pill"
    );
    assert_eq!(padding.right, body);
    assert!(!room(size, padding).intersects(&pill));
}

/// #4191: on a canvas wide enough for both, the legend's cards are where
/// they are today.
#[test]
fn a_wide_canvas_keeps_the_legend_where_it_is() {
    let (tokens, scale) = (theme_tokens(ThemeId::GraphiteDark), TextScale::DEFAULT);
    let size = iced::Size::new(1400.0, 600.0);
    let today = lay_out_texts(canvas_legend::<()>(&tokens, scale, rows()), size);
    let clear = lay_out_texts(
        canvas_legend_clear_of::<()>(&tokens, scale, rows(), RIGHT),
        size,
    );
    assert_eq!(clear, today);
    assert_eq!(
        legend_padding(size, scale, None),
        iced::Padding::new(scale.type_scale.body)
    );
}
