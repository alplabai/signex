//! What a full-window surface would hide over the main window's canvas,
//! settled as it comes up (#4039): the in-place text editors commit as a
//! click elsewhere commits them, and the pickers and bar menus close, so
//! nothing typed is lost behind the surface and nothing hidden takes Esc.
//! See docs/DETACHED_MODALS.md, "Blocking-modal predicates".

use signex_i18n::{Translatable, ids};

use crate::app::Signex;

/// Settle the canvas's editors and menus before a surface covers it. A rich
/// note whose typed text cannot be applied as it stands refuses the surface:
/// the reason to show, with nothing changed.
pub(super) fn settle_canvas_editors(app: &mut Signex) -> Result<(), Translatable> {
    settle_rich_note_editor(app)?;
    commit_main_text_edit(app);
    close_canvas_menus(app);
    Ok(())
}

/// The rich note editor over the sheet in view: unchanged, it closes with
/// no undo step; changed and compiling without an error, it applies as one
/// undo step, as Apply does. An editor on a sheet not in view is not shown,
/// so it is left as it is.
fn settle_rich_note_editor(app: &mut Signex) -> Result<(), Translatable> {
    let Some(editor) = app.ui_state.rich_notes.editor.as_ref() else {
        return Ok(());
    };
    if editor.sheet != app.document_state.active_path {
        return Ok(());
    }
    if !editor.is_edited() {
        app.ui_state.rich_notes.editor = None;
        return Ok(());
    }
    if !crate::app::rich_note::typed_text_compiles(app) {
        return Err(Translatable::new(
            ids::WORKSPACE_LAYOUTS_FULL_WINDOW_NOTE_OPEN,
        ));
    }
    // Any other refusal (a held sheet, say) is said with its own reason.
    app.apply_rich_note_editor().map(drop).map_err(|refusal| {
        if !refusal.logged {
            crate::diagnostics::log_warning(refusal.reason.clone());
        }
        Translatable::new(ids::WORKSPACE_LAYOUTS_FULL_WINDOW_NOTE_REFUSED)
            .arg("why", refusal.reason)
    })
}

/// The main window's one-line text edit commits, as a click elsewhere
/// does; one in an undocked tab stays, since no surface covers that window.
fn commit_main_text_edit(app: &mut Signex) {
    if app.text_edit_undocked_window().is_some() {
        return;
    }
    if let Some(state) = app.interaction_state.editing_text.take() {
        app.commit_text_edit(state);
    }
}

/// The main window's grid picker, the zoom presets and the Active Bar and
/// board bar menus.
fn close_canvas_menus(app: &mut Signex) {
    let interaction = &mut app.interaction_state;
    if (interaction.grid_picker.as_ref()).is_some_and(|picker| picker.owner.is_none()) {
        interaction.grid_picker = None;
    }
    interaction.zoom_presets_open = false;
    interaction.active_bar_menu = None;
    interaction.pcb_bar_menu = None;
}
