//! The hover line of text drawn in a stand-in font (#3401, mockup row 205):
//! the family the text asks for and the font drawn instead, in the hover
//! card shell. `CursorAt` finds the family; this only draws it.

use super::symbol_hover::{HOVER_CARD_MAX_W, HOVER_CARD_PAD_H, hover_card};
use super::*;

/// Height budget of the card's text, for placing the card: two lines.
const TEXT_H: f32 = 2.0 * TS.body * crate::styles::LINE_HEIGHT;

impl Signex {
    /// The card while the cursor rests on text drawn in a stand-in font;
    /// `None` otherwise.
    pub(super) fn view_font_hover_card(
        &self,
        window_id: iced::window::Id,
    ) -> Option<Element<'_, Message>> {
        view_font_hover_card(self, window_id)
    }
}

fn view_font_hover_card(app: &Signex, window_id: iced::window::Id) -> Option<Element<'_, Message>> {
    use signex_widgets::text;
    let family = app.interaction_state.hover_font_family.as_deref()?;
    let tokens = &app.document_view.panel_ctx.tokens;
    let words = signex_i18n::t!(
        &app.ui_state.i18n,
        signex_i18n::ids::PROJECT_FONTS_SUBSTITUTED_HOVER,
        "family" => family.to_string(),
        "standin" => signex_types::font::BUNDLED_DEFAULT_FAMILY.to_string()
    );
    let line: Element<'_, Message> = text(words)
        .size(TS.body)
        .color(crate::styles::ti(tokens.text))
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
        .boxed();
    let card = hover_card(line, HOVER_CARD_MAX_W, tokens);
    let (x, y) = canvas_region::place_card(
        app.interaction_state.last_mouse_pos,
        (HOVER_CARD_MAX_W, HOVER_CARD_PAD_H + TEXT_H),
        app.card_bounds(window_id),
    );
    Some(signex_widgets::Translate::new(card, (x, y)).boxed())
}
