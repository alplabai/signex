//! Device Sheet Symbol (#3511, mockup row 230): Active Bar ▸ Sheet Symbol ▾
//! ▸ Device Sheet Symbol opens a picker of the device sheets of the open
//! libraries (the `.snxsch` files in each one's `devices/` folder, read off
//! the update thread); Place puts the picked sheet's symbol on the cursor as
//! `Tool::DeviceSheet`, and each click places it as one undo step
//! (`Command::PlaceChildSheet`) with its library link and an entry per port
//! of the library sheet. No child sheet file is made: the child is the
//! library sheet. A placed symbol is checked against its library sheet when
//! its sheet opens (`stale`), Update from Library applies a change
//! (`update`), and Open Device Sheet opens the library sheet read-only
//! (`open`). The rules: docs/DECISIONS.md, 2026-12-04.

mod check;
mod library_read;
mod listing;
mod open;
mod picker;
mod place;
mod stale;
mod update;

#[cfg(test)]
mod stale_tests;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_types::schematic::{LibrarySheetLink, SchematicSheet};
use uuid::Uuid;

pub use listing::{DeviceSheet, DeviceSheetListing};
pub use picker::DeviceSheetPicker;
use stale::{DeviceSheetChecks, LibrarySheetRead};
pub use update::DeviceSheetFacts;
pub(crate) use update::stale_pill;

use crate::app::{Message, Signex};
use crate::canvas::PlacementGhost;

impl From<DeviceSheetMsg> for Message {
    fn from(msg: DeviceSheetMsg) -> Self {
        Self::Edit(crate::app::EditMsg::DeviceSheet(msg))
    }
}

/// What happened in the Device Sheet Symbol picker.
#[derive(Debug, Clone)]
pub enum DeviceSheetMsg {
    /// The Active Bar, a menu row, the palette or a key asked for the picker.
    Requested,
    /// Read `generation` of the open libraries' device sheets finished.
    Listed {
        generation: u64,
        result: Result<Arc<DeviceSheetListing>, String>,
    },
    SearchEdited(String),
    /// A card was clicked: its index in the listing.
    CardPicked(usize),
    /// A card was double-clicked: picked and placed.
    CardDoubleClicked(usize),
    PlaceRequested,
    CancelRequested,
    /// The stale check's reads of `epoch` finished.
    LibrarySheetsRead {
        epoch: u64,
        reads: Arc<Vec<LibrarySheetRead>>,
    },
    /// Update from Library on this device sheet symbol of the sheet edits
    /// go to.
    UpdateFromLibraryRequested(Uuid),
    /// Open Device Sheet: the library sheet the link names, read-only.
    OpenRequested(LibrarySheetLink),
    /// The read for Open Device Sheet finished: the sheet read from `file`.
    Opened {
        link: LibrarySheetLink,
        file: PathBuf,
        result: Result<Arc<SchematicSheet>, String>,
    },
}

/// The device sheet symbol on the cursor, waiting for its clicks.
pub struct DeviceSheetPlacing {
    pub sheet: DeviceSheet,
    /// The sheet it was picked for; a click elsewhere places nothing.
    pub target: PathBuf,
    /// The symbol as drawn at the cursor.
    pub ghost: PlacementGhost,
}

/// The tool's state in the model.
#[derive(Default)]
pub struct DeviceSheetUi {
    /// The picker, while open.
    pub picker: Option<DeviceSheetPicker>,
    /// Generation of the newest listing read, outside the picker so a
    /// reopened picker never takes an older read.
    pub reads: u64,
    /// The device sheet on the cursor while `Tool::DeviceSheet` is armed.
    pub placing: Option<Box<DeviceSheetPlacing>>,
    /// The stale check of the placed device sheet symbols.
    pub checks: DeviceSheetChecks,
}

impl Signex {
    pub(crate) fn dispatch_device_sheet(&mut self, msg: DeviceSheetMsg) -> Task<Message> {
        let task = match msg {
            DeviceSheetMsg::Requested => self.open_device_sheet_picker(),
            DeviceSheetMsg::Listed { generation, result } => {
                self.device_sheets_listed(generation, result);
                Task::none()
            }
            DeviceSheetMsg::SearchEdited(query) => {
                if let Some(picker) = self.ui_state.device_sheet.picker.as_mut() {
                    picker.set_query(query);
                }
                Task::none()
            }
            DeviceSheetMsg::CardPicked(index) => {
                if let Some(picker) = self.ui_state.device_sheet.picker.as_mut() {
                    picker.pick(index);
                }
                Task::none()
            }
            DeviceSheetMsg::CardDoubleClicked(index) => {
                if let Some(picker) = self.ui_state.device_sheet.picker.as_mut() {
                    picker.pick(index);
                }
                self.place_picked_device_sheet()
            }
            DeviceSheetMsg::PlaceRequested => self.place_picked_device_sheet(),
            DeviceSheetMsg::CancelRequested => {
                self.ui_state.device_sheet.picker = None;
                Task::none()
            }
            DeviceSheetMsg::LibrarySheetsRead { epoch, reads } => {
                self.library_sheets_read(epoch, &reads);
                Task::none()
            }
            DeviceSheetMsg::UpdateFromLibraryRequested(symbol) => {
                self.update_from_library(symbol);
                Task::none()
            }
            DeviceSheetMsg::OpenRequested(link) => self.open_device_sheet(link),
            DeviceSheetMsg::Opened { link, file, result } => {
                self.device_sheet_opened(&link, file, result);
                Task::none()
            }
        };
        Task::batch([task, self.finish_update()])
    }
}
