//! The drafts Preferences Save refuses before it commits anything.

use super::super::super::*;

impl Signex {
    /// Whether the snap preview's open pitch label holds text it refuses.
    pub(super) fn snap_label_holds_refused_text(&self) -> bool {
        snap_label_holds_refused_text(self)
    }

    /// Whether Save must stop because a draft cannot be committed: a keymap
    /// trigger that does not parse, a fast grid (#1672) that is refused, or
    /// an open pitch label holding refused text (#2792), which stays open
    /// and outlined. Each refusal is reported where its fields are; the
    /// dialog stays open with the typed text kept, and nothing is committed.
    pub(super) fn refuse_invalid_save_drafts(&mut self) -> bool {
        refuse_invalid_save_drafts(self)
    }
}

fn snap_label_holds_refused_text(app: &Signex) -> bool {
    let ui = &app.ui_state;
    ui.preferences_pages
        .pages_view
        .snap_label_refused(&ui.preferences_draft_fast_grids, &ui.i18n)
}

fn refuse_invalid_save_drafts(app: &mut Signex) -> bool {
    if app.snap_label_holds_refused_text() {
        app.recompute_preferences_dirty();
        return true;
    }
    let keymap_invalid = app
        .ui_state
        .preferences_keymap_editor
        .has_invalid_trigger_drafts();
    if keymap_invalid {
        app.ui_state
            .preferences_keymap_status
            .set(signex_i18n::Translatable::new(
                signex_i18n::shortcut_ids::PREF_KEYMAP_STATUS_FIX_INVALID,
            ));
    }
    let fast_grid_invalid = app.ui_state.refuse_invalid_fast_grid_drafts();
    // #2868: a PCB Defaults field holding text it refuses shows why.
    let pcb_defaults_invalid = !app.ui_state.preferences_pcb_defaults.refused.is_empty();
    if keymap_invalid || fast_grid_invalid || pcb_defaults_invalid {
        app.recompute_preferences_dirty();
        return true;
    }
    false
}
