//! The BOM dialog's Boards field (#3463): the quantity Buy Qty and Ext.
//! Price are priced for. It is the project's Build quantity (#3715), the
//! one BOM Studio shows, saved in the project file: a new quantity here is
//! one undo step and leaves the project unsaved. A loose sheet prices one
//! board and keeps nothing.

use std::path::Path;

use iced::Task;
use signex_engine::ProjectBomCommand;

use crate::app::{Message, Signex};

impl Signex {
    /// The dialog opens on `source`: it ends the project's typing run, so
    /// what is typed in the dialog is an undo step of its own, and answers
    /// the project's Build quantity (1 for a loose sheet).
    pub(crate) fn open_dialog_boards(&mut self, source: &Path) -> u32 {
        let Some(id) = self.bom_dialog_project(source) else {
            return 1;
        };
        self.close_bom_typing(id);
        self.document_state
            .project_by_id(id)
            .map_or(1, |project| project.data.bom_build_quantity())
    }

    /// The project the dialog's sheet `source` belongs to.
    fn bom_dialog_project(&self, source: &Path) -> Option<crate::app::state::ProjectId> {
        self.document_state
            .document_project(source)
            .map(|project| project.id)
    }

    /// The Boards field changed: kept as typed, and a whole number of at
    /// least 1 reprices Buy Qty and Ext. Price for that many boards and is
    /// the dialog's project's Build quantity. What is typed in a row is one
    /// undo step.
    pub(crate) fn handle_bom_preview_boards_changed(&mut self, typed: String) -> Task<Message> {
        let Some(preview) = self.document_view.bom_preview.as_mut() else {
            return Task::none();
        };
        let boards = typed.trim().parse::<u32>().ok().filter(|&n| n >= 1);
        preview.boards_text = typed;
        let Some(boards) = boards.filter(|&n| n != preview.options.boards) else {
            return Task::none();
        };
        preview.options.boards = boards;
        let source = preview.source.clone();
        self.rerollup_bom_preview();
        if let Some(id) = self.bom_dialog_project(&source) {
            let edit = ProjectBomCommand::SetBuildQuantity(boards);
            self.bom_project_edit(id, &edit, signex_i18n::ids::BOM_STUDIO_SETTING_REFUSED);
        }
        Task::none()
    }

    /// Enter in the Boards field: the typing ends, so the next quantity
    /// typed is an undo step of its own.
    pub(crate) fn handle_bom_preview_boards_submitted(&mut self) {
        let source = self
            .document_view
            .bom_preview
            .as_ref()
            .map(|preview| preview.source.clone());
        if let Some(id) = source.and_then(|source| self.bom_dialog_project(&source)) {
            self.close_bom_typing(id);
        }
    }
}
