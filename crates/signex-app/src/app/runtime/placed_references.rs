//! Details' Placed section (#3283): feed the selected part's placed index
//! from the open project's loaded sheets after each update, and open a
//! placed reference on its sheet.

use iced::Task;
use signex_types::schematic::{SelectedItem, SelectedKind};
use std::path::PathBuf;
use uuid::Uuid;

use super::super::*;
use crate::app::handlers::canvas::{AfterOpen, SheetOpen};
use crate::panels::components_panel::table::placed::{LoadedSheet, PlacedSource};

impl Signex {
    /// Bring `Placed` up to date. Cheap when the selection and every loaded
    /// sheet's revision are as last time; with no part selected it reads no
    /// sheet.
    pub(crate) fn sync_placed_references(&mut self) {
        let docs = &self.document_state;
        let panel = &mut self.library.components_panel;
        let sheets = if panel.selected.is_some() {
            docs.engines
                .iter()
                .filter(|(path, _)| docs.document_project(path).is_some())
                .map(|(path, engine)| LoadedSheet {
                    path,
                    instance: engine.instance_id(),
                    revision: engine.revision(),
                    sheet: engine.document(),
                })
                .collect()
        } else {
            Vec::new()
        };
        let source = PlacedSource {
            project_open: !docs.projects.is_empty(),
            sheets,
        };
        panel.table.cache.sync_placed(
            panel.selected.as_ref(),
            &self.library.open_libraries,
            &source,
        );
    }

    /// A placed reference was pressed: show `sheet` (focus its tab, or read
    /// it off the update thread) and select `symbol_id` there, the way a
    /// search hit is revealed.
    pub(crate) fn open_placed_part(&mut self, sheet: PathBuf, symbol_id: Uuid) -> Task<Message> {
        let item = SelectedItem::new(symbol_id, SelectedKind::Symbol);
        self.open_sheet(
            sheet,
            SheetOpen::plain().then(AfterOpen::Reveal { item: Some(item) }),
        )
    }
}
