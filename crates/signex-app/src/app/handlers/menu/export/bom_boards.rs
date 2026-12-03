//! The BOM dialog's Boards field (#3463): the quantity Buy Qty and Ext.
//! Price are priced for, kept per project in `prefs.json`
//! (`crate::bom_boards`) so a re-export prices the same build. The write
//! runs off the UI thread; a failure is said in Messages.

use std::path::Path;
use std::sync::Arc;

use iced::Task;
use signex_i18n::{ids, t};

use crate::app::{BomPreviewMsg, Message, Signex};

impl Signex {
    /// The boards kept for the project `source` belongs to; 1 for a loose
    /// sheet or a project with none kept.
    pub(crate) fn kept_bom_boards(&self, source: &Path) -> u32 {
        self.document_state
            .document_project(source)
            .map_or(1, |project| {
                self.document_view.bom_boards.boards_for(&project.path)
            })
    }

    /// The Boards field changed: kept as typed, and a whole number of at
    /// least 1 reprices Buy Qty and Ext. Price for that many boards and is
    /// kept for the dialog's project.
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
        self.keep_bom_boards(&source, boards)
    }

    /// Keep `boards` for the project of `source` and write the key off the
    /// UI thread; nothing for a loose sheet or an unchanged quantity.
    fn keep_bom_boards(&mut self, source: &Path, boards: u32) -> Task<Message> {
        let Some(project) = self
            .document_state
            .document_project(source)
            .map(|project| project.path.clone())
        else {
            return Task::none();
        };
        let kept = &mut self.document_view.bom_boards;
        let Some(value) = kept.keep(&project, boards) else {
            return Task::none();
        };
        let sink = Arc::clone(&kept.store);
        crate::fonts::background_pref_merge(
            crate::bom_boards::PREFS_KEY,
            move || sink.write(&value),
            |result| Message::BomPreview(BomPreviewMsg::BoardsKept(result)),
        )
    }

    /// The kept quantity's write finished; a failure is said in Messages.
    pub(crate) fn bom_boards_kept(&mut self, result: Result<(), String>) {
        if let Err(why) = result {
            let line = t!(self.ui_state.i18n, ids::BOM_BOARDS_NOT_KEPT, "why" => why);
            crate::diagnostics::log_error_line(line.into_string());
            self.sync_diagnostics_panel_ctx();
        }
    }
}
