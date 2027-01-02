//! Opening the picker, the listing it waits for, and the tool: the picked
//! device sheet's symbol on the cursor and the click that places it.

use std::path::PathBuf;
use std::sync::Arc;

use crate::app::engine_ids::app_ids;
use iced::Task;
use signex_engine::PlacementPayload;
use signex_i18n::{ids, t};
use signex_types::schematic::{Point, SchematicSheet};

use super::listing::{DeviceLibrary, DeviceSheet, DeviceSheetListing, read_device_sheets};
use super::{DeviceSheetMsg, DeviceSheetPicker, DeviceSheetPlacing};
use crate::app::command::RunShown;
use crate::app::handlers::dock::row_edit::{refuse_early, row_edit};
use crate::app::sheet_in_view::engine_in_view;
use crate::app::{Message, Signex, Tool, ToolMessage};
use crate::canvas::PlacementGhost;

impl Signex {
    /// Open the picker on the active sheet and read the open libraries'
    /// device sheets off the update thread.
    pub(super) fn open_device_sheet_picker(&mut self) -> Task<Message> {
        let Some(target) = self.device_sheet_target() else {
            return Task::none();
        };
        let libraries = self.device_libraries();
        let ui = &mut self.ui_state.device_sheet;
        ui.reads += 1;
        let generation = ui.reads;
        ui.picker = Some(DeviceSheetPicker::new(generation, target));
        // The reads are small and few; they run inside the task's future.
        let read = async move { read_device_sheets(&libraries) };
        Task::perform(read, move |listing| {
            Message::from(DeviceSheetMsg::Listed {
                generation,
                result: Ok(Arc::new(listing)),
            })
        })
    }

    /// The sheet a device sheet symbol lands on: the active schematic, when
    /// it takes an edit. A read-only sheet says why in Messages itself.
    fn device_sheet_target(&mut self) -> Option<PathBuf> {
        if !self.has_active_schematic() {
            let line = t!(self.ui_state.i18n, ids::SHEET_SYNC_DEVICE_LOG_NO_SHEET);
            crate::diagnostics::log_worded_warning(line.into_string());
            return None;
        }
        if refuse_early(self).is_some() {
            return None;
        }
        self.sheet_in_view().map(std::path::Path::to_path_buf)
    }

    /// Each open library by the name it is opened by, and its folder.
    pub(super) fn device_libraries(&self) -> Vec<DeviceLibrary> {
        self.library
            .open_libraries
            .iter()
            .filter_map(|library| {
                Some(DeviceLibrary {
                    name: library.display_name.clone(),
                    root: library.root_dir()?.to_path_buf(),
                })
            })
            .collect()
    }

    /// Read `generation` landed: the picker shows it, and each file that
    /// could not be read is said in Messages.
    pub(super) fn device_sheets_listed(
        &mut self,
        generation: u64,
        result: Result<Arc<DeviceSheetListing>, String>,
    ) {
        let i18n = self.ui_state.i18n.clone();
        let Some(picker) = self.ui_state.device_sheet.picker.as_mut() else {
            return;
        };
        if picker.generation != generation {
            return;
        }
        let listing = result.unwrap_or_else(|why| {
            let line = t!(i18n, ids::SHEET_SYNC_DEVICE_LOG_LISTING_FAILED, "why" => why);
            crate::diagnostics::log_worded_warning(line.into_string());
            Arc::default()
        });
        for why in &listing.unreadable {
            let line = t!(i18n, ids::SHEET_SYNC_DEVICE_LOG_UNREADABLE, "why" => why.as_str());
            crate::diagnostics::log_worded_warning(line.into_string());
        }
        picker.take_listing(listing);
    }

    /// Place: the picker closes and the picked sheet's symbol goes on the
    /// cursor. With nothing picked the picker stays open.
    pub(super) fn place_picked_device_sheet(&mut self) -> Task<Message> {
        let Some(picker) = self.ui_state.device_sheet.picker.take() else {
            return Task::none();
        };
        let Some(sheet) = picker.picked_sheet().cloned() else {
            self.ui_state.device_sheet.picker = Some(picker);
            return Task::none();
        };
        if !self.document_state.engines.contains_key(&picker.target) {
            let line = t!(
                self.ui_state.i18n,
                ids::SHEET_SYNC_DEVICE_LOG_TARGET_GONE,
                "path" => picker.target.display().to_string()
            );
            crate::diagnostics::log_worded_warning(line.into_string());
            return Task::none();
        }
        self.arm_device_sheet(sheet, picker.target)
    }

    /// Arm `Tool::DeviceSheet` with `sheet` on the cursor for `target`.
    fn arm_device_sheet(&mut self, sheet: DeviceSheet, target: PathBuf) -> Task<Message> {
        let task = self.update(Message::Tool(ToolMessage::SelectTool(Tool::DeviceSheet)));
        let ghost = device_sheet_ghost(&sheet);
        self.interaction_state.active_canvas_mut().tool_preview = Some(sheet.name.clone());
        self.ui_state.device_sheet.placing = Some(Box::new(DeviceSheetPlacing {
            sheet,
            target,
            ghost,
        }));
        task
    }

    /// One click while `Tool::DeviceSheet` is armed, at the point the caller
    /// snapped: the symbol lands with its top-left corner there, fitted to
    /// the library sheet's ports, as one undo step. The tool stays armed.
    pub(crate) fn place_device_sheet_click(&mut self, x: f64, y: f64) {
        let i18n = self.ui_state.i18n.clone();
        let Some(placing) = self.ui_state.device_sheet.placing.as_deref() else {
            return;
        };
        if self.sheet_in_view() != Some(placing.target.as_path()) {
            let line = t!(
                i18n,
                ids::SHEET_SYNC_DEVICE_LOG_OTHER_SHEET,
                "path" => placing.target.display().to_string()
            );
            crate::diagnostics::log_worded_warning(line.into_string());
            return;
        }
        let Some(engine) = engine_in_view(self) else {
            return;
        };
        let device = &placing.sheet;
        let name = signex_engine::unused_sheet_symbol_name(engine.document(), &device.name);
        let at = Point::new(x, y);
        let child_sheet = signex_engine::device_sheet_symbol(
            &device.sheet,
            device.link(),
            &name,
            (at, at),
            &mut app_ids(),
        );
        let entries = child_sheet.pins.len();
        let library = device.library.clone();
        let command = signex_engine::Command::PlaceChildSheet { child_sheet };
        let line = if row_edit(self, RunShown::ONE_EDIT_OVERLAY_KEPT, vec![command]) {
            t!(
                i18n,
                ids::SHEET_SYNC_DEVICE_LOG_PLACED,
                "name" => name,
                "library" => library,
                "entries" => entries
            )
        } else {
            t!(i18n, ids::SHEET_SYNC_DEVICE_LOG_REFUSED)
        };
        crate::diagnostics::log_worded_info(line.into_string());
    }
}

/// The symbol of `sheet` with its top-left corner at the origin, as the
/// ghost draws it at the cursor: what a click places there.
fn device_sheet_ghost(sheet: &DeviceSheet) -> PlacementGhost {
    let origin = Point::new(0.0, 0.0);
    let symbol = signex_engine::device_sheet_symbol(
        &sheet.sheet,
        sheet.link(),
        &sheet.name,
        (origin, origin),
        &mut app_ids(),
    );
    let fragment = SchematicSheet {
        child_sheets: vec![symbol],
        ..SchematicSheet::default()
    };
    PlacementGhost::new(&PlacementPayload::new(fragment))
}
