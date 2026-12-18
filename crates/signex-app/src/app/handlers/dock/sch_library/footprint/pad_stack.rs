//! Footprint-editor handlers for the #1073 pad-stack offer: restore paste
//! and thermal relief on pre-#1052 sketch pads, fix every reported problem
//! (#2597), or dismiss the offer.

use crate::app::Signex;
use crate::library::editor::footprint::pad_stack_check;

impl Signex {
    /// Apply the one-time restore as a single undo step. The editor is left
    /// dirty; the user still has to save.
    pub(crate) fn fp_editor_restore_pad_stack_defaults(&mut self) -> bool {
        fp_editor_restore_pad_stack_defaults(self)
    }

    /// The card's Fix (#2597): every reported problem gets its recommended
    /// values in one undo step. The editor is left dirty and unsaved.
    pub(crate) fn fp_editor_fix_pad_stack(&mut self) -> bool {
        fp_editor_fix_pad_stack(self)
    }

    /// Withdraw the offer for this tab. Nothing in the document changes.
    pub(crate) fn fp_editor_dismiss_pad_stack_offer(&mut self) -> bool {
        fp_editor_dismiss_pad_stack_offer(self)
    }
}

fn fp_editor_restore_pad_stack_defaults(app: &mut Signex) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        pad_stack_check::restore_pad_stack_defaults(editor);
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_fix_pad_stack(app: &mut Signex) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        pad_stack_check::fix_pad_stack(editor);
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_dismiss_pad_stack_offer(app: &mut Signex) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.legacy_pad_stack_offered = false;
    }
    app.refresh_panel_ctx();
    true
}
