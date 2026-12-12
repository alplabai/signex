//! The approval card: what a tool call would do, the full command it would
//! run, and the person's answer. A command is shown whole: it wraps in the
//! chrome's mono face and is never cut, so what is allowed is what was read.

use iced::widget::Row;
use iced::widget::text::Wrapping;
use iced::{Alignment, Element, Font, Length, Padding, Widget};
use signex_types::theme::ThemeTokens;

use super::{
    ButtonFaces, CardMetrics, CardStyle, CardTone, button_row, framed, label_button, lines, title,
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

impl<'a, M> ApprovalCard<'a, M> {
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

    /// The answers shown, in order: allow once (primary), allow for this
    /// session when offered, deny.
    pub fn answer_count(&self) -> usize {
        2 + usize::from(self.allow_for_session.is_some())
    }
}

/// The face and wrapping of a command: the chrome's mono, wrapping at a
/// word or, inside a long word, at any glyph; never cut.
pub(super) fn command_look() -> (Font, Wrapping) {
    (ui_font::mono(), Wrapping::WordOrGlyph)
}

/// The command box: the lead in the caption ink, then the command in mono,
/// wrapping anywhere it must and never cut.
fn command_box<'a, M: 'a>(
    lead: Label<'a>,
    command: Label<'a>,
    style: CardStyle,
    metrics: CardMetrics,
) -> Element<'a, M> {
    let (font, wrapping) = command_look();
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
                .width(Length::Fill)
                .boxed(),
        );
    framed(
        line.boxed(),
        (style.inset, style.inset_edge),
        Padding::from([metrics.inset_pad_v, metrics.inset_pad_h]),
        metrics.small_radius,
    )
}

/// An approval card in the warning tone. Sizes derive from `body`, the
/// body text size; `faces` are the app's button faces.
pub fn approval_card<'a, M: Clone + 'a>(
    card: ApprovalCard<'a, M>,
    faces: &ButtonFaces,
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
    head = head.push(title(card.title, style.title_ink(tone), metrics));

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

    let (once, once_message) = card.allow_once;
    let mut buttons = vec![label_button(once, &faces.primary, once_message, metrics)];
    if let Some((session, message)) = card.allow_for_session {
        buttons.push(label_button(session, &faces.secondary, message, metrics));
    }
    let (deny, deny_message) = card.deny;
    buttons.push(label_button(deny, &faces.secondary, deny_message, metrics));
    items.push(button_row(buttons, metrics));

    framed(
        lines(items, metrics),
        style.surface(tone),
        metrics.pad,
        metrics.radius,
    )
}
