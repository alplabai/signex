//! Whether the footprint editor, or a board in sketch mode, paints a menu,
//! card, prompt or edit box over its canvas (#4039). Esc closes one of these
//! before it touches the tool, so the host closes it before an extension
//! panel is asked.

use super::{EditorMode, FootprintEditorState};

impl FootprintEditorState {
    /// Whether a popup of the editor is open: the right-click menu, an
    /// Active Bar dropdown, the Guides + menu, the sketch canvas's
    /// constraint menu or value edit, or, in Sketch mode, the parameters
    /// table (its import card, delete question, rename box and row menu
    /// close first, then the table). `FootprintEditorMsg::ToolEscape`
    /// closes them.
    pub fn has_open_popup(&self) -> bool {
        self.context_menu.is_some()
            || self.active_bar_menu.is_some()
            || self.guide_add.menu_open
            || self.sketch_overlay.menu.is_some()
            || self.sketch_overlay.value_edit.is_some()
            || (self.mode == EditorMode::Sketch && self.parameters_table.is_some())
    }
}
