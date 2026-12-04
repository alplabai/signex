//! A note in a dialog body: a tone glyph in its tone's ink, then the
//! message in the body ink, on the tone's soft fill. `DialogIcon::Info`
//! explains, `DialogIcon::Warn` warns.

use iced::widget::{Row, container};
use iced::{Alignment, Element, Length, Padding, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::surface;
use crate::styles::{
    DialogIcon, LINE_HEIGHT, Spacing, TypeScale, chrome_px, pill_colors, ti, tinted_glyph,
};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Horizontal padding of a callout (10 px at the 12 px base).
pub const PAD_X: f32 = chrome_px(10.0 * 11.0 / 12.0);

/// The padding of a callout: `SP.m` above and below, [`PAD_X`] at the
/// sides.
pub fn padding() -> Padding {
    Padding::from([SP.m, PAD_X])
}

/// The callout: `icon`'s glyph, one body line tall so it sits on the first
/// line, then `message`, on the tone's soft fill at the button radius.
pub fn callout<'a, M: 'a>(
    tokens: &ThemeTokens,
    icon: DialogIcon,
    message: impl Into<Label<'a>>,
) -> Element<'a, M> {
    let (fill, ink) = pill_colors(tokens, icon.tone());
    let glyph = TS.body * LINE_HEIGHT;
    let line = Row::<Element<'a, M>>::new()
        .spacing(SP.m)
        .align_y(Alignment::Start)
        .push(tinted_glyph(icon.glyph_handle(), glyph, ink))
        .push(
            text(message)
                .size(TS.body)
                .color(ti(tokens.text))
                .width(Length::Fill)
                .boxed(),
        );
    container(line)
        .padding(padding())
        .width(Length::Fill)
        .style(surface::soft(fill))
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, lay_out_texts};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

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
