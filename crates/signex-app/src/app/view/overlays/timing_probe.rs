//! The probe line of a hovered timing lane (#3522 W6, mockup #m231 "Hover
//! the SCK lane"): "SCK lane ↔ net SCK · 2 pins (U2 PA5, U5 CLK)" beside
//! the pointer, in the kit's tooltip card. `CursorAt` writes the line
//! (`app/timing/probe.rs`); this only draws it.

use super::*;

/// The widest the card grows before the line wraps.
const CARD_MAX_W: f32 = 320.0;
/// Height budget of the card, for placing it: one line and the padding.
const CARD_H: f32 = TS.body * crate::styles::LINE_HEIGHT + 2.0 * SP.m;

impl Signex {
    /// The card while the pointer rests on a timing lane; `None` otherwise.
    pub(super) fn view_timing_probe_card(
        &self,
        window_id: iced::window::Id,
    ) -> Option<Element<'_, Message>> {
        view_timing_probe_card(self, window_id)
    }
}

fn view_timing_probe_card(
    app: &Signex,
    window_id: iced::window::Id,
) -> Option<Element<'_, Message>> {
    let line = app.ui_state.timing.probe.line.as_deref()?;
    let tokens = &app.document_view.panel_ctx.tokens;
    let card = iced::widget::container(
        signex_widgets::text(signex_i18n::UserText::new(line.to_string()))
            .size(TS.body)
            .color(crate::styles::ti(tokens.text))
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    )
    .width(CARD_MAX_W)
    .padding(crate::kit::tooltip::padding())
    .style(crate::kit::tooltip::style(tokens));
    let (x, y) = canvas_region::place_card(
        app.interaction_state.last_mouse_pos,
        (CARD_MAX_W, CARD_H),
        app.card_bounds(window_id),
    );
    Some(signex_widgets::Translate::new(card.boxed(), (x, y)).boxed())
}
