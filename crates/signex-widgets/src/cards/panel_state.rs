//! What a panel shows before it has anything: an empty state (a title and a
//! hint saying what goes here, unframed and centred, as the app kit's empty
//! state) and a loading skeleton (bars in a card where the rows will be).

use iced::alignment::Horizontal;
use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, Space, container};
use iced::{Alignment, Background, Border, Element, Length, Padding, Theme, Widget};
use signex_types::theme::ThemeTokens;

use super::{CardMetrics, CardStyle, framed};
use crate::{Label, text};

/// Width of each skeleton bar, in parts of a hundred of the card's width,
/// longest first, as the mockup draws them.
pub const SKELETON_BARS: [u16; 3] = [72, 62, 40];

/// How every line of an empty state is set: centred, title and hint alike.
pub const EMPTY_ALIGN: Horizontal = Horizontal::Center;

/// An empty panel: a title and, below it, what goes here, centred across
/// the width with no frame. Sizes derive from `body`, the body text size.
pub fn empty_state<'a, M: 'a>(
    heading: impl Into<Label<'a>>,
    hint: Option<Label<'a>>,
    tokens: &ThemeTokens,
    body: f32,
) -> Element<'a, M> {
    let style = CardStyle::from_tokens(tokens);
    let metrics = CardMetrics::from_text_size(body);
    let line = |label: Label<'a>, size: f32, ink| {
        text(label)
            .size(size)
            .color(ink)
            .wrapping(Wrapping::Word)
            .align_x(EMPTY_ALIGN)
            .width(Length::Fill)
            .boxed()
    };
    let mut column: Column<Element<'a, M>> = Column::new()
        .spacing(metrics.empty_title_gap)
        .align_x(Alignment::Center)
        .width(Length::Fill)
        .push(line(heading.into(), metrics.title_size, style.ink));
    if let Some(hint) = hint {
        column = column.push(line(hint, metrics.body_size, style.caption));
    }
    container(column)
        .width(Length::Fill)
        .align_x(EMPTY_ALIGN)
        .padding(Padding::from([metrics.empty_pad_v, metrics.empty_pad_h]))
        .boxed()
}

/// One skeleton bar `percent` of the width wide.
fn bar<'a, M: 'a>(percent: u16, style: CardStyle, metrics: CardMetrics) -> Element<'a, M> {
    let fill = style.bar;
    let height = metrics.bar_height;
    let shown = percent.min(100);
    let bar = container(Space::new())
        .width(Length::FillPortion(shown))
        .height(height)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: (height / 2.0).into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let line: Row<Element<'a, M>> = Row::new()
        .width(Length::Fill)
        .push(bar.boxed())
        .push(Space::new().width(Length::FillPortion(100 - shown)).boxed());
    line.boxed()
}

/// A loading skeleton: [`SKELETON_BARS`] in a card, where rows will come.
/// Sizes derive from `body`, the body text size.
pub fn loading_skeleton<'a, M: 'a>(tokens: &ThemeTokens, body: f32) -> Element<'a, M> {
    let style = CardStyle::from_tokens(tokens);
    let metrics = CardMetrics::from_text_size(body);
    let mut column: Column<Element<'a, M>> =
        Column::new().spacing(metrics.gap * 1.5).width(Length::Fill);
    for percent in SKELETON_BARS {
        column = column.push(bar(percent, style, metrics));
    }
    framed(
        column.boxed(),
        (style.fill, style.edge),
        metrics.card_padding(),
        metrics.radius,
    )
}
