//! Footprint Library panel handlers — the methods behind the
//! `FpLibrary*` dock-panel messages that manage the *envelope* of
//! internal footprints on the active `.snxfpt` editor (open sibling,
//! select / add / delete / edit / place an internal footprint). The
//! dispatcher in `mod.rs` routes these panel messages here.
//!
//! Pure code motion out of the former `sch_library.rs` god-file
//! (ADR-0001 #163); zero behaviour change.

use iced::Task;

use super::super::*;

impl Signex {
    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_library_open_sibling(
        &mut self,
        sibling_path: &std::path::Path,
    ) -> Task<Message> {
        handle_fp_library_open_sibling(self, sibling_path)
    }

    // v0.18.8 — Footprint Library panel internal-row select.
    // Stores `panel_selected_idx` on the active footprint
    // editor so the row tints + button row gates correctly.
    // Independent of `active_idx`: only the Edit button (or
    // a double-click hook later) promotes selection to active.
    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_library_select_internal(
        &mut self,
        idx: &usize,
    ) -> bool {
        handle_fp_library_select_internal(self, idx)
    }

    // v0.18.8 — `+ Add` button. Routes through the existing
    // `FootprintAddNewSibling` dispatcher which appends an
    // empty Footprint and switches `active_idx` onto it.
    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_library_add_internal(
        &mut self,
    ) -> Task<Message> {
        handle_fp_library_add_internal(self)
    }

    // v0.18.8 — `Delete` button. Removes the selected
    // footprint from the envelope. Refuses to remove the
    // last remaining footprint (an empty FootprintFile would
    // fail to load on next open).
    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_library_delete_internal(
        &mut self,
        idx: &usize,
    ) -> bool {
        handle_fp_library_delete_internal(self, idx)
    }

    // v0.18.8 — `Edit` button. Promotes the panel selection
    // to `active_idx` via the existing
    // `FootprintSelectActiveIdx` dispatcher.
    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_library_edit_internal(
        &mut self,
        idx: &usize,
    ) -> Task<Message> {
        handle_fp_library_edit_internal(self, idx)
    }
}

fn handle_fp_library_open_sibling(
    app: &mut Signex,
    sibling_path: &std::path::Path,
) -> Task<Message> {
    // v0.14.2 — open the sibling .snxfpt as a new tab
    // (or activate an existing tab if it's already open)
    // via the existing primitive-open flow.
    let task = app.handle_open_primitive(sibling_path.to_path_buf());
    app.refresh_panel_ctx();
    task
}

fn handle_fp_library_select_internal(app: &mut Signex, idx: &usize) -> bool {
    if let Some(path) = app.active_footprint_editor_path() {
        if let Some(editor) = app.document_state.footprint_editors.get_mut(&path) {
            let last = editor.draft.file.footprints.len().saturating_sub(1);
            editor.gui.panel_selected_idx = Some((*idx).min(last));
        }
        app.refresh_panel_ctx();
    }
    true
}

fn handle_fp_library_add_internal(app: &mut Signex) -> Task<Message> {
    let mut follow = Task::none();
    if let Some(path) = app.active_footprint_editor_path() {
        follow = app.update(Message::Library(
            crate::library::messages::LibraryMessage::PrimitiveEditorEvent {
                path: path.clone(),
                msg: crate::library::messages::PrimitiveEdit::Footprint(
                    crate::library::messages::FootprintEditorMsg::AddNewSibling,
                ),
            },
        ));
        if let Some(editor) = app.document_state.footprint_editors.get_mut(&path) {
            // Mirror the panel selection onto the just-
            // added sibling so Delete/Edit immediately
            // operate on it.
            editor.gui.panel_selected_idx = Some(editor.draft.active_idx);
        }
        app.refresh_panel_ctx();
    }
    follow
}

fn handle_fp_library_delete_internal(app: &mut Signex, idx: &usize) -> bool {
    if let Some(path) = app.active_footprint_editor_path() {
        // The Import DXF card holds the sketch it lands in (#2818): a
        // delete under it would move the import onto another footprint.
        if app.footprint_dxf_holds(&path) {
            crate::app::handlers::pcb_dxf_sketch::log_footprint_line(
                signex_i18n::ids::BOARD_SKETCH_DXF_HELD_DELETE,
                &path,
            );
            return true;
        }
        if let Some(editor) = app.document_state.footprint_editors.get_mut(&path) {
            let last = editor.draft.file.footprints.len();
            if last > 1 && *idx < last {
                // The delete is its own undo step (#760): snapshot the
                // whole envelope first so Undo restores the deleted
                // footprint and leaves the previous edit alone.
                editor.push_history();
                editor.draft.file.footprints.remove(*idx);
                editor.draft.file.updated = chrono::Utc::now();
                // A sibling before the active one shifted it down a
                // slot: follow it. Otherwise clamp into range.
                let active_moved = *idx <= editor.draft.active_idx;
                editor.clear_edit_coalescing();
                if *idx < editor.draft.active_idx {
                    editor.draft.active_idx -= 1;
                } else if editor.draft.active_idx >= editor.draft.file.footprints.len() {
                    editor.draft.active_idx = editor.draft.file.footprints.len().saturating_sub(1);
                }
                // Re-derive canvas-side state only when the active
                // primitive actually changed.
                if active_moved {
                    editor.switch_to_active();
                }
                editor.gui.panel_selected_idx = None;
                editor.gui.canvas_cache.clear();
                app.document_state.mark_document_dirty(&path);
            } else if last == 1 {
                crate::diagnostics::log_warning(format!(
                    "{}: refused to delete the last footprint in the file",
                    path.display()
                ));
            } else if last > 1 {
                crate::diagnostics::log_warning(format!(
                    "{}: footprint delete index {} is out of range ({last} footprints)",
                    path.display(),
                    *idx
                ));
            }
        }
        app.refresh_panel_ctx();
    }
    true
}

fn handle_fp_library_edit_internal(app: &mut Signex, idx: &usize) -> Task<Message> {
    let mut follow = Task::none();
    if let Some(path) = app.active_footprint_editor_path() {
        follow = app.update(Message::Library(
            crate::library::messages::LibraryMessage::PrimitiveEditorEvent {
                path,
                msg: crate::library::messages::PrimitiveEdit::Footprint(
                    crate::library::messages::FootprintEditorMsg::SelectActiveIdx(*idx),
                ),
            },
        ));
        app.refresh_panel_ctx();
    }
    follow
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Regression (#99 part 1): this method used to return `bool` and
    /// discard `handle_open_primitive`'s `Task` via `let _ = ...`. This
    /// is a pure compile-time tripwire — the assignment only type-checks
    /// if the signature stays `fn(&mut Signex, &Path) -> Task<Message>`;
    /// it stops compiling (not merely failing) if that regresses back to
    /// `bool`. No runtime setup needed, so no `Signex::new()` / tempdir.
    #[test]
    fn open_sibling_returns_the_primitive_open_task() {
        const _: fn(&mut Signex, &std::path::Path) -> Task<Message> =
            Signex::handle_fp_library_open_sibling;
    }
}
