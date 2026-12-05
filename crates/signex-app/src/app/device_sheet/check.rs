//! The stale check run after every update (#3511): the reads it starts for
//! newly opened sheets, the reads landing, and its Messages lines. The
//! decisions are `stale::DeviceSheetChecks`'.

use std::path::Path;
use std::sync::Arc;

use iced::Task;
use signex_i18n::{I18n, ids, t};
use signex_types::schematic::SchematicSheet;

use super::DeviceSheetMsg;
use super::library_read::read_library_sheets;
use super::stale::{DeviceNoteKind, DeviceSheetNote, LibrarySheetRead, device_symbols};
use crate::app::{Message, Signex};

impl Signex {
    /// Runs after every message: read the library sheets of the device
    /// sheet symbols on sheets that opened since, check every device sheet
    /// symbol again, and say each new finding once.
    pub(crate) fn sync_device_sheets(&mut self) -> Task<Message> {
        let engines = &self.document_state.engines;
        let any_device =
            (engines.values()).any(|engine| device_symbols(engine.document()).next().is_some());
        if !any_device && self.ui_state.device_sheet.checks.is_idle() {
            return Task::none();
        }
        let libraries = self.device_libraries();
        let mut sheets: Vec<(&Path, &SchematicSheet)> = (engines.iter())
            .map(|(path, engine)| (path.as_path(), engine.document()))
            .collect();
        sheets.sort_by_key(|(path, _)| *path);
        let checks = &mut self.ui_state.device_sheet.checks;
        let planned = checks.plan(libraries, &sheets);
        for note in checks.refresh(&sheets) {
            let line = note_line(&self.ui_state.i18n, &note);
            // Whole: the line starts with the sheet and names the library.
            crate::diagnostics::log_worded_warning(line);
        }
        let Some((epoch, jobs)) = planned else {
            return Task::none();
        };
        // The reads are small and few; they run inside the task's future.
        let read = async move { read_library_sheets(&jobs) };
        Task::perform(read, move |reads| {
            Message::from(DeviceSheetMsg::LibrarySheetsRead {
                epoch,
                reads: Arc::new(reads),
            })
        })
    }

    /// Reads of `epoch` landed: the next pass checks against them, and
    /// Properties shows the new state of a selected symbol.
    pub(super) fn library_sheets_read(&mut self, epoch: u64, reads: &[LibrarySheetRead]) {
        if self.ui_state.device_sheet.checks.take_reads(epoch, reads) {
            self.update_selection_info();
        }
    }
}

/// The Messages line of `note`.
pub(crate) fn note_line(i18n: &I18n, note: &DeviceSheetNote) -> String {
    let sheet = (note.sheet.file_name()).map_or_else(
        || note.sheet.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let (name, library) = (note.name.as_str(), note.key.library.as_str());
    let path = note.key.path.as_str();
    let line = match &note.kind {
        DeviceNoteKind::Differs => t!(
            i18n,
            ids::SHEET_SYNC_DEVICE_LOG_DIFFERS,
            "sheet" => sheet,
            "name" => name,
            "library" => library
        ),
        DeviceNoteKind::Closed => t!(
            i18n,
            ids::SHEET_SYNC_DEVICE_LOG_CLOSED,
            "sheet" => sheet,
            "name" => name,
            "library" => library
        ),
        DeviceNoteKind::CannotRead(why) => t!(
            i18n,
            ids::SHEET_SYNC_DEVICE_LOG_CANNOT_READ,
            "sheet" => sheet,
            "name" => name,
            "path" => path,
            "library" => library,
            "why" => why.as_str()
        ),
        DeviceNoteKind::Replaced => t!(
            i18n,
            ids::SHEET_SYNC_DEVICE_LOG_REPLACED,
            "sheet" => sheet,
            "name" => name,
            "path" => path,
            "library" => library
        ),
    };
    line.into_string()
}
