//! What a panel shows before it has anything: an empty state (a line or
//! two saying what goes here) and a loading skeleton (bars where the rows
//! will be).

use iced::widget::{Column, Row, Space, container};
use iced::{Alignment, Background, Border, Element, Length, Theme, Widget};
use signex_types::theme::ThemeTokens;

use super::{CardMetrics, CardStyle, framed, title};
use crate::{Label, text};

/// Width of each skeleton bar, in parts of a hundred of the card's width,
/// longest first, as the mockup draws them.
pub const SKELETON_BARS: [u16; 3] = [72, 62, 40];

/// An empty panel: a title and, below it, what goes here. Centred in a
/// card. Sizes derive from `body`, the body text size.
pub fn empty_state<'a, M: 'a>(
    heading: impl Into<Label<'a>>,
    detail: Option<Label<'a>>,
    tokens: &ThemeTokens,
    body: f32,
) -> Element<'a, M> {
    let style = CardStyle::from_tokens(tokens);
    let metrics = CardMetrics::from_text_size(body);
    let mut column: Column<Element<'a, M>> = Column::new()
        .spacing(metrics.gap)
        .align_x(Alignment::Center)
        .width(Length::Fill)
        .push(title(heading.into(), style.ink, metrics));
    if let Some(detail) = detail {
        column = column.push(
            text(detail)
                .size(metrics.body_size)
                .color(style.caption)
                .align_x(Alignment::Center)
                .width(Length::Fill)
                .boxed(),
        );
    }
    framed(
        column.boxed(),
        (style.fill, style.edge),
        metrics.pad * 2.0,
        metrics.radius,
    )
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
        metrics.pad * 2.0,
        metrics.radius,
    )
}
