//! Whether a global pointer drag is in flight.

use crate::app::Signex;

impl Signex {
    /// True while any drag that a global mouse-move / button-release must
    /// drive is in flight. The subscription listens for `DragEnd` only
    /// while this holds, so every drag that a release has to end has to be
    /// counted here — a release outside the widget that started it is
    /// otherwise never delivered.
    pub fn is_pointer_drag_active(&self) -> bool {
        is_pointer_drag_active(self)
    }
}

fn is_pointer_drag_active(app: &Signex) -> bool {
    app.interaction_state.dragging.is_some()
            || app.library.components_panel.drag.is_some()
            // A Snippets card pressed: its drop lands on the sheet (#3141).
            || app.ui_state.snippets.drag.is_some()
            // A footprint Grid Manager row dragged by its handle: the
            // release may land off the rows.
            || app
                .document_state
                .footprint_editors
                .values()
                .any(|editor| editor.gui.state.grid_view.drag.is_some())
            || app.document_view.dock.tab_drag.is_some()
            || app.ui_state.modal_dragging.is_some()
            || app.ui_state.tab_dragging.is_some()
            // A Grid Manager card dragged by its handle: the release may
            // land outside the card.
            || app.ui_state.pcb_board_panel.grid_drag.is_some()
            // A Length Matching member dragged by its grip: let go outside
            // the tab, no widget there sends its release (#3519).
            || app.document_view.panel_ctx.length_matching_ui.dragging.is_some()
            || app.document_view
                .dock
                .floating
                .iter()
                .any(|fp| fp.dragging)
            // A BOM column resize, docked or detached: its handle is 4 px
            // wide, so the release usually lands elsewhere and only the
            // global `DragEnd` can end it. A column drag (a head or a
            // Columns-tab grip) likewise ends on a release anywhere (#2616).
            || app.document_view
                .bom_preview
                .as_ref()
                .is_some_and(|preview| {
                    preview.column_resize.is_some() || preview.column_drag.is_some()
                })
            // Mockup row 207: a splitter between document panes.
            || app.ui_state.workspace_layouts.panes.splitter_drag.is_some()
}
