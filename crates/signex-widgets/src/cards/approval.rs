//! The approval card: what a tool call would do, the full command it would
//! run, and the person's answer. A command is shown whole: it wraps in the
//! chrome's mono face and is never cut, so what is allowed is what was read.

use iced::alignment::Horizontal;
use iced::widget::Row;
use iced::widget::text::Wrapping;
use iced::{Alignment, Element, Font, Length, Padding, Theme, Widget};
use signex_types::theme::ThemeTokens;

use super::{
    ButtonFaces, CardMetrics, CardStyle, CardTone, answer_row, framed, label_button, lines, title,
};
use crate::{Label, text, ui_font};

/// One approval: built with [`ApprovalCard::new`], then the answers the
/// caller offers.
pub struct ApprovalCard<'a, M> {
    /// What would happen ("Write to the library sensor-hub.snxlib?").
    pub title: Label<'a>,
    /// A glyph before the title (the shield), drawn by the caller.
    pub glyph: Option<Element<'a, M>>,
    /// What the change does, in a line or two.
    pub note: Option<Label<'a>>,
    /// The words before the command ("Would run").
    pub command_lead: Label<'a>,
    /// The command, whole.
    pub command: Label<'a>,
    /// "Allow once" and its message.
    pub allow_once: (Label<'a>, M),
    /// "Allow for this session" and its message; `None` where every call
    /// is asked (a library write), so the button is not shown.
    pub allow_for_session: Option<(Label<'a>, M)>,
    /// "Deny" and its message.
    pub deny: (Label<'a>, M),
}

/// The face an answer button takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswerFace {
    Primary,
    Secondary,
}

/// One answer button, as the card draws it.
#[derive(Debug, Clone)]
pub struct Answer<'a, M> {
    pub label: Label<'a>,
    pub message: M,
    pub face: AnswerFace,
}

impl<'a, M: Clone> ApprovalCard<'a, M> {
    pub fn new(
        title: impl Into<Label<'a>>,
        command_lead: impl Into<Label<'a>>,
        command: impl Into<Label<'a>>,
        allow_once: (Label<'a>, M),
        deny: (Label<'a>, M),
    ) -> Self {
        Self {
            title: title.into(),
            glyph: None,
            note: None,
            command_lead: command_lead.into(),
            command: command.into(),
            allow_once,
            allow_for_session: None,
            deny,
        }
    }

    pub fn glyph(mut self, glyph: Element<'a, M>) -> Self {
        self.glyph = Some(glyph);
        self
    }

    pub fn note(mut self, note: impl Into<Label<'a>>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// Offer "Allow for this session" (a tool call; never a library write).
    pub fn allow_for_session(mut self, label: impl Into<Label<'a>>, message: M) -> Self {
        self.allow_for_session = Some((label.into(), message));
        self
    }

    /// The answer buttons the card draws, in order: Allow once (primary),
    /// Allow for this session when offered, Deny. The view draws exactly
    /// these.
    pub fn answers(&self) -> Vec<Answer<'a, M>> {
        let answer = |(label, message): &(Label<'a>, M), face| Answer {
            label: label.clone(),
            message: message.clone(),
            face,
        };
        let mut answers = vec![answer(&self.allow_once, AnswerFace::Primary)];
        if let Some(session) = &self.allow_for_session {
            answers.push(answer(session, AnswerFace::Secondary));
        }
        answers.push(answer(&self.deny, AnswerFace::Secondary));
        answers
    }
}

/// The face, wrapping and width of a command: the chrome's mono, wrapping
/// at a word or, inside a long word, at any glyph, across the whole box;
/// never cut.
pub(super) fn command_look() -> (Font, Wrapping, Length) {
    (ui_font::mono(), Wrapping::WordOrGlyph, Length::Fill)
}

/// The command box an approval card draws: `lead` ("Would run") in the
/// caption ink, then `command` whole in the chrome's mono, wrapping at a
/// word or inside a long word at any glyph and never cut, in an inset box
/// (the field fill, the border edge, the small radius). Colours come from
/// `style` ([`CardStyle::from_tokens`]) and sizes from `metrics`
/// ([`CardMetrics::from_text_size`]), so a card of the caller's own shows
/// a command exactly as [`approval_card`] does.
pub fn command_box<'a, M: 'a>(
    lead: Label<'a>,
    command: Label<'a>,
    style: CardStyle,
    metrics: CardMetrics,
) -> Element<'a, M> {
    let (font, wrapping, width) = command_look();
    let line: Row<Element<'a, M>> = Row::new()
        .spacing(metrics.gap)
        .align_y(Alignment::Start)
        .push(
            text(lead)
                .size(metrics.body_size)
                .color(style.caption)
                .wrapping(Wrapping::None)
                .boxed(),
        )
        .push(
            text(command)
                .size(metrics.body_size)
                .font(font)
                .color(style.ink)
                .wrapping(wrapping)
                .width(width)
                .boxed(),
        );
    framed(
        line.boxed(),
        (style.inset, style.edge),
        Padding::from([metrics.inset_pad_v, metrics.inset_pad_h]),
        metrics.small_radius,
    )
}

/// An approval card in the warning tone. Sizes derive from `body`, the
/// body text size; `faces` are the app's button faces. The card is
/// [`approval_card_framed`] around [`approval_card_body`] and
/// [`approval_answer_row`].
pub fn approval_card<'a, M: Clone + 'a>(
    card: ApprovalCard<'a, M>,
    faces: &ButtonFaces,
    tokens: &ThemeTokens,
    body: f32,
) -> Element<'a, M> {
    let row = approval_answer_row(&card, faces, body);
    let content = approval_card_body(card, tokens, body);
    approval_card_framed(content, row, tokens, body)
}

/// The answer buttons of `card`, in one row that wraps, as the card draws
/// them at its foot. Take the row before [`approval_card_body`], which
/// consumes the card.
pub fn approval_answer_row<'a, M: Clone + 'a>(
    card: &ApprovalCard<'a, M>,
    faces: &ButtonFaces,
    body: f32,
) -> Element<'a, M> {
    let metrics = CardMetrics::from_text_size(body);
    let buttons = card
        .answers()
        .into_iter()
        .map(|answer| {
            let face = match answer.face {
                AnswerFace::Primary => &faces.primary,
                AnswerFace::Secondary => &faces.secondary,
            };
            label_button(answer.label, face, answer.message, metrics)
        })
        .collect();
    answer_row(buttons, metrics.gap).boxed()
}

/// The card's frame in the warning tone around `content` with `row` at its
/// foot. An extension that scrolls a tall card's content passes that
/// scrollable as `content`, so the answers stay in view.
pub fn approval_card_framed<'a, M: 'a, R: iced::advanced::Renderer + 'a>(
    content: Element<'a, M, Theme, R>,
    row: Element<'a, M, Theme, R>,
    tokens: &ThemeTokens,
    body: f32,
) -> Element<'a, M, Theme, R> {
    let style = CardStyle::from_tokens(tokens);
    let metrics = CardMetrics::from_text_size(body);
    framed(
        lines(vec![content, row], metrics),
        style.surface(CardTone::Warn),
        metrics.card_padding(),
        metrics.radius,
    )
}

/// The card's content above its answers: the title with its glyph, the
/// note and the command box, unframed. It consumes `card`: take
/// [`approval_answer_row`] first.
pub fn approval_card_body<'a, M: 'a>(
    card: ApprovalCard<'a, M>,
    tokens: &ThemeTokens,
    body: f32,
) -> Element<'a, M> {
    let style = CardStyle::from_tokens(tokens);
    let metrics = CardMetrics::from_text_size(body);
    let tone = CardTone::Warn;
    let mut head: Row<Element<'a, M>> = Row::new().spacing(metrics.gap).align_y(Alignment::Center);
    if let Some(glyph) = card.glyph {
        head = head.push(glyph);
    }
    head = head.push(title(
        card.title,
        style.title_ink(tone),
        Horizontal::Left,
        metrics,
    ));

    let mut items: Vec<Element<'a, M>> = vec![head.boxed()];
    if let Some(note) = card.note {
        items.push(
            text(note)
                .size(metrics.body_size)
                .color(style.ink)
                .width(Length::Fill)
                .boxed(),
        );
    }
    items.push(command_box(card.command_lead, card.command, style, metrics));
    lines(items, metrics)
}
