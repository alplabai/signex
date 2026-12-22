//! Graphite dialog shell parts: the themed scrim, the corner radius, the
//! 44 px / 52 px header with a subtitle slot, and the neutral close button.
//! The band, its sizes and its close are the kit's (`kit::dialog_header`);
//! this module builds the heading from the rendered title and subtitle.

use iced::widget::{column, container, row};
use iced::{Alignment, Color, Element, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, raw, text};

use crate::kit::dialog_header;
use crate::styles::{Spacing, TypeScale, ti, tokens};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Header height of a Graphite dialog (44 px at the default base).
pub(crate) const DIALOG_HEADER_H: f32 = dialog_header::HEIGHT;
/// Header height of the Preferences dialog (52 px at the default base).
pub(crate) const PREFERENCES_HEADER_H: f32 = dialog_header::TALL_HEIGHT;
/// Header height of a [`graphite_header_stacked`] dialog, the subtitle on a
/// second line (52 px at the default base).
pub(crate) const STACKED_HEADER_H: f32 = PREFERENCES_HEADER_H;

/// The one modal scrim: the theme's scrim token.
pub(crate) fn dialog_scrim(theme_tokens: &ThemeTokens) -> Color {
    tokens::resolve(theme_tokens).scrim
}

/// Container style of a full-window scrim.
pub(crate) fn scrim_style(
    theme_tokens: &ThemeTokens,
) -> impl Fn(&Theme) -> container::Style + 'static {
    crate::kit::modal::scrim_style(theme_tokens)
}

/// Neutral close button: a quiet 28 px square with a cross, ghost hover.
pub(crate) fn neutral_close_button<'a, M: Clone + 'a>(
    theme_tokens: &ThemeTokens,
    message: M,
) -> Element<'a, M> {
    dialog_header::close_button(theme_tokens, message)
}

/// Graphite dialog header: title, optional subtitle, free space, an
/// optional trailing control, then the neutral close. `height` is
/// [`DIALOG_HEADER_H`] or [`PREFERENCES_HEADER_H`].
pub(crate) fn graphite_header<'a, M: Clone + 'a>(
    title: impl Into<String>,
    subtitle: Option<String>,
    trailing: Option<Element<'a, M>>,
    on_close: M,
    height: f32,
    theme_tokens: &ThemeTokens,
) -> Element<'a, M> {
    graphite_header_closing(
        title,
        subtitle,
        trailing,
        Some(on_close),
        height,
        theme_tokens,
    )
}

/// [`graphite_header`] whose close button is left out when `on_close` is
/// `None` (a dialog that must be answered).
pub(crate) fn graphite_header_closing<'a, M: Clone + 'a>(
    title: impl Into<String>,
    subtitle: Option<String>,
    trailing: Option<Element<'a, M>>,
    on_close: Option<M>,
    height: f32,
    theme_tokens: &ThemeTokens,
) -> Element<'a, M> {
    let r = tokens::resolve(theme_tokens);
    let mut heading = row![
        text(rendered(title.into()))
            .size(TS.heading)
            .color(ti(theme_tokens.text))
            .boxed()
    ]
    .spacing(SP.l)
    .align_y(Alignment::Center);
    if let Some(sub) = subtitle {
        // One line: a long path ends in an ellipsis at the heading's edge,
        // never wrapped (mockup `.dh .sub`).
        heading = heading.push(
            text(rendered(sub))
                .size(TS.label)
                .color(r.ink3)
                .wrapping(iced::widget::text::Wrapping::None)
                .ellipsis(iced::widget::text::Ellipsis::End)
                .width(iced::Length::Fill)
                .boxed(),
        );
    }
    dialog_header::header_bar(theme_tokens, heading.boxed(), trailing, on_close, height)
}

/// A Graphite header with the subtitle on a second line under the title, in
/// the caption size (mockup rows 81, 82). `height` is [`STACKED_HEADER_H`].
pub(crate) fn graphite_header_stacked<'a, M: Clone + 'a>(
    title: impl Into<String>,
    subtitle: String,
    on_close: Option<M>,
    height: f32,
    theme_tokens: &ThemeTokens,
) -> Element<'a, M> {
    let r = tokens::resolve(theme_tokens);
    let heading = column![
        text(rendered(title.into()))
            .size(TS.heading)
            .color(ti(theme_tokens.text))
            .boxed(),
        text(rendered(subtitle))
            .size(TS.caption)
            .color(r.ink4)
            .boxed(),
    ];
    dialog_header::header_bar(theme_tokens, heading.boxed(), None, on_close, height)
}

#[cfg(test)]
#[path = "header_tests.rs"]
mod header_tests;

/// A title or subtitle the caller already rendered (a `t!` result or
/// user text), passed through as it is.
fn rendered<'a>(already_rendered: String) -> Label<'a> {
    raw(already_rendered)
}
