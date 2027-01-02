//! Open Device Sheet (#3511, mockup row 230 state 4): descending into a
//! device sheet symbol opens its library sheet, read-only, from the open
//! library of the link's name. The link's path is resolved under that
//! library's folder and the file is read confined to it
//! (`library_read`), off the update thread. The opened sheet carries its
//! library (`SheetUnknown::library_device`), so every edit is refused with
//! the library reason and the read-only badge names the library.

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_i18n::{ids, t};
use signex_types::schematic::{LibrarySheetLink, SchematicSheet};

use super::DeviceSheetMsg;
use super::library_read::{library_sheet_file, read_library_sheet};
use crate::app::handlers::canvas::sheet_start_refusal;
use crate::app::{Message, Signex};

impl Signex {
    /// Open the library sheet `link` names, read-only. From an undocked
    /// window the open runs on the main window afterwards, as a descent
    /// does.
    pub(crate) fn open_device_sheet(&mut self, link: LibrarySheetLink) -> Task<Message> {
        if self.interaction_state.acting_window.is_some() {
            return Task::done(Message::from(DeviceSheetMsg::OpenRequested(link)));
        }
        let i18n = self.ui_state.i18n.clone();
        let root = (self.device_libraries().into_iter())
            .find(|library| library.name == link.library)
            .map(|library| library.root);
        let Some(root) = root else {
            let line = t!(i18n, ids::SHEET_SYNC_DEVICE_LOG_OPEN_CLOSED, "library" => link.library);
            crate::diagnostics::log_worded_warning(line.into_string());
            return Task::none();
        };
        let file = match library_sheet_file(&root, &link.path) {
            Ok(file) => file,
            Err(why) => {
                device_sheet_unreadable(&i18n, &link, why);
                return Task::none();
            }
        };
        if self.focus_open_sheet(&file) {
            return Task::none();
        }
        if let Some(why) = sheet_start_refusal(self, &file) {
            device_sheet_unreadable(&i18n, &link, why);
            return Task::none();
        }
        // The reads are small and few; they run inside the task's future.
        let path = link.path.clone();
        let read = async move { read_library_sheet(&root, &path) };
        Task::perform(read, move |result| {
            Message::from(DeviceSheetMsg::Opened {
                link: link.clone(),
                file: file.clone(),
                result: result.map(Arc::new),
            })
        })
    }

    /// The library sheet `link` names was read from `file`: its tab opens,
    /// read-only; a file that could not be read says why.
    pub(super) fn device_sheet_opened(
        &mut self,
        link: &LibrarySheetLink,
        file: PathBuf,
        result: Result<Arc<SchematicSheet>, String>,
    ) {
        let mut sheet = match result {
            Ok(sheet) => Arc::unwrap_or_clone(sheet),
            Err(why) => return device_sheet_unreadable(&self.ui_state.i18n, link, why),
        };
        // Opened another way while it was read: that tab shows it.
        if self.focus_open_sheet(&file) {
            return;
        }
        sheet.unknown.library_device = Some(link.library.clone());
        let title = super::listing::sheet_name(None, &link.path);
        self.open_schematic_tab(file, title, sheet);
    }
}

/// Say in Messages that the library sheet `link` names cannot be read.
fn device_sheet_unreadable(i18n: &signex_i18n::I18n, link: &LibrarySheetLink, why: String) {
    let line = t!(
        i18n,
        ids::SHEET_SYNC_DEVICE_LOG_OPEN_FAILED,
        "path" => link.path.as_str(),
        "library" => link.library.as_str(),
        "why" => why
    );
    crate::diagnostics::log_worded_warning(line.into_string());
}
