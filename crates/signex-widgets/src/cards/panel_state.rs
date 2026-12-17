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

/// How the lines of an empty state are laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EmptyLayout {
    /// Each line spans the width and is centred in it.
    #[default]
    Fill,
    /// The lines shrink to their text and the block they make is centred
    /// (the app kit's `kit::empty_state`).
    Block,
}

/// What an empty panel says: a title, what goes here, and buttons under
/// them.
pub struct EmptyState<'a, M> {
    pub heading: Label<'a>,
    pub hint: Option<Label<'a>>,
    /// Buttons under the message ("Add part"), [`CardMetrics::gap`] apart
    /// and [`CardMetrics::gap`] under the text.
    pub actions: Vec<Element<'a, M>>,
    pub layout: EmptyLayout,
}

impl<'a, M> EmptyState<'a, M> {
    /// An empty state that says `heading` only, in the [`EmptyLayout::Fill`]
    /// layout.
    pub fn new(heading: impl Into<Label<'a>>) -> Self {
        Self {
            heading: heading.into(),
            hint: None,
            actions: Vec::new(),
            layout: EmptyLayout::Fill,
        }
    }

    /// What goes here, under the heading.
    pub fn hint(self, hint: Option<Label<'a>>) -> Self {
        Self { hint, ..self }
    }

    /// Buttons under the message.
    pub fn actions(self, actions: Vec<Element<'a, M>>) -> Self {
        Self { actions, ..self }
    }

    /// How the lines are laid out.
    pub fn layout(self, layout: EmptyLayout) -> Self {
        Self { layout, ..self }
    }
}

/// An empty panel: a title and, below it, what goes here, centred across
/// the width with no frame. Sizes derive from `body`, the body text size.
pub fn empty_state<'a, M: 'a>(
    heading: impl Into<Label<'a>>,
    hint: Option<Label<'a>>,
    tokens: &ThemeTokens,
    body: f32,
) -> Element<'a, M> {
    empty_state_with(EmptyState::new(heading).hint(hint), tokens, body)
}

/// The empty state `spec` says, centred across the width with no frame.
/// Sizes derive from `body`, the body text size.
pub fn empty_state_with<'a, M: 'a>(
    spec: EmptyState<'a, M>,
    tokens: &ThemeTokens,
    body: f32,
) -> Element<'a, M> {
    let style = CardStyle::from_tokens(tokens);
    let metrics = CardMetrics::from_text_size(body);
    let column = match spec.layout {
        EmptyLayout::Fill => fill_lines(spec, style, metrics),
        EmptyLayout::Block => block_lines(spec, style, metrics),
    };
    container(column)
        .width(Length::Fill)
        .align_x(EMPTY_ALIGN)
        .padding(Padding::from([metrics.empty_pad_v, metrics.empty_pad_h]))
        .boxed()
}

/// Every line across the width, centred, [`CardMetrics::empty_title_gap`]
/// apart; the actions [`CardMetrics::gap`] under the text.
fn fill_lines<'a, M: 'a>(
    spec: EmptyState<'a, M>,
    style: CardStyle,
    metrics: CardMetrics,
) -> Column<Element<'a, M>> {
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
        .push(line(spec.heading, metrics.title_size, style.ink));
    if let Some(hint) = spec.hint {
        column = column.push(line(hint, metrics.body_size, style.caption));
    }
    if !spec.actions.is_empty() {
        let lead = (metrics.gap - metrics.empty_title_gap).max(0.0);
        column = column.push(actions_row(spec.actions, lead, metrics));
    }
    column
}

/// Lines as wide as their text in a block centred across the width: the
/// hint [`CardMetrics::empty_title_gap`] under the title, the actions
/// [`CardMetrics::gap`] under the text.
fn block_lines<'a, M: 'a>(
    spec: EmptyState<'a, M>,
    style: CardStyle,
    metrics: CardMetrics,
) -> Column<Element<'a, M>> {
    let mut column = Column::<Element<'a, M>>::new()
        .align_x(Alignment::Center)
        .push(
            text(spec.heading)
                .size(metrics.title_size)
                .color(style.ink)
                .boxed(),
        );
    if let Some(hint) = spec.hint {
        column = column.push(
            container(
                text(hint)
                    .size(metrics.body_size)
                    .color(style.caption)
                    .wrapping(Wrapping::Word),
            )
            .padding(Padding {
                top: metrics.empty_title_gap,
                ..Padding::ZERO
            })
            .boxed(),
        );
    }
    if !spec.actions.is_empty() {
        column = column.push(actions_row(spec.actions, metrics.gap, metrics));
    }
    column
}

/// `actions` in a row [`CardMetrics::gap`] apart, `lead` below what is
/// above them.
fn actions_row<'a, M: 'a>(
    actions: Vec<Element<'a, M>>,
    lead: f32,
    metrics: CardMetrics,
) -> Element<'a, M> {
    let mut row = Row::<Element<'a, M>>::new().spacing(metrics.gap);
    for action in actions {
        row = row.push(action);
    }
    container(row)
        .padding(Padding {
            top: lead,
            ..Padding::ZERO
        })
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
