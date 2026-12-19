//! The neutral headed card: a question that needs a person, drawn without
//! a status colour. A header band carries a glyph and the title, the body
//! below it is the caller's, and the actions sit in a row at the foot.
//!
//! Only the frame is neutral: what the caller puts in the body keeps its
//! own colours, and the card grows to fit it, so a warning in the body is
//! shown whole.

use iced::font::Weight;
use iced::widget::{Column, Row, Space, container};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Theme, Widget};
use signex_types::theme::ThemeTokens;

use super::{answer_row, framed};
use crate::theme_ext::{self, HAIRLINE, Radii};
use crate::{Label, text, ui_font};

// Sizes at a 12 px body, kept as ratios of the body size.
const HEAD_PAD_V_EM: f32 = 9.0 / 12.0;
/// 12 px at a 12 px body: one em.
const SIDE_PAD_EM: f32 = 1.0;
const HEAD_GAP_EM: f32 = 7.0 / 12.0;
const BODY_PAD_V_EM: f32 = 8.0 / 12.0;
const ACTION_GAP_EM: f32 = 6.0 / 12.0;
const FOOT_PAD_BOTTOM_EM: f32 = 11.0 / 12.0;

/// One headed card: built with [`HeadedCard::new`], then the glyph and the
/// actions the caller offers.
pub struct HeadedCard<'a, M> {
    /// What is asked ("Add the part to your library?").
    pub title: Label<'a>,
    /// A glyph before the title (the shield), drawn by the caller.
    pub glyph: Option<Element<'a, M>>,
    /// What the card says under its header, drawn by the caller.
    pub body: Element<'a, M>,
    /// The action buttons, in order; [`super::card_button`] draws them as
    /// every other card does.
    pub actions: Vec<Element<'a, M>>,
}

impl<'a, M> HeadedCard<'a, M> {
    /// A card asking `title` with `body` under its header, and no glyph or
    /// actions yet.
    pub fn new(title: impl Into<Label<'a>>, body: Element<'a, M>) -> Self {
        Self {
            title: title.into(),
            glyph: None,
            body,
            actions: Vec::new(),
        }
    }

    /// Draw `glyph` before the title.
    pub fn glyph(mut self, glyph: Element<'a, M>) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// Add an action after the ones already given.
    pub fn action(mut self, action: Element<'a, M>) -> Self {
        self.actions.push(action);
        self
    }
}

/// Colours of a headed card, from the theme's tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadedCardStyle {
    /// The card fill: the panel fill.
    pub fill: Color,
    /// The card edge: `line_strong`, or the border where a theme leaves it
    /// unset.
    pub edge: Color,
    /// The header band: the chrome fill (`toolbar_bg`).
    pub band: Color,
    /// The line under the header: `line_soft`, or the border where a theme
    /// leaves it unset.
    pub rule: Color,
    /// The title ink.
    pub ink: Color,
}

impl HeadedCardStyle {
    /// The colours of the card in `tokens`' theme.
    pub fn from_tokens(tokens: &ThemeTokens) -> Self {
        let ext = &tokens.extended;
        let or = |c: Option<signex_types::theme::Color>| {
            c.map_or(theme_ext::border_color(tokens), |c| theme_ext::to_color(&c))
        };
        Self {
            fill: theme_ext::to_color(&tokens.panel_bg),
            edge: or(ext.line_strong),
            band: theme_ext::to_color(&tokens.toolbar_bg),
            rule: or(ext.line_soft),
            ink: theme_ext::text_primary(tokens),
        }
    }
}

/// Sizes of a headed card, derived from the body text size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadedCardMetrics {
    /// The title size: the type scale's body size.
    pub text_size: f32,
    /// The card radius: the design token.
    pub radius: f32,
    /// Padding of the header band (9 12 at a 12 px body).
    pub head_padding: Padding,
    /// Gap between the glyph and the title.
    pub head_gap: f32,
    /// Padding of the body (8 12 at a 12 px body).
    pub body_padding: Padding,
    /// Gap between the actions.
    pub action_gap: f32,
    /// Padding of the action row (0 12 11 at a 12 px body).
    pub foot_padding: Padding,
}

impl HeadedCardMetrics {
    /// The sizes of the card for a `body` text size in px.
    pub fn from_text_size(body: f32) -> Self {
        let em = |ratio: f32| body * ratio;
        let side = em(SIDE_PAD_EM);
        Self {
            text_size: theme_ext::TypeScale::from_base(body).body,
            radius: Radii::GRAPHITE.card,
            head_padding: Padding::from([em(HEAD_PAD_V_EM), side]),
            head_gap: em(HEAD_GAP_EM),
            body_padding: Padding::from([em(BODY_PAD_V_EM), side]),
            action_gap: em(ACTION_GAP_EM),
            foot_padding: Padding {
                top: 0.0,
                right: side,
                bottom: em(FOOT_PAD_BOTTOM_EM),
                left: side,
            },
        }
    }

    /// Radius of the header band's top corners: the card radius inside its
    /// hairline edge.
    pub fn band_radius(&self) -> f32 {
        (self.radius - HAIRLINE).max(0.0)
    }
}

/// A neutral headed card: a header band on the chrome fill with the glyph
/// and a semibold title, a `line_soft` line under it, the caller's body and
/// the actions, in a `line_strong` edge. Sizes derive from `body`, the body
/// text size. The warning-toned card is [`super::approval_card`].
pub fn headed_card<'a, M: 'a>(
    card: HeadedCard<'a, M>,
    tokens: &ThemeTokens,
    body: f32,
) -> Element<'a, M> {
    let style = HeadedCardStyle::from_tokens(tokens);
    let metrics = HeadedCardMetrics::from_text_size(body);
    let mut head: Row<Element<'a, M>> = Row::new()
        .spacing(metrics.head_gap)
        .align_y(Alignment::Center);
    if let Some(glyph) = card.glyph {
        head = head.push(glyph);
    }
    head = head.push(
        text(card.title)
            .size(metrics.text_size)
            .font(ui_font::at(Weight::Semibold))
            .color(style.ink)
            .width(Length::Fill)
            .boxed(),
    );
    headed_frame(head.boxed(), card.body, card.actions, style, metrics)
}

/// The frame of a headed card around a built `head`, `body` and `actions`.
/// Nothing clips and no text colour is handed down, so the body is drawn
/// whole in its own colours. Generic over the renderer so a test lays it
/// out headless.
pub(crate) fn headed_frame<'a, M: 'a, R: iced::advanced::Renderer + 'a>(
    head: Element<'a, M, Theme, R>,
    body: Element<'a, M, Theme, R>,
    actions: Vec<Element<'a, M, Theme, R>>,
    style: HeadedCardStyle,
    metrics: HeadedCardMetrics,
) -> Element<'a, M, Theme, R> {
    let band_radius = metrics.band_radius();
    let band = container(head)
        .padding(metrics.head_padding)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(style.band)),
            border: Border {
                radius: iced::border::top(band_radius),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed();
    let line: Element<'a, M, Theme, R> = Space::new().width(Length::Fill).height(HAIRLINE).boxed();
    let rule = container(line)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(style.rule)),
            ..container::Style::default()
        })
        .boxed();
    let body = container(body)
        .padding(metrics.body_padding)
        .width(Length::Fill)
        .boxed();

    let mut column: Column<Element<'a, M, Theme, R>> = Column::new()
        .width(Length::Fill)
        .push(band)
        .push(rule)
        .push(body);
    if !actions.is_empty() {
        let row = answer_row(actions, metrics.action_gap).boxed();
        column = column.push(
            container(row)
                .padding(metrics.foot_padding)
                .width(Length::Fill)
                .boxed(),
        );
    }

    framed(
        column.boxed(),
        (style.fill, style.edge),
        HAIRLINE,
        metrics.radius,
    )
}
