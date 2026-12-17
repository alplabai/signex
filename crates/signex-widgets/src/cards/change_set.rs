//! The change set: one row per change a turn made, each a kind mark, its
//! label and the two answers (Keep / Undo, or Keep removed / Restore). A
//! change with no evidence is Unverified: its label takes the warning ink
//! and a `!` stands before it. The kind and the warning are told by shape as
//! well as by colour ([`Glyph`]). A row given a message
//! ([`ChangeRow::on_press`]) can itself be pressed, as to select or jump
//! to the change.

use std::rc::Rc;

use iced::widget::text::{Ellipsis, Wrapping};
use iced::widget::{Column, Row, Space, container};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow, Theme, Widget};
use signex_types::theme::ThemeTokens;

use super::glyph::{Glyph, glyph};
use super::{
    ButtonFace, ButtonFaces, CardMetrics, CardStyle, answer_row, framed, label_button, soft_over,
};
use crate::theme_ext::HAIRLINE;
use crate::{Label, button, text};

/// Side of the glyph inside a kind mark, relative to the mark.
const GLYPH_RATIO: f32 = 0.75;

/// What a change did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Changed,
    Removed,
}

impl ChangeKind {
    /// The glyph of the kind's mark: `+`, `~`, `−`.
    pub fn glyph(self) -> Glyph {
        match self {
            Self::Added => Glyph::Plus,
            Self::Changed => Glyph::Tilde,
            Self::Removed => Glyph::Minus,
        }
    }
}

/// One change. Built with [`ChangeRow::new`].
pub struct ChangeRow<'a, M> {
    pub kind: ChangeKind,
    pub label: Label<'a>,
    /// Shown without evidence: a `!` and the warning ink.
    pub unverified: bool,
    /// "Keep" (or "Keep removed") and its message.
    pub keep: (Label<'a>, M),
    /// "Undo" (or "Restore") and its message.
    pub undo: (Label<'a>, M),
    /// Sent when the row itself, not one of its buttons, is pressed. Set
    /// with [`ChangeRow::on_press`]; without it the row cannot be pressed.
    pub on_press: Option<M>,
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
            on_press: None,
        }
    }

    pub fn unverified(mut self, unverified: bool) -> Self {
        self.unverified = unverified;
        self
    }

    /// Makes the row pressable: a press on it, outside its Keep and Undo
    /// buttons, sends `message`. The row then shows the secondary button
    /// face while hovered or pressed.
    pub fn on_press(mut self, message: M) -> Self {
        self.on_press = Some(message);
        self
    }

    /// The glyphs the row draws, in order: the kind's, then `!` when
    /// unverified. The view draws exactly these.
    pub fn glyphs(&self) -> Vec<Glyph> {
        let mut glyphs = vec![self.kind.glyph()];
        if self.unverified {
            glyphs.push(Glyph::Bang);
        }
        glyphs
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

/// A kind mark: the kind's glyph in its colour on a square tinted with it.
fn mark<'a, M: 'a>(kind: ChangeKind, style: CardStyle, metrics: CardMetrics) -> Element<'a, M> {
    let color = style.kind_color(kind);
    let tint = soft_over(color, style.fill);
    let radius = metrics.small_radius / 2.0;
    container(glyph(kind.glyph(), metrics.mark * GLYPH_RATIO, color))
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
    let mut line: Row<Element<'a, M>> = Row::new()
        .spacing(metrics.gap)
        .align_y(Alignment::Center)
        .width(Length::Fill);
    for g in change.glyphs() {
        line = line.push(match g {
            Glyph::Bang => glyph(g, metrics.body_size, style.warn),
            _ => mark(change.kind, style, metrics),
        });
    }
    let (keep, keep_message) = change.keep;
    let (undo, undo_message) = change.undo;
    line = line
        .push(
            text(change.label)
                .size(metrics.body_size)
                .color(style.change_ink(change.unverified))
                .wrapping(Wrapping::None)
                .ellipsis(Ellipsis::End)
                .width(Length::Fill)
                .boxed(),
        )
        .push(
            answer_row(
                vec![
                    label_button(keep, &faces.secondary, keep_message, metrics),
                    label_button(undo, &faces.secondary, undo_message, metrics),
                ],
                metrics.gap,
            )
            .boxed(),
        );
    line.boxed()
}

/// `content` as a row of a list. With `on_press` it is a button without
/// padding that sends it: bare at rest, like a row without one, and in
/// `face` while hovered or pressed. A press on a button inside the row
/// sends that button's message only, as the inner button takes the press
/// first.
/// Without `on_press` it is `content` itself. Generic over the renderer so
/// a test presses it headless.
pub(super) fn pressable_row<'a, M, R>(
    content: Element<'a, M, Theme, R>,
    on_press: Option<M>,
    face: &ButtonFace,
) -> Element<'a, M, Theme, R>
where
    M: Clone + 'a,
    R: iced::advanced::Renderer + 'a,
{
    let Some(message) = on_press else {
        return content;
    };
    let face = Rc::clone(face);
    button(content)
        .padding(Padding::ZERO)
        .on_press(message)
        .style(move |theme: &Theme, status| {
            let look = face(theme, status);
            match status {
                button::Status::Hovered | button::Status::Pressed => look,
                button::Status::Active | button::Status::Disabled => button::Style {
                    background: None,
                    border: Border::default(),
                    shadow: Shadow::default(),
                    ..look
                },
            }
        })
        .boxed()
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
    for (i, mut change) in changes.into_iter().enumerate() {
        if i > 0 {
            list = list.push(divider(style.edge));
        }
        let on_press = change.on_press.take();
        let line = container(row(change, faces, style, metrics))
            .padding(Padding::from([metrics.gap / 2.0, 0.0]))
            .boxed();
        list = list.push(pressable_row(line, on_press, &faces.secondary));
    }
    framed(
        list.boxed(),
        (style.fill, style.edge),
        Padding::from([metrics.gap / 2.0, metrics.pad_h]),
        metrics.radius,
    )
}
