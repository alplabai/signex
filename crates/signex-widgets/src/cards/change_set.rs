//! The change set: one row per change a turn made, each a kind mark, its
//! label and the two answers (Keep / Undo, or Keep removed / Restore). A
//! change with no evidence is Unverified and its label takes the warning
//! ink.

use iced::widget::text::{Ellipsis, Wrapping};
use iced::widget::{Column, Row, Space, container};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Theme, Widget};
use signex_types::theme::ThemeTokens;

use super::{ButtonFaces, CardMetrics, CardStyle, button_row, framed, label_button, soft_over};
use crate::theme_ext::HAIRLINE;
use crate::{Label, text};

/// Side of the dot inside a kind mark, relative to the mark.
const DOT_RATIO: f32 = 0.375;

/// What a change did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Changed,
    Removed,
}

/// One change. Built with [`ChangeRow::new`].
pub struct ChangeRow<'a, M> {
    pub kind: ChangeKind,
    pub label: Label<'a>,
    /// Shown without evidence: the label takes the warning ink.
    pub unverified: bool,
    /// "Keep" (or "Keep removed") and its message.
    pub keep: (Label<'a>, M),
    /// "Undo" (or "Restore") and its message.
    pub undo: (Label<'a>, M),
}

impl<'a, M> ChangeRow<'a, M> {
    pub fn new(
        kind: ChangeKind,
        label: impl Into<Label<'a>>,
        keep: (Label<'a>, M),
        undo: (Label<'a>, M),
    ) -> Self {
        Self {
            kind,
            label: label.into(),
            unverified: false,
            keep,
            undo,
        }
    }

    pub fn unverified(mut self, unverified: bool) -> Self {
        self.unverified = unverified;
        self
    }
}

impl CardStyle {
    /// The colour of a kind mark.
    pub fn kind_color(&self, kind: ChangeKind) -> Color {
        match kind {
            ChangeKind::Added => self.ok,
            ChangeKind::Changed => self.info,
            ChangeKind::Removed => self.err,
        }
    }

    /// Ink of a change's label.
    pub fn change_ink(&self, unverified: bool) -> Color {
        if unverified { self.warn } else { self.ink }
    }
}

/// A kind mark: a square tinted with the kind's colour, a dot of it inside.
fn mark<'a, M: 'a>(kind: ChangeKind, style: CardStyle, metrics: CardMetrics) -> Element<'a, M> {
    let color = style.kind_color(kind);
    let tint = soft_over(color, style.fill);
    let dot_side = metrics.mark * DOT_RATIO;
    let dot = container(Space::new())
        .width(dot_side)
        .height(dot_side)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(color)),
            border: Border {
                radius: (dot_side / 2.0).into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let radius = metrics.small_radius / 2.0;
    container(dot)
        .width(metrics.mark)
        .height(metrics.mark)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(tint)),
            border: Border {
                radius: radius.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

fn row<'a, M: Clone + 'a>(
    change: ChangeRow<'a, M>,
    faces: &ButtonFaces,
    style: CardStyle,
    metrics: CardMetrics,
) -> Element<'a, M> {
    let (keep, keep_message) = change.keep;
    let (undo, undo_message) = change.undo;
    let line: Row<Element<'a, M>> = Row::new()
        .spacing(metrics.gap)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .push(mark(change.kind, style, metrics))
        .push(
            text(change.label)
                .size(metrics.body_size)
                .color(style.change_ink(change.unverified))
                .wrapping(Wrapping::None)
                .ellipsis(Ellipsis::End)
                .width(Length::Fill)
                .boxed(),
        )
        .push(button_row(
            vec![
                label_button(keep, &faces.secondary, keep_message, metrics),
                label_button(undo, &faces.secondary, undo_message, metrics),
            ],
            metrics,
        ));
    line.boxed()
}

/// A hairline between two rows.
fn divider<'a, M: 'a>(color: Color) -> Element<'a, M> {
    container(Space::new())
        .width(Length::Fill)
        .height(HAIRLINE)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(color)),
            ..container::Style::default()
        })
        .boxed()
}

/// The change set: its rows in one card, a hairline between two rows.
/// Sizes derive from `body`, the body text size.
pub fn change_set<'a, M: Clone + 'a>(
    changes: Vec<ChangeRow<'a, M>>,
    faces: &ButtonFaces,
    tokens: &ThemeTokens,
    body: f32,
) -> Element<'a, M> {
    let style = CardStyle::from_tokens(tokens);
    let metrics = CardMetrics::from_text_size(body);
    let mut list: Column<Element<'a, M>> = Column::new().width(Length::Fill);
    for (i, change) in changes.into_iter().enumerate() {
        if i > 0 {
            list = list.push(divider(style.edge));
        }
        list = list.push(
            container(row(change, faces, style, metrics))
                .padding(Padding::from([metrics.gap / 2.0, 0.0]))
                .boxed(),
        );
    }
    framed(
        list.boxed(),
        (style.fill, style.edge),
        Padding::from([metrics.gap / 2.0, metrics.pad]),
        metrics.radius,
    )
}
