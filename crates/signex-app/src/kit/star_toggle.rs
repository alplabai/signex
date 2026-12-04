//! The star toggle (#3504, mockup row 224): an outline star in the quiet ink
//! that adds an item to Favorites, a filled accent star that removes it. A
//! hover hint names what a press does.

use iced::widget::tooltip::Position;
use iced::{Element, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::Label;

use crate::styles::{Spacing, TypeScale, ti, tokens::resolve};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// The outline star (not starred).
pub(crate) const STAR: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M8 2l1.8 3.8 4.2.5-3.1 2.9.8 4.1L8 11.3l-3.7 2 .8-4.1L2 6.3l4.2-.5z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/></svg>"#;
/// The filled star (starred).
const STAR_ON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M8 2l1.8 3.8 4.2.5-3.1 2.9.8 4.1L8 11.3l-3.7 2 .8-4.1L2 6.3l4.2-.5z" fill="currentColor" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/></svg>"#;

/// The toggle: filled in the accent when `is_on`, else an outline in the
/// quiet ink. `hint` says what a press does ("Add to Favorites" or
/// "Remove from Favorites").
pub(crate) fn star_toggle<'a, M: Clone + 'a>(
    is_on: bool,
    on_press: M,
    hint: impl Into<Label<'a>>,
    tokens: &ThemeTokens,
) -> Element<'a, M> {
    let (glyph, ink) = if is_on {
        (STAR_ON, ti(tokens.accent))
    } else {
        (STAR, resolve(tokens).ink4)
    };
    let face = signex_widgets::button(crate::styles::tinted_glyph::<M>(
        crate::icons::static_glyph(glyph),
        TS.caption,
        ink,
    ))
    .padding(SP.xs)
    .style(crate::styles::ghost_button(tokens))
    .on_press(on_press);
    super::tooltip::tooltip(face.boxed(), hint, tokens, Position::Left)
}
