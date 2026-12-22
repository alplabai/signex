//! The canvas legend (#4150): small cards in a canvas's bottom-left corner,
//! each an icon and a short text, in the canvas chrome's raised fill and
//! hairline at the chip radius. Sizes come from the live text scale.
//! Nothing in it takes a press, so the canvas below keeps every click.

use iced::alignment::{Horizontal, Vertical};
use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, container, svg};
use iced::{Alignment, Color, Element, Length, Padding, Rectangle, Size, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::inset;
use super::surface::{canvas_chip_shell, rounded_fill};
use super::svg_glyph::svg_glyph;
use crate::canvas_marks::{GROUP_DASH_PX, GROUP_LINE_PX, group_wash};
use crate::styles::{DashedOutline, TextScale, dashed_frame, ti};

/// The icon before a legend's text.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum LegendGlyph {
    /// A small box in the group mark's look: its faint wash inside its
    /// dashed line.
    Swatch,
    /// A monochrome glyph.
    Svg(svg::Handle),
}

/// One legend card: its icon and text, and the tone's strong ink.
#[derive(Debug, Clone)]
pub struct LegendRow<'a> {
    /// The icon before the text.
    pub glyph: LegendGlyph,
    /// The short text, drawn in the theme's secondary text ink.
    pub text: Label<'a>,
    /// The tone's strong ink, for the icon.
    pub ink: Color,
}

/// `rows` as cards stacked in the bottom-left corner of the area the
/// element fills, one body line in from its edges, the first on top.
pub fn canvas_legend<'a, M: 'a>(
    tokens: &ThemeTokens,
    scale: TextScale,
    rows: Vec<LegendRow<'a>>,
) -> Element<'a, M> {
    let room = Padding::new(scale.type_scale.body);
    legend_within(tokens, scale, rows, room, Wrapping::None)
}

/// [`canvas_legend`] kept clear of `keep_clear(area)`: a box in the
/// bottom-right corner of the area the element fills, in the area's own
/// coordinates, such as the canvas's zoom pill and Home button (#4191).
/// Beside the box the legend's right edge stops one body size left of it
/// and a long row wraps; with too little room beside it the legend stacks above it
/// ([`legend_room`]). Where the legend fits beside the box it is laid out
/// as [`canvas_legend`] lays it out.
pub(crate) fn canvas_legend_clear_of<'a, M: 'a>(
    tokens: &ThemeTokens,
    scale: TextScale,
    rows: Vec<LegendRow<'a>>,
    keep_clear: impl Fn(Size) -> Rectangle + 'a,
) -> Element<'a, M> {
    let tokens = *tokens;
    iced::widget::responsive(move |area: Size| {
        let room = legend_room(area, keep_clear(area), scale);
        legend_within(&tokens, scale, rows.clone(), room, Wrapping::WordOrGlyph)
    })
    .boxed()
}

/// The padding of a legend's area of `area` px that keeps it clear of
/// `clear`, a box in its bottom-right corner. Beside the box: the legend's
/// right edge one body size left of the box's left edge, when the room left
/// between there and the area's left padding is at least the box's own
/// width. Else above the box: its bottom one body size above the box's top
/// edge. Every other side keeps the body size of [`canvas_legend`].
pub(crate) fn legend_room(area: Size, clear: Rectangle, scale: TextScale) -> Padding {
    let gap = scale.type_scale.body;
    let right_edge = clear.x - gap;
    let mut room = Padding::new(gap);
    if right_edge - gap >= clear.width {
        room.right = (area.width - right_edge).max(gap);
    } else {
        room.bottom = (area.height - (clear.y - gap)).max(gap);
    }
    room
}

/// `rows` as cards stacked in the bottom-left corner inside `room`, the
/// padding of the area the element fills, their texts wrapped as `wrapping`.
fn legend_within<'a, M: 'a>(
    tokens: &ThemeTokens,
    scale: TextScale,
    rows: Vec<LegendRow<'a>>,
    room: Padding,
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
        .padding(room)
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

/// One card: the icon, then the text in the secondary text ink, wrapped as
/// `wrapping` says.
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
