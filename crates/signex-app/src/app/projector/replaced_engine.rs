//! GUI state that points into a schematic engine about to be replaced.

use crate::app::Signex;

impl Signex {
    /// Whether the open inline text edit targets an object of the engine at
    /// `path`.
    pub(crate) fn text_edit_targets_sheet_at(&self, path: &std::path::Path) -> bool {
        use signex_types::schematic::SelectedKind;
        let (Some(edit), Some(engine)) = (
            self.interaction_state.editing_text.as_ref(),
            self.document_state.engines.get(path),
        ) else {
            return false;
        };
        let sheet = engine.document();
        match edit.kind {
            SelectedKind::Label => sheet.labels.iter().any(|l| l.uuid == edit.uuid),
            SelectedKind::TextNote => sheet.text_notes.iter().any(|t| t.uuid == edit.uuid),
            SelectedKind::SymbolRefField | SelectedKind::SymbolValField | SelectedKind::Symbol => {
                sheet.symbols.iter().any(|s| s.uuid == edit.uuid)
            }
            _ => false,
        }
    }

    /// Draw an engine install behind a tab not in view: its `notices` to
    /// Messages and, when it went in, every window on the sheet redrawn from
    /// it, so none keeps drawing the replaced engine or selecting its objects.
    /// Returns whether it went in.
    pub(crate) fn project_replaced_engine(
        &mut self,
        path: &std::path::Path,
        install: crate::app::state::SheetInstall,
    ) -> bool {
        super::log_notices(&self.ui_state.i18n, &install.notices);
        if install.installed {
            self.refresh_slots_from_engine(
                path,
                false,
                crate::schematic_runtime::RenderInvalidation::FULL,
                true,
            );
        }
        install.installed
    }

    /// A restore replaces (or drops) the engine behind the visible schematic,
    /// just now or in the next step. Inline text, a pending move and the
    /// selection point into the old document, so they must not outlive it.
    pub(crate) fn discard_state_of_replaced_engine(&mut self) {
        if !self.has_text_typed_elsewhere() {
            self.interaction_state.editing_text = None;
        }
        self.cancel_move_pick();
        self.interaction_state.active_canvas_mut().selected.clear();
        self.update_selection_info();
    }
}
