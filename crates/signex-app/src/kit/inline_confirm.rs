//! The inline confirmation a page shows in its own flow before a
//! destructive step (Component Classes' Reset to Defaults, the shortcuts
//! page's Reload from disk): the question across the width, then Cancel and
//! the confirm, in a framed card on the warning's soft fill.

use iced::widget::{container, row};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{I18n, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::surface;
use crate::styles::tokens::resolve;
use crate::styles::{DialogButtonKind, Radii, Spacing, TypeScale, dialog_button, ti};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// What an inline confirmation asks.
pub struct InlineConfirm<'a, M> {
    pub question: Label<'a>,
    /// The label of the confirm button, drawn as a Danger button.
    pub confirm: Label<'a>,
    pub on_cancel: M,
    pub on_confirm: M,
}

/// The inline confirmation: the question, then Cancel (Secondary) and the
/// confirm (Danger), in a framed card on `warn_soft` edged in the warning.
pub fn inline_confirm<'a, M: Clone + 'a>(
    spec: InlineConfirm<'a, M>,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, M> {
    let (fill, line) = (resolve(tokens).warn_soft, ti(tokens.warning));
    let question = row![
        text(spec.question).size(TS.body).width(Length::Fill),
        dialog_button(
            t!(i18n, ids::DIALOG_BUTTON_CANCEL),
            DialogButtonKind::Secondary,
            Some(spec.on_cancel),
            tokens,
        ),
        dialog_button(
            spec.confirm,
            DialogButtonKind::Danger,
            Some(spec.on_confirm),
            tokens,
        ),
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center);
    container(question)
        .padding([SP.m, SP.l])
        .width(Length::Fill)
        .style(surface::framed(Some(fill), line, Radii::GRAPHITE.card))
        .boxed()
}
