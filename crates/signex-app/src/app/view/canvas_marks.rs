//! The extension marks a sheet or board canvas draws (#3068), read from the
//! installed extensions in `view`. Pure: nothing here changes a mark.

use std::path::Path;

use crate::app::Signex;
use crate::canvas_marks::MarkLayer;

impl Signex {
    /// The marks on the document at `path`, in the window's language and the
    /// theme's inks; `None` when no installed extension marks it.
    pub(crate) fn canvas_mark_layer(&self, path: Option<&Path>) -> Option<MarkLayer> {
        let path = path?;
        if self.extensions.is_empty() {
            return None;
        }
        let docs = &self.document_state;
        let document_key = |path: &Path| docs.document_path_key(path);
        MarkLayer::of(
            self.extensions.canvas_marks_on(path, &document_key),
            &self.ui_state.i18n,
            &self.document_view.panel_ctx.tokens,
        )
    }

    /// The marks on the sheet `window_id` shows.
    pub(crate) fn sheet_mark_layer(&self, window_id: iced::window::Id) -> Option<MarkLayer> {
        let docs = &self.document_state;
        let path = docs.sheet_path_for_window(window_id, &self.ui_state);
        self.canvas_mark_layer(path.map(|p| p.as_path()))
    }

    /// The marks on the board `window_id` shows.
    pub(crate) fn board_mark_layer(&self, window_id: iced::window::Id) -> Option<MarkLayer> {
        let path = self
            .undocked_pcb_path(window_id)
            .or_else(|| self.active_tab_path());
        self.canvas_mark_layer(path.as_deref())
    }
}
