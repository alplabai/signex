//! The schematic Active Bar's overflow menu (#4183): the app state the bar
//! is drawn from, and the card of the tools that do not fit on the canvas.

use super::*;

impl Signex {
    /// The app state the schematic bar of `window_id` is drawn from; its
    /// selection is that window's canvas.
    pub(in crate::app::view) fn schematic_bar_facts(
        &self,
        window_id: iced::window::Id,
    ) -> crate::active_bar::BarFacts<'_> {
        schematic_bar_facts(self, window_id)
    }
}

fn schematic_bar_facts(
    app: &Signex,
    window_id: iced::window::Id,
) -> crate::active_bar::BarFacts<'_> {
    let interaction = &app.interaction_state;
    crate::active_bar::BarFacts {
        current_tool: interaction.current_tool,
        corner_mode: interaction.corner_rule.mode,
        last_tool: &interaction.last_tool,
        tid: app.ui_state.effective_theme_id(),
        has_selection: !interaction.canvas_for_window(window_id).selected.is_empty(),
        has_net_colors: !app.ui_state.net_colors.is_empty(),
        size: app.ui_state.active_bar_size,
    }
}

/// The card of the schematic bar's overflow menu opened on a bar that kept
/// `kept` slots, in `window_id`. `None` when the bar drawn there now keeps
/// another number: the hidden tools changed, so the menu is closed.
pub(super) fn schematic_overflow_card(
    app: &Signex,
    window_id: iced::window::Id,
    kept: usize,
) -> Option<Element<'_, Message>> {
    let facts = app.schematic_bar_facts(window_id);
    let span = app.active_bar_span(window_id);
    let size = app.ui_state.active_bar_size;
    let fit = crate::active_bar::Fit::of(facts.current_tool, span, &size.metrics());
    if fit.kept() != Some(kept) {
        return None;
    }
    let panel_ctx = &app.document_view.panel_ctx;
    let entries = crate::active_bar::overflow_entries(
        &facts,
        &panel_ctx.tokens,
        &app.ui_state.i18n,
        span,
        &|id| app.keymap_shortcut_label(id),
    );
    // Fitted to its rows, not to the canvas the bar no longer fits.
    let metrics = size.menu_metrics();
    let width = metrics.fitted_width(&entries, span.window_width, &panel_ctx.ui_font_name);
    let card = signex_widgets::active_bar_dropdown::view_sized(
        entries,
        &panel_ctx.tokens,
        Some(width),
        &metrics,
    );
    Some(card.map(Message::ActiveBar).boxed())
}
