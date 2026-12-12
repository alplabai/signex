//! Cards and the prompts built on them: a [`card`] container, an
//! [`approval_card`], a labelled two-press [`stop_control`], a change-set
//! list ([`change_set`]) and the [`empty_state`] / [`loading_skeleton`] of a
//! panel.
//!
//! Stateless: the caller owns every state (the Stop stage, which changes are
//! listed) and maps each press to a message. Every length is an em of the
//! body text size ([`CardMetrics`]); colours are Graphite tokens
//! ([`CardStyle`]). Text comes from the caller as [`Label`]s, so the panel
//! that uses a card owns its words. The buttons take their faces from the
//! caller ([`ButtonFaces`]), so they look like every other button of the
//! app rather than a copy of it.

mod approval;
mod change_set;
mod panel_state;
mod stop;

use std::rc::Rc;

use iced::font::Weight;
use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, container};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Theme, Widget};
use signex_types::theme::ThemeTokens;

use crate::theme_ext::{self, DEFAULT_BASE_SIZE, HAIRLINE, Radii, SOFT_TINT_ALPHA, TypeScale};
use crate::{Label, button, text, ui_font};

pub use approval::{ApprovalCard, approval_card};
pub use change_set::{ChangeKind, ChangeRow, change_set};
pub use panel_state::{SKELETON_BARS, empty_state, loading_skeleton};
pub use stop::{StopControl, StopStage, stop_control};

// Graphite card sizes at a 12 px body, kept as ratios of the body size.
const PAD_EM: f32 = 10.0 / 12.0;
const GAP_EM: f32 = 6.0 / 12.0;
const INSET_PAD_V_EM: f32 = 6.0 / 12.0;
const INSET_PAD_H_EM: f32 = 10.0 / 12.0;
const BUTTON_HEIGHT_EM: f32 = 24.0 / 12.0;
const BUTTON_PAD_H_EM: f32 = 10.0 / 12.0;
const MARK_EM: f32 = 16.0 / 12.0;
const BAR_HEIGHT_EM: f32 = 8.0 / 12.0;

/// Sizes of a card and of what is in it, derived from the body text size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardMetrics {
    pub body_size: f32,
    pub title_size: f32,
    pub caption_size: f32,
    /// Padding inside a card.
    pub pad: f32,
    /// Gap between the lines of a card and between its buttons.
    pub gap: f32,
    /// Padding of an inset box (the command of an approval card).
    pub inset_pad_v: f32,
    pub inset_pad_h: f32,
    pub radius: f32,
    /// Radius of an inset box, a button and a change mark.
    pub small_radius: f32,
    /// Height of a card button (`.btn.sm`).
    pub button_height: f32,
    pub button_pad_h: f32,
    /// Side of a change-set kind mark.
    pub mark: f32,
    /// Height of a loading-skeleton bar.
    pub bar_height: f32,
}

impl CardMetrics {
    /// Every size from `body`, the body text size of the type scale.
    pub fn from_text_size(body: f32) -> Self {
        let scale = TypeScale::from_base(body);
        let em = |px: f32| body * px / DEFAULT_BASE_SIZE;
        Self {
            body_size: scale.body,
            title_size: scale.label,
            caption_size: scale.caption,
            pad: body * PAD_EM,
            gap: body * GAP_EM,
            inset_pad_v: body * INSET_PAD_V_EM,
            inset_pad_h: body * INSET_PAD_H_EM,
            radius: em(Radii::GRAPHITE.card),
            small_radius: em(Radii::GRAPHITE.small),
            button_height: body * BUTTON_HEIGHT_EM,
            button_pad_h: body * BUTTON_PAD_H_EM,
            mark: body * MARK_EM,
            bar_height: body * BAR_HEIGHT_EM,
        }
    }
}

/// What a card says by its colour: nothing, a question that needs a person
/// (an approval), or a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CardTone {
    #[default]
    Neutral,
    Warn,
    Err,
}

/// Colours of cards, from the theme's tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardStyle {
    pub fill: Color,
    pub edge: Color,
    pub ink: Color,
    pub caption: Color,
    /// Fill of an inset box and of a loading bar's track.
    pub inset: Color,
    pub inset_edge: Color,
    /// A loading-skeleton bar.
    pub bar: Color,
    pub ok: Color,
    pub info: Color,
    pub warn: Color,
    pub err: Color,
}

impl CardStyle {
    /// Colours from the theme; an extended token a theme leaves unset falls
    /// back to the nearest base token.
    pub fn from_tokens(tokens: &ThemeTokens) -> Self {
        let ext = &tokens.extended;
        let or =
            |c: Option<signex_types::theme::Color>, base| theme_ext::to_color(&c.unwrap_or(base));
        Self {
            fill: or(ext.field, tokens.panel_bg),
            edge: theme_ext::border_color(tokens),
            ink: theme_ext::text_primary(tokens),
            caption: theme_ext::ink3(tokens),
            inset: theme_ext::to_color(&tokens.panel_bg),
            inset_edge: theme_ext::border_color(tokens),
            bar: theme_ext::chip_neutral(tokens),
            ok: theme_ext::success_color(tokens),
            info: or(ext.info, tokens.accent),
            warn: theme_ext::warning_color(tokens),
            err: theme_ext::error_color(tokens),
        }
    }

    /// The status colour of `tone`, if it has one.
    pub fn tone_color(&self, tone: CardTone) -> Option<Color> {
        match tone {
            CardTone::Neutral => None,
            CardTone::Warn => Some(self.warn),
            CardTone::Err => Some(self.err),
        }
    }

    /// Fill and edge of a card in `tone`: the status colour edges it and
    /// tints its fill.
    pub fn surface(&self, tone: CardTone) -> (Color, Color) {
        match self.tone_color(tone) {
            None => (self.fill, self.edge),
            Some(status) => (soft_over(status, self.fill), status),
        }
    }

    /// Ink of a card's title in `tone`: the status colour, kept readable on
    /// the tinted fill.
    pub fn title_ink(&self, tone: CardTone) -> Color {
        match self.tone_color(tone) {
            None => self.ink,
            Some(status) => theme_ext::keep_readable_on(status, self.surface(tone).0),
        }
    }
}

/// `status` at [`SOFT_TINT_ALPHA`] laid over `base`, as an opaque colour.
fn soft_over(status: Color, base: Color) -> Color {
    let a = SOFT_TINT_ALPHA;
    Color {
        r: status.r * a + base.r * (1.0 - a),
        g: status.g * a + base.g * (1.0 - a),
        b: status.b * a + base.b * (1.0 - a),
        a: 1.0,
    }
}

/// The style of a button, as the app draws one.
pub type ButtonFace = Rc<dyn Fn(&Theme, button::Status) -> button::Style>;

/// The button faces cards use, given by the caller from the app's own
/// button kit, so a card button is the same button as everywhere else.
#[derive(Clone)]
pub struct ButtonFaces {
    /// The one primary action of a card (Allow once).
    pub primary: ButtonFace,
    /// Every other action (Allow for this session, Deny, Keep, Undo).
    pub secondary: ButtonFace,
    /// A stop or other destructive action.
    pub danger: ButtonFace,
}

impl std::fmt::Debug for ButtonFaces {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ButtonFaces")
    }
}

/// A card button of `face` with `content`, as tall as `.btn.sm`.
fn card_button<'a, M: Clone + 'a>(
    content: Element<'a, M>,
    face: &ButtonFace,
    on_press: M,
    metrics: CardMetrics,
) -> Element<'a, M> {
    let face = Rc::clone(face);
    button(
        container(content)
            .height(Length::Fill)
            .align_y(Alignment::Center),
    )
    .height(metrics.button_height)
    .padding(Padding::from([0.0, metrics.button_pad_h]))
    .on_press(on_press)
    .style(move |theme: &Theme, status| face(theme, status))
    .boxed()
}

/// A card button whose content is `label` at the body size.
fn label_button<'a, M: Clone + 'a>(
    label: Label<'a>,
    face: &ButtonFace,
    on_press: M,
    metrics: CardMetrics,
) -> Element<'a, M> {
    let content = text(label)
        .size(metrics.body_size)
        .wrapping(Wrapping::None)
        .boxed();
    card_button(content, face, on_press, metrics)
}

/// A card: `content` on the card fill with a hairline edge, both in the
/// colour of `tone`. Every row of the cards here is one.
pub fn card<'a, M: 'a>(
    content: Element<'a, M>,
    tone: CardTone,
    tokens: &ThemeTokens,
    body: f32,
) -> Element<'a, M> {
    let style = CardStyle::from_tokens(tokens);
    let metrics = CardMetrics::from_text_size(body);
    framed(content, style.surface(tone), metrics.pad, metrics.radius)
}

/// `content` in a box of `(fill, edge)`.
fn framed<'a, M: 'a>(
    content: Element<'a, M>,
    (fill, edge): (Color, Color),
    padding: impl Into<Padding>,
    radius: f32,
) -> Element<'a, M> {
    container(content)
        .padding(padding)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                color: edge,
                width: HAIRLINE,
                radius: radius.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// A card title at the label size and medium weight, in `ink`.
fn title<'a, M: 'a>(label: Label<'a>, ink: Color, metrics: CardMetrics) -> Element<'a, M> {
    text(label)
        .size(metrics.title_size)
        .font(ui_font::at(Weight::Semibold))
        .color(ink)
        .width(Length::Fill)
        .boxed()
}

/// A row of buttons, `gap` apart.
fn button_row<'a, M: 'a>(buttons: Vec<Element<'a, M>>, metrics: CardMetrics) -> Element<'a, M> {
    let mut row: Row<Element<'a, M>> = Row::new().spacing(metrics.gap).align_y(Alignment::Center);
    for b in buttons {
        row = row.push(b);
    }
    row.boxed()
}

/// Lines of a card, `gap` apart.
fn lines<'a, M: 'a>(items: Vec<Element<'a, M>>, metrics: CardMetrics) -> Element<'a, M> {
    let mut column: Column<Element<'a, M>> = Column::new().spacing(metrics.gap).width(Length::Fill);
    for item in items {
        column = column.push(item);
    }
    column.boxed()
}

#[cfg(test)]
mod tests;
