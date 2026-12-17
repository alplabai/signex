//! A note in a dialog body: a tone glyph in its tone's ink, then the
//! message in the body ink, on the tone's soft fill. `DialogIcon::Info`
//! explains, `DialogIcon::Warn` warns. Drawn by the shared callout
//! (`signex_widgets::callout`); this picks the glyph and the tone colours.

use iced::{Element, Padding};
use signex_types::theme::ThemeTokens;
use signex_widgets::Label;
use signex_widgets::callout as shared;

use crate::styles::{DialogIcon, pill_colors};

/// Horizontal padding of a callout (10 px at the 12 px base).
pub const PAD_X: f32 = shared::PAD_X;

/// The padding of a callout: `SP.m` above and below, [`PAD_X`] at the
/// sides.
pub fn padding() -> Padding {
    shared::padding()
}

/// The callout: `icon`'s glyph, one body line tall so it sits on the first
/// line, then `message`, on the tone's soft fill at the button radius.
pub fn callout<'a, M: 'a>(
    tokens: &ThemeTokens,
    icon: DialogIcon,
    message: impl Into<Label<'a>>,
) -> Element<'a, M> {
    let tone = pill_colors(tokens, icon.tone());
    shared::callout(icon.glyph_handle(), tone, message, tokens)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::surface;
    use crate::layout_probe::{find, lay_out_texts};
    use crate::styles::{LINE_HEIGHT, Spacing, TypeScale};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    const TS: TypeScale = TypeScale::DEFAULT;
    const SP: Spacing = Spacing::DEFAULT;

    /// The message sits right of the glyph, inset by the padding, and the
    /// ground is the tone's soft fill.
    #[test]
    fn the_message_follows_the_glyph_on_the_tone_fill() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let laid = lay_out_texts(
                callout::<()>(&t, DialogIcon::Warn, UserText::new("Two files changed.")),
                iced::Size::new(400.0, 200.0),
            );
            let message = find(&laid, "Two files changed.");
            let lead = PAD_X + TS.body * LINE_HEIGHT + SP.m;
            assert!((message.bounds.x - lead).abs() < 0.5, "{id:?} {message:?}");
            assert!((message.bounds.y - SP.m).abs() < 0.5, "{id:?} {message:?}");
            let (fill, _) = pill_colors(&t, DialogIcon::Warn.tone());
            let ground = surface::soft(fill)(&iced::Theme::Dark);
            assert_eq!(
                ground.background,
                Some(iced::Background::Color(fill)),
                "{id:?}"
            );
        }
        assert_eq!(padding(), Padding::from([SP.m, PAD_X]));
    }
}
