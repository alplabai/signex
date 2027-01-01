//! The schematic exports of the window as work that starts once their project
//! is of one state (#4445). The file is picked already; each reads its sheets
//! and takes what it writes in the step it starts in, so nothing it writes
//! can come from a later state.

use std::path::PathBuf;

use iced::Task;
use signex_i18n::Translatable;
use signex_output::BomOptions;

use super::{bom, pdf_netlist};
use crate::app::command::queries::{ReadHold, SettledWork};
use crate::app::state::PdfExportRequest;
use crate::app::state::reads::ProjectReads;
use crate::app::{Message, Signex};
use crate::io_ports::SavePick;

/// Export PDF, to `pick`.
pub(super) struct PdfFile {
    pub(super) request: Box<PdfExportRequest>,
    pub(super) pick: SavePick,
}

/// Export Netlist of the sheets `source` belongs to, to `pick`.
pub(super) struct NetlistFile {
    pub(super) source: PathBuf,
    pub(super) pick: SavePick,
}

/// The BOM dialog's Export, to `pick`.
pub(super) struct BomFile {
    pub(super) source: PathBuf,
    pub(super) options: BomOptions,
    pub(super) pick: SavePick,
}

impl PdfFile {
    pub(super) fn start_settled(self, app: &mut Signex) -> Task<Message> {
        let read = (app.document_state).whole_read_of(&self.request.source, ProjectReads::Sheets);
        app.start_settled(read, Box::new(self))
    }
}

impl SettledWork for PdfFile {
    fn start(self: Box<Self>, app: &mut Signex, _hold: ReadHold) -> Task<Message> {
        pdf_netlist::write_pdf(app, *self.request, self.pick)
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        app.refuse_export(why);
        Task::none()
    }
}

impl NetlistFile {
    pub(super) fn start_settled(self, app: &mut Signex) -> Task<Message> {
        let read = (app.document_state).whole_read_of(&self.source, ProjectReads::Sheets);
        app.start_settled(read, Box::new(self))
    }
}

impl SettledWork for NetlistFile {
    fn start(self: Box<Self>, app: &mut Signex, _hold: ReadHold) -> Task<Message> {
        pdf_netlist::write_netlist(app, self.source, self.pick)
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        app.refuse_export(why);
        Task::none()
    }
}

impl BomFile {
    /// The board's own parts are read too, so an open board counts.
    pub(super) fn start_settled(self, app: &mut Signex) -> Task<Message> {
        let read = (app.document_state).whole_read_of(&self.source, ProjectReads::SheetsAndBoards);
        app.start_settled(read, Box::new(self))
    }
}

impl SettledWork for BomFile {
    fn start(self: Box<Self>, app: &mut Signex, _hold: ReadHold) -> Task<Message> {
        bom::write_bom(app, self.source, self.options, self.pick)
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        bom::end_bom_export(app, &self.source);
        app.refuse_export(why);
        Task::none()
    }
}
