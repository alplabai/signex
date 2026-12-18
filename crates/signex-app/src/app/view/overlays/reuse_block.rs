//! The Active Bar's Reuse Block picker (#3512, mockup row 229), in the main
//! window, under the bar's Sheet Symbol button where its dropdown opens,
//! over a click-outside layer that closes it.

use super::*;
use crate::active_bar::ActiveBarMenu;
use crate::app::snippets_panel::ReuseBlockMsg;

impl Signex {
    /// The picker's layers in the main window, while it is open.
    pub(in crate::app::view) fn reuse_block_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        reuse_block_overlay(self, window_id)
    }

    /// The window point under the Sheet Symbol button, as the bar is drawn.
    fn reuse_block_anchor(&self, window_id: iced::window::Id) -> (f32, f32) {
        reuse_block_anchor(self, window_id)
    }
}

fn reuse_block_overlay(app: &Signex, window_id: iced::window::Id) -> Vec<Element<'_, Message>> {
    if app.ui_state.main_window_id != Some(window_id) {
        return Vec::new();
    }
    let Some(picker) = app.ui_state.snippets.picker.as_ref() else {
        return Vec::new();
    };
    let card = crate::panels::snippets::reuse_block_view(
        picker,
        &app.document_view.panel_ctx.tokens,
        &app.ui_state.i18n,
    )
    .map(Message::from)
    .boxed();
    Signex::anchored_layers(
        Message::from(ReuseBlockMsg::Cancelled),
        crate::app::view::context_menu::AnchoredMenu::new(card, app.reuse_block_anchor(window_id)),
    )
}

fn reuse_block_anchor(app: &Signex, window_id: iced::window::Id) -> (f32, f32) {
    let ui = &app.ui_state;
    let metrics = ui.active_bar_size.metrics();
    let top = app.active_bar_canvas_top(window_id)
        + crate::active_bar::bar_top_margin()
        + crate::active_bar::bar_height_for(&metrics)
        + ui.active_bar_size
            .px(crate::active_bar::BAR_DROPDOWN_GAP_PX);
    let span = app.active_bar_span(window_id);
    let left = crate::active_bar::bar_left_in(app.interaction_state.current_tool, span, &metrics)
        + crate::active_bar::dropdown_x_offset(ActiveBarMenu::SheetSymbol, &metrics);
    (left, top)
}
