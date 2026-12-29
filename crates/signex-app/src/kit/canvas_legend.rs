//! The canvas legend (#4150): small cards in a canvas's bottom-left corner,
//! each an icon and a short text, in the canvas chrome's raised fill and
//! hairline at the chip radius. Sizes come from the live text scale.
//! Nothing in it takes a press, so the canvas below keeps every click.

use iced::alignment::{Horizontal, Vertical};
use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, container, svg};
use iced::{Alignment, Color, Element, Length, Padding, Size, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::inset;
use super::surface::{canvas_chip_shell, rounded_fill};
use super::svg_glyph::svg_glyph;
use crate::canvas_marks::{GROUP_DASH_PX, GROUP_LINE_PX, group_wash};
use crate::styles::{DashedOutline, TextScale, dashed_frame, ti};

/// The icon before a legend's text.
#[derive(Debug, Clone)]
pub(crate) enum LegendGlyph {
    /// A small box in the group mark's look: its faint wash inside its
    /// dashed line.
    Swatch,
    /// A monochrome glyph.
    Svg(svg::Handle),
}

/// One legend card: its icon and text, and the tone's strong ink.
#[derive(Debug, Clone)]
pub(crate) struct LegendRow<'a> {
    pub(crate) glyph: LegendGlyph,
    pub(crate) text: Label<'a>,
    pub(crate) ink: Color,
}

/// `rows` as cards stacked in the bottom-left corner of the area the
/// element fills, one body line in from its edges, the first on top.
pub(crate) fn canvas_legend<'a, M: 'a>(
    tokens: &ThemeTokens,
    scale: TextScale,
    rows: Vec<LegendRow<'a>>,
) -> Element<'a, M> {
    let padding = Padding::new(scale.type_scale.body);
    legend_cards(tokens, scale, rows, padding, Wrapping::None)
}

/// A widget in one of the canvas's bottom corners that the legend keeps
/// clear of, such as the zoom pill (#4191) or the orientation tile (#4350):
/// its size, and its gap from the canvas's side and bottom edges.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CornerWidget {
    pub(crate) size: Size,
    pub(crate) edge_gap: f32,
}

/// The widgets in a canvas's two bottom corners the legend keeps clear of.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct LegendCorners {
    pub(crate) bottom_right: Option<CornerWidget>,
    pub(crate) bottom_left: Option<CornerWidget>,
}

/// [`canvas_legend`] on a canvas whose bottom corners hold `corners`: the
/// cards keep clear of them, by [`legend_padding_in`] for the canvas's size
/// at layout, and a card's text wraps inside the room left.
pub(crate) fn canvas_legend_clear_of<'a, M: 'a>(
    tokens: &ThemeTokens,
    scale: TextScale,
    rows: Vec<LegendRow<'a>>,
    corners: LegendCorners,
) -> Element<'a, M> {
    let tokens = *tokens;
    iced::widget::responsive(move |canvas: Size| -> Element<'a, M> {
        let padding = legend_padding_in(canvas, scale, corners);
        legend_cards(&tokens, scale, rows.clone(), padding, Wrapping::WordOrGlyph)
    })
    .boxed()
}

/// [`legend_padding`] for the bottom-right widget, with the legend's bottom
/// one body size above the bottom-left widget's top when there is one
/// (#4350): the legend starts in that corner, so it goes over the widget.
pub(crate) fn legend_padding_in(canvas: Size, scale: TextScale, corners: LegendCorners) -> Padding {
    let padding = legend_padding(canvas, scale, corners.bottom_right);
    let Some(left) = corners.bottom_left else {
        return padding;
    };
    let over_left = left.edge_gap + left.size.height + scale.type_scale.body;
    Padding {
        bottom: padding.bottom.max(over_left),
        ..padding
    }
}

/// The legend's padding in a canvas of size `canvas` (#4191): one body
/// size from each edge; with a `corner` widget, its right edge one body
/// size left of the widget's left edge, or, when the room left beside the
/// widget is under [`legend_min_width`], the legend over the widget, its
/// bottom one body size above the widget's top edge.
pub(crate) fn legend_padding(
    canvas: Size,
    scale: TextScale,
    corner: Option<CornerWidget>,
) -> Padding {
    let body = scale.type_scale.body;
    let around = Padding::new(body);
    let Some(corner) = corner else {
        return around;
    };
    let widget_left = canvas.width - corner.edge_gap - corner.size.width;
    let beside = widget_left - body;
    if beside - body >= legend_min_width(scale) {
        return Padding {
            right: (canvas.width - beside).max(body),
            ..around
        };
    }
    let widget_top = canvas.height - corner.edge_gap - corner.size.height;
    Padding {
        bottom: (canvas.height - widget_top + body).max(body),
        ..around
    }
}

/// The narrowest room a legend takes beside a corner widget: a short line
/// of caption text, eight body sizes wide.
pub(crate) fn legend_min_width(scale: TextScale) -> f32 {
    8.0 * scale.type_scale.body
}

/// `rows` as cards stacked at the bottom left of the area, `padding` in
/// from its edges, the first on top, each card's text `wrapping`.
fn legend_cards<'a, M: 'a>(
    tokens: &ThemeTokens,
    scale: TextScale,
    rows: Vec<LegendRow<'a>>,
    padding: Padding,
    wrapping: Wrapping,
) -> Element<'a, M> {
    let cards: Vec<Element<'a, M>> = rows
        .into_iter()
        .map(|row| legend_card(tokens, scale, row, wrapping))
        .collect();
    let stacked = Column::with_children(cards).spacing(scale.spacing.xs);
    container(stacked)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Horizontal::Left)
        .align_y(Vertical::Bottom)
        .padding(padding)
        .boxed()
}

/// The swatch's size: a body size wide and a little less tall, so it reads
/// as a small landscape box.
pub(crate) fn swatch_size(scale: TextScale) -> Size {
    Size::new(
        scale.type_scale.body,
        scale.type_scale.caption - scale.spacing.xs,
    )
}

/// The swatch's edge: the group mark's dashed line in `ink`, slightly
/// rounded.
pub(crate) fn swatch_outline(ink: Color, scale: TextScale) -> DashedOutline {
    DashedOutline {
        color: ink,
        width: GROUP_LINE_PX,
        radius: scale.spacing.xs,
        dash: GROUP_DASH_PX,
    }
}

/// The gap between a card's icon and its text, and the card's padding:
/// the gap one step past the small one, the padding between the two
/// smallest steps above and below.
pub(crate) fn card_spacing(scale: TextScale) -> (f32, Padding) {
    let gap = scale.spacing.s + scale.spacing.xs;
    let vertical = (scale.spacing.xs + scale.spacing.s) / 2.0;
    (gap, inset::xy(scale.spacing.m, vertical))
}

/// A legend's text ink: the theme's secondary text, so the legend reads as
/// a quiet note beside the drawing.
pub(crate) fn legend_text_ink(tokens: &ThemeTokens) -> Color {
    ti(tokens.text_secondary)
}

/// A swatch: the group's faint wash under its dashed line.
fn swatch<'a, M: 'a>(ink: Color, scale: TextScale) -> Element<'a, M> {
    let size = swatch_size(scale);
    let outline = swatch_outline(ink, scale);
    let wash = container(iced::widget::Space::new())
        .width(size.width)
        .height(size.height)
        .style(rounded_fill(Some(group_wash(ink)), outline.radius))
        .boxed();
    container(dashed_frame(wash, outline))
        .width(size.width)
        .boxed()
}

/// One card: the icon, then the text in the secondary text ink.
fn legend_card<'a, M: 'a>(
    tokens: &ThemeTokens,
    scale: TextScale,
    row: LegendRow<'a>,
    wrapping: Wrapping,
) -> Element<'a, M> {
    let glyph: Element<'a, M> = match row.glyph {
        LegendGlyph::Svg(handle) => svg_glyph(handle, scale.type_scale.caption, Some(row.ink)),
        LegendGlyph::Swatch => swatch(row.ink, scale),
    };
    let label: Element<'a, M> = text(row.text)
        .size(scale.type_scale.caption)
        .color(legend_text_ink(tokens))
        .wrapping(wrapping)
        .boxed();
    let (gap, padding) = card_spacing(scale);
    let content = Row::new()
        .push(glyph)
        .push(label)
        .spacing(gap)
        .align_y(Alignment::Center);
    container(content)
        .padding(padding)
        .style(canvas_chip_shell(tokens))
        .boxed()
}

#[cfg(test)]
#[path = "canvas_legend_tests.rs"]
mod tests;
