//! Graphite parts shared by the dialog bodies: the mono face, the subtitled
//! header, the call-to-action kind, the changed-designator ink and the
//! callout (drawn by `kit::callout`).

use iced::Element;
use signex_types::theme::ThemeTokens;
use signex_widgets::Label;

use crate::styles::{DialogButtonKind, DialogIcon, tokens};

/// The chrome mono face for designators and numbers.
pub(super) fn mono() -> iced::Font {
    crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT)
}

/// Dialog header: title plus optional subtitle.
pub(super) fn titled_header<'a, M: Clone + 'a>(
    title: impl Into<String>,
    subtitle: Option<String>,
    on_close: M,
    theme_tokens: &ThemeTokens,
) -> Element<'a, M> {
    super::header::graphite_header(
        title,
        subtitle,
        None,
        on_close,
        super::header::DIALOG_HEADER_H,
        theme_tokens,
    )
}

/// The button kind of a dialog's call to action: the theme's primary
/// (near black on Light, near white on Dark), never the copper accent.
pub(super) fn call_to_action(_theme_tokens: &ThemeTokens) -> DialogButtonKind {
    DialogButtonKind::Primary
}

/// Ink of a proposed designator that changes.
pub(super) fn changed_ink(theme_tokens: &ThemeTokens) -> iced::Color {
    tokens::resolve(theme_tokens).accent_text
}

/// A note in a dialog body: `icon`'s glyph in its tone's ink, then
/// `message` in the body ink, on the tone's soft fill. `DialogIcon::Info`
/// explains, `DialogIcon::Warn` warns.
pub(super) fn callout<'a, M: 'a>(
    icon: DialogIcon,
    message: impl Into<Label<'a>>,
    theme_tokens: &ThemeTokens,
) -> Element<'a, M> {
    crate::kit::callout(theme_tokens, icon, message)
}
