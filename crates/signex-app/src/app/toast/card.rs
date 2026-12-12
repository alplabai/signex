//! The toast card every toast draws (#3350): a glyph, what happened, a link,
//! an action and a close button, in one of three tones. The surface that
//! shows a card places it; the card itself is data turned into widgets.

use iced::widget::tooltip::Position;
use iced::widget::{Row, container};
use iced::{Alignment, Color, Element, Length, Padding, Widget as _};
use signex_i18n::Localized;
use signex_types::theme::{ThemeId, ThemeTokens};
use signex_widgets::{button, text, tooltip};

use crate::app::Message;
use crate::kit::view_faces;
use crate::styles::tokens::resolve;
use crate::styles::{
    DialogButtonKind, DialogIcon, Radii, Spacing, TypeScale, dialog_button, dialog_button_width,
    dialog_glyph, floating_shadow, ti, tinted_glyph,
};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;
/// Any theme loads the monochrome glyphs; their style tints them.
const GLYPH_THEME: ThemeId = ThemeId::GraphiteDark;

/// The look of a toast, from the theme's tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToastTone {
    /// Something was done: a success check on the raised card, caption text
    /// and a secondary Undo button (mockup rows 71 and 208).
    Done,
    /// The primary-filled toast with a text Undo (mockup row 166).
    Inverse,
    /// A refusal: the error glyph on the error tint (mockup row 110).
    Error,
}

/// A button on the card: its label and what a press sends; `None` greys it.
pub(crate) struct ToastAction {
    pub label: Localized,
    pub on_press: Option<Message>,
}

/// A link after the text, in the mono face, with a tooltip.
pub(crate) struct ToastLink {
    pub label: Localized,
    pub tip: Localized,
    pub on_press: Message,
}

/// The close glyph at the end of the card, with a tooltip.
pub(crate) struct ToastDismiss {
    pub tip: Localized,
    pub on_press: Message,
}

/// One toast, as data; [`ToastCard::view`] draws it.
pub(crate) struct ToastCard {
    tone: ToastTone,
    text: Localized,
    link: Option<ToastLink>,
    action: Option<ToastAction>,
    dismiss: Option<ToastDismiss>,
    width: Option<Length>,
    /// The card's most width, when its text wraps to fit ([`Self::wrapped_at`]).
    wrap_at: Option<f32>,
    link_below: bool,
}

impl ToastCard {
    /// A card saying `text` in `tone`, as wide as its content.
    pub fn new(tone: ToastTone, text: Localized) -> Self {
        Self {
            tone,
            text,
            link: None,
            action: None,
            dismiss: None,
            width: None,
            wrap_at: None,
            link_below: false,
        }
    }

    /// Put the link on its own line under the text instead of after it: a
    /// long place label beside the text is squeezed into a narrow column
    /// (#3391).
    #[must_use]
    pub fn link_below(mut self) -> Self {
        self.link_below = true;
        self
    }

    #[must_use]
    pub fn link(mut self, link: ToastLink) -> Self {
        self.link = Some(link);
        self
    }

    #[must_use]
    pub fn action(mut self, action: ToastAction) -> Self {
        self.action = Some(action);
        self
    }

    #[must_use]
    pub fn dismiss(mut self, dismiss: ToastDismiss) -> Self {
        self.dismiss = Some(dismiss);
        self
    }

    /// As wide as its content, at most `max`: past it the text wraps and the
    /// link and buttons after it stay on the card at their own width (#3847).
    /// The row lays the text out first, so the text is held to what `max`
    /// leaves beside the rest ([`room_beside_done_text`]); else a long text
    /// would take the whole row and crush the link and the buttons.
    #[must_use]
    pub fn wrapped_at(mut self, max: f32) -> Self {
        self.width = Some(Length::Shrink.max(max));
        self.wrap_at = Some(max);
        self
    }

    /// The card's width; with `Fill` the text takes the space left.
    #[must_use]
    pub fn width(mut self, width: Length) -> Self {
        self.width = Some(width);
        self
    }

    pub fn view<'a>(self, tokens: &ThemeTokens) -> Element<'a, Message> {
        let tone = self.tone;
        let ink = ink_of(tone, tokens);
        let fills = self.width == Some(Length::Fill);
        let wrap = self.wrap_at.map(|max| {
            let link = self
                .link
                .as_ref()
                .filter(|_| !self.link_below)
                .map(|link| plain(&link.label));
            let action = self.action.as_ref().map(|action| plain(&action.label));
            let beside =
                room_beside_done_text(link.as_deref(), action.as_deref(), self.dismiss.is_some());
            let room = (max - beside).max(0.0);
            // A text that wraps takes all its room, so its lines break at
            // the room's edge; a shorter one keeps its own width.
            let one_line = crate::dock::measure::text_width_in(
                &plain(&self.text),
                text_size_of(tone),
                signex_widgets::ui_font::regular(),
            );
            if one_line > room {
                Length::Fixed(room)
            } else {
                Length::Shrink
            }
        });
        let spacing = match tone {
            ToastTone::Done => SP.m,
            ToastTone::Inverse => SP.m + SP.xs,
            ToastTone::Error => SP.s,
        };
        let mut line = Row::<Element<'a, Message>>::new()
            .spacing(spacing)
            .align_y(Alignment::Center);
        if let Some(glyph) = glyph_of(tone, tokens) {
            line = line.push(glyph);
        }
        let said = text(self.text).size(text_size_of(tone)).color(ink);
        let said = if let Some(width) = wrap {
            said.width(width).boxed()
        } else if fills {
            said.width(Length::Fill).boxed()
        } else {
            said.boxed()
        };
        match self.link {
            Some(link) if self.link_below => {
                let message = iced::widget::Column::<Element<'a, Message>>::new()
                    .spacing(SP.xs)
                    .push(said)
                    .push(link_button(link, ink, tokens));
                line = line.push(message.boxed());
            }
            link => {
                line = line.push(said);
                if let Some(link) = link {
                    line = line.push(link_button(link, ink, tokens));
                }
            }
        }
        if let Some(action) = self.action {
            line = line.push(action_button(tone, action, tokens));
        }
        if let Some(dismiss) = self.dismiss {
            line = line.push(close_button(dismiss, ink, tokens));
        }
        on_surface(tone, line, self.width, tokens)
    }
}

/// The text colour of `tone`.
fn ink_of(tone: ToastTone, tokens: &ThemeTokens) -> Color {
    match tone {
        ToastTone::Done => ti(tokens.text),
        ToastTone::Inverse => resolve(tokens).primary_ink,
        ToastTone::Error => ti(tokens.error),
    }
}

/// How many em of caption text a done toast keeps beside its link before it
/// is too narrow to read (#3847).
pub(super) const NARROWEST_TEXT_EM: f32 = 12.0;

/// The narrowest a done toast with the link `link_label` is worth drawing:
/// [`NARROWEST_TEXT_EM`] of text and the room beside it, the Undo button
/// `undo_label` included when it shows one (#3847).
pub fn narrowest_done_toast(link_label: &str, undo_label: Option<&str>) -> f32 {
    room_beside_done_text(Some(link_label), undo_label, false) + NARROWEST_TEXT_EM * TS.caption
}

/// What a done toast's row takes beside its text: the padding, the check,
/// the link `link_label`, the Undo button `undo_label`, the close glyph, and
/// a gap before each of them but the first (#3847).
fn room_beside_done_text(link_label: Option<&str>, undo_label: Option<&str>, dismiss: bool) -> f32 {
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let mut parts = vec![TS.body];
    if let Some(label) = link_label {
        parts.push(crate::dock::measure::text_width_in(label, TS.body, mono));
    }
    if let Some(label) = undo_label {
        parts.push(dialog_button_width(label));
    }
    if dismiss {
        parts.push(TS.body);
    }
    let padding = SP.m + SP.s;
    padding + parts.iter().sum::<f32>() + SP.m * parts.len() as f32
}

/// A label as it is drawn, without its isolation marks.
fn plain(label: &Localized) -> String {
    label.to_string().replace(['\u{2068}', '\u{2069}'], "")
}

/// A done toast speaks in captions (mockup row 208), the others in body
/// text.
fn text_size_of(tone: ToastTone) -> f32 {
    match tone {
        ToastTone::Done => TS.caption,
        ToastTone::Inverse | ToastTone::Error => TS.body,
    }
}

/// The leading glyph: the check of a done toast, the error mark.
fn glyph_of<'a>(tone: ToastTone, tokens: &ThemeTokens) -> Option<Element<'a, Message>> {
    match tone {
        ToastTone::Done => Some(tinted_glyph(
            crate::icons::icon_chrome_check(GLYPH_THEME),
            TS.body,
            ti(tokens.success),
        )),
        ToastTone::Inverse => None,
        ToastTone::Error => Some(dialog_glyph(DialogIcon::Error, TS.body, tokens)),
    }
}

/// The action: a secondary button on a done toast, bold text on the others.
fn action_button<'a>(
    tone: ToastTone,
    action: ToastAction,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    if tone == ToastTone::Done {
        return dialog_button(
            action.label,
            DialogButtonKind::Secondary,
            action.on_press,
            tokens,
        );
    }
    let ink = ink_of(tone, tokens);
    button(
        text(action.label)
            .size(text_size_of(tone))
            .font(semibold())
            .color(ink),
    )
    .padding(Padding::ZERO)
    .on_press_maybe(action.on_press)
    .style(view_faces::fill_ink(None, ink))
    .boxed()
}

/// The link, in the mono face, with its tooltip above it.
fn link_button<'a>(link: ToastLink, ink: Color, tokens: &ThemeTokens) -> Element<'a, Message> {
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let target = button(text(link.label).size(TS.body).font(mono).color(ink))
        .padding(Padding::ZERO)
        .on_press(link.on_press)
        .style(crate::kit::button::bare);
    with_tip(target.boxed(), link.tip, tokens)
}

/// The close glyph, with its tooltip above it.
fn close_button<'a>(
    dismiss: ToastDismiss,
    ink: Color,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let glyph = tinted_glyph::<Message>(
        crate::icons::icon_chrome_window_close(GLYPH_THEME),
        TS.body,
        ink,
    );
    let close = button(glyph)
        .padding(Padding::ZERO)
        .on_press(dismiss.on_press)
        .style(crate::kit::button::bare);
    with_tip(close.boxed(), dismiss.tip, tokens)
}

/// `target` with `tip` above it on hover, in the bar tooltip's look.
fn with_tip<'a>(
    target: Element<'a, Message>,
    tip: Localized,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let r = resolve(tokens);
    let hint = container(text(tip).size(TS.caption).color(ti(tokens.text)))
        .padding([SP.xs, SP.m])
        .style(signex_widgets::active_bar_dropdown::tooltip_style(
            r.raised,
            r.line_strong,
        ));
    tooltip(target, hint, Position::Top).gap(SP.xs).boxed()
}

/// `line` on `tone`'s surface, `width` wide (its content's width with
/// none), with the floating shadow.
fn on_surface<'a>(
    tone: ToastTone,
    line: Row<Element<'a, Message>>,
    width: Option<Length>,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let shadow = floating_shadow(tokens);
    let content = container(line);
    let content = match width {
        Some(width) => content.width(width),
        None => content,
    };
    match tone {
        ToastTone::Done => {
            let surface = crate::styles::card(tokens);
            content
                .padding(Padding {
                    top: SP.s,
                    right: SP.s,
                    bottom: SP.s,
                    left: SP.m,
                })
                .style(view_faces::shadowed(surface, shadow))
                .boxed()
        }
        ToastTone::Inverse | ToastTone::Error => {
            let (fill, padding, radius) = if tone == ToastTone::Inverse {
                let padding = Padding::from([SP.s + SP.xs, SP.l]);
                (resolve(tokens).primary, padding, Radii::GRAPHITE.card)
            } else {
                let padding = Padding::from([SP.s, SP.m]);
                (resolve(tokens).err_soft, padding, Radii::GRAPHITE.button)
            };
            let ink = ink_of(tone, tokens);
            content
                .padding(padding)
                .style(view_faces::ground_ink(fill, ink, radius, shadow))
                .boxed()
        }
    }
}

fn semibold() -> iced::Font {
    iced::Font {
        weight: iced::font::Weight::Semibold,
        ..crate::fonts::iced_font_for_family(crate::fonts::DEFAULT_UI_FONT)
    }
}
