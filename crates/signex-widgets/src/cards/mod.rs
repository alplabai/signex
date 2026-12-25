//! Cards and the prompts built on them: a [`card`] container, an
//! [`approval_card`], a neutral [`headed_card`], a labelled two-press
//! [`stop_control`], a change-set list ([`change_set`]) and the
//! [`empty_state`] / [`loading_skeleton`] of a panel.
//!
//! Stateless: the caller owns every state (the Stop stage, which changes are
//! listed) and maps each press to a message. Every padding and gap is an em
//! of the body text size ([`CardMetrics`]); colours are Graphite tokens
//! ([`CardStyle`]). The card is the app kit's card (the panel fill, the
//! border token, the card radius, 12 14 padding at a 12 px body): the kit
//! wraps [`card_with`] ([`CardWidth::Content`], the body ink), [`card_style`],
//! [`card_padding`] and [`dashed_card`], and its empty state wraps
//! [`empty_state_with`] ([`EmptyLayout::Block`]), so there is one card
//! family. Text
//! comes from the caller as [`Label`]s, so the panel that uses a card owns
//! its words. The buttons take their faces from the caller
//! ([`ButtonFaces`]), so they are the app's own buttons.

mod approval;
mod change_groups;
mod change_set;
mod frame;
mod glyph;
mod headed;
mod panel_state;
mod stop;

use std::rc::Rc;

use iced::alignment::Horizontal;
use iced::font::Weight;
use iced::widget::row::Wrapping as WrappingRow;
use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, container};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Theme, Widget};
use signex_types::theme::ThemeTokens;

use crate::theme_ext::{self, HAIRLINE, Radii, SOFT_TINT_ALPHA, TypeScale};
use crate::{Label, button, text, ui_font};

pub use approval::{
    Answer, AnswerFace, ApprovalCard, approval_answer_row, approval_card, approval_card_body,
    approval_card_framed, command_box,
};
pub use change_groups::{ChangeGroup, change_groups};
pub use change_set::{
    ActionOrder, ChangeKind, ChangeRow, ChangeSetOptions, KindMark, change_set, change_set_with,
};
pub use frame::{
    CardOptions, CardWidth, card_padding, card_style, card_with, dashed_card, dashed_outline,
};
pub use glyph::Glyph;
pub use headed::{HeadedCard, HeadedCardMetrics, HeadedCardStyle, headed_card};
pub use panel_state::{
    EMPTY_ALIGN, EmptyLayout, EmptyState, SKELETON_BARS, empty_state, empty_state_with,
    loading_skeleton,
};
pub use stop::{StopControl, StopStage, stop_control};

// The app kit's sizes at a 12 px body (kit/metrics.rs), kept as ratios of
// the body size.
/// 12 px at a 12 px body: one em.
const PAD_V_EM: f32 = 1.0;
const PAD_H_EM: f32 = 14.0 / 12.0;
const GAP_EM: f32 = 6.0 / 12.0;
const INSET_PAD_V_EM: f32 = 6.0 / 12.0;
const INSET_PAD_H_EM: f32 = 10.0 / 12.0;
const BUTTON_HEIGHT_EM: f32 = 24.0 / 12.0;
const BUTTON_PAD_H_EM: f32 = 10.0 / 12.0;
const MARK_EM: f32 = 16.0 / 12.0;
const BAR_HEIGHT_EM: f32 = 8.0 / 12.0;
const EMPTY_PAD_V_EM: f32 = 24.0 / 12.0;
const EMPTY_PAD_H_EM: f32 = 14.0 / 12.0;
const EMPTY_TITLE_GAP_EM: f32 = 4.0 / 12.0;

/// Sizes of a card and of what is in it, derived from the body text size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardMetrics {
    pub body_size: f32,
    pub title_size: f32,
    /// Padding inside a card, above and below.
    pub pad_v: f32,
    /// Padding inside a card, at the sides.
    pub pad_h: f32,
    /// Gap between the lines of a card and between its buttons.
    pub gap: f32,
    /// Padding of an inset box (the command of an approval card).
    pub inset_pad_v: f32,
    pub inset_pad_h: f32,
    /// The card radius: the design token, as the app kit's card draws it.
    pub radius: f32,
    /// Radius of an inset box and a change mark: the small token.
    pub small_radius: f32,
    /// Height of a card button (`.btn.sm`).
    pub button_height: f32,
    pub button_pad_h: f32,
    /// Side of a change-set kind mark.
    pub mark: f32,
    /// Height of a loading-skeleton bar.
    pub bar_height: f32,
    /// Padding of an empty state, above and below.
    pub empty_pad_v: f32,
    /// Padding of an empty state, at the sides.
    pub empty_pad_h: f32,
    /// Gap between an empty state's title and its hint.
    pub empty_title_gap: f32,
}

impl CardMetrics {
    /// Every size from `body`, the body text size of the type scale.
    pub fn from_text_size(body: f32) -> Self {
        let scale = TypeScale::from_base(body);
        let em = |ratio: f32| body * ratio;
        Self {
            body_size: scale.body,
            title_size: scale.label,
            pad_v: em(PAD_V_EM),
            pad_h: em(PAD_H_EM),
            gap: em(GAP_EM),
            inset_pad_v: em(INSET_PAD_V_EM),
            inset_pad_h: em(INSET_PAD_H_EM),
            radius: Radii::GRAPHITE.card,
            small_radius: Radii::GRAPHITE.small,
            button_height: em(BUTTON_HEIGHT_EM),
            button_pad_h: em(BUTTON_PAD_H_EM),
            mark: em(MARK_EM),
            bar_height: em(BAR_HEIGHT_EM),
            empty_pad_v: em(EMPTY_PAD_V_EM),
            empty_pad_h: em(EMPTY_PAD_H_EM),
            empty_title_gap: em(EMPTY_TITLE_GAP_EM),
        }
    }

    /// Padding inside a card.
    pub fn card_padding(&self) -> Padding {
        Padding::from([self.pad_v, self.pad_h])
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
    /// The card fill: the panel fill, as the app kit's card.
    pub fill: Color,
    /// Every edge: a card's, an inset box's and a divider.
    pub edge: Color,
    pub ink: Color,
    pub caption: Color,
    /// Fill of an inset box (the field fill).
    pub inset: Color,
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
            fill: theme_ext::to_color(&tokens.panel_bg),
            edge: theme_ext::border_color(tokens),
            ink: theme_ext::text_primary(tokens),
            caption: theme_ext::ink3(tokens),
            inset: or(ext.field, tokens.panel_bg),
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
    /// Every other action (Allow for this session, Deny, Keep, Undo), and
    /// the hover and pressed look of a pressable change row.
    pub secondary: ButtonFace,
    /// A stop or other destructive action.
    pub danger: ButtonFace,
}

impl std::fmt::Debug for ButtonFaces {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ButtonFaces")
    }
}

/// A card-style action button: `content` centred upright in a button as
/// tall as `.btn.sm`, with the card's side padding. Every button of the
/// cards here is one; a panel that shows a card-style action outside these
/// cards calls it too, so its buttons keep the same look.
///
/// - `content`: what the button shows, usually a `text` at
///   [`CardMetrics::body_size`].
/// - `face`: the variant, one of the caller's [`ButtonFaces`]:
///   `primary` for the one main action, `secondary` for every other,
///   `danger` for a stop or other destructive action.
/// - `on_press`: the message a press sends.
/// - `metrics`: sizes from the body text size; the height is
///   [`CardMetrics::button_height`], the side padding
///   [`CardMetrics::button_pad_h`].
pub fn card_button<'a, M: Clone + 'a>(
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
/// colour of `tone`, across the width. Every row of the cards here is one;
/// [`card_with`] sets the width and the text ink too.
pub fn card<'a, M: 'a>(
    content: Element<'a, M>,
    tone: CardTone,
    tokens: &ThemeTokens,
    body: f32,
) -> Element<'a, M> {
    card_with(content, CardOptions::default().tone(tone), tokens, body)
}

/// `content` in a box of `(fill, edge)`. Generic over the renderer so a
/// test lays it out headless.
fn framed<'a, M: 'a, R: iced::advanced::Renderer + 'a>(
    content: Element<'a, M, Theme, R>,
    (fill, edge): (Color, Color),
    padding: impl Into<Padding>,
    radius: f32,
) -> Element<'a, M, Theme, R> {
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

/// A card title at the label size and semibold weight, in `ink`, set
/// `align` across its width.
fn title<'a, M: 'a>(
    label: Label<'a>,
    ink: Color,
    align: Horizontal,
    metrics: CardMetrics,
) -> Element<'a, M> {
    text(label)
        .size(metrics.title_size)
        .font(ui_font::at(Weight::Semibold))
        .color(ink)
        .align_x(align)
        .width(Length::Fill)
        .boxed()
}

/// Buttons `gap` apart that wrap onto a new line when the card is too
/// narrow, so the last answer (Deny) is never cut off. Generic over the
/// renderer so a test lays it out headless.
pub(crate) fn answer_row<'a, M: 'a, Th: 'a, R: iced::advanced::Renderer + 'a>(
    buttons: Vec<Element<'a, M, Th, R>>,
    gap: f32,
) -> WrappingRow<Element<'a, M, Th, R>> {
    let mut row: Row<Element<'a, M, Th, R>> = Row::new().spacing(gap).align_y(Alignment::Center);
    for b in buttons {
        row = row.push(b);
    }
    row.wrap().vertical_spacing(gap)
}

/// Lines of a card, `gap` apart.
fn lines<'a, M: 'a, R: iced::advanced::Renderer + 'a>(
    items: Vec<Element<'a, M, Theme, R>>,
    metrics: CardMetrics,
) -> Element<'a, M, Theme, R> {
    let mut column: Column<Element<'a, M, Theme, R>> =
        Column::new().spacing(metrics.gap).width(Length::Fill);
    for item in items {
        column = column.push(item);
    }
    column.boxed()
}

#[cfg(test)]
mod tests;
