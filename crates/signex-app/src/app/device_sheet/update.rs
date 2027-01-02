//! Update from Library (#3511, mockup row 230 state 3): a device sheet
//! symbol takes its library sheet's ports as one undo step
//! (`Command::ApplyLibrarySheetPorts`). A removed port's entry goes and ERC
//! flags the wire left dangling; wires are not touched. Greyed, with the
//! reason, while the library is closed, its sheet is unread or unreadable,
//! or nothing differs. Also the facts the context menu and Properties show
//! for a device sheet symbol.

use std::path::Path;

use signex_engine::{Command, DevicePortChanges};
use signex_i18n::{I18n, MessageId, ids, t};
use signex_types::schematic::{ChildSheet, LibrarySheetLink};
use uuid::Uuid;

use super::stale::DeviceSymbolStatus;
use crate::app::Signex;
use crate::app::command::RunShown;
use crate::app::handlers::dock::row_edit::row_edit_reporting;
use crate::app::sheet_in_view::engine_in_view;

/// What a device sheet symbol's menu rows and Properties section show.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceSheetFacts {
    pub symbol: Uuid,
    pub link: LibrarySheetLink,
    /// The library sheet's name, as the link above the symbol names it.
    pub sheet_name: String,
    /// Why Update from Library is greyed; `None` while it is live.
    pub update_blocked: Option<MessageId>,
    /// How the library sheet's ports differ, when the check found that.
    pub changes: Option<DevicePortChanges>,
}

/// The warning pill of a symbol whose library sheet's ports differ by
/// `changes`: "Library sheet changed: 1 port added, 1 removed".
pub(crate) fn stale_pill(i18n: &I18n, changes: &DevicePortChanges) -> String {
    let (added, removed) = (changes.added.len(), changes.removed.len());
    let line = match changes.changed.len() {
        0 => t!(
            i18n,
            ids::SHEET_SYNC_DEVICE_STALE_PILL,
            "added" => added,
            "removed" => removed
        ),
        changed => t!(
            i18n,
            ids::SHEET_SYNC_DEVICE_STALE_PILL_CHANGED,
            "added" => added,
            "removed" => removed,
            "changed" => changed
        ),
    };
    line.into_string()
}

/// What a device sheet symbol's canvas marks show: its link, the library
/// sheet's name and how its ports differ, borrowed from the Model.
pub(crate) struct DeviceSheetMark<'a> {
    pub link: &'a LibrarySheetLink,
    pub sheet_name: String,
    pub changes: Option<&'a DevicePortChanges>,
}

#[cfg(test)]
thread_local! {
    /// Test probe: how many times this thread worked out Update from
    /// Library for a symbol.
    pub(crate) static LIBRARY_UPDATE_CHECKS: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

impl Signex {
    /// Whether the library named `name` is open.
    pub(crate) fn device_library_is_open(&self, name: &str) -> bool {
        (self.library.open_libraries.iter())
            .any(|library| library.display_name == name && library.root_dir().is_some())
    }

    /// The command Update from Library runs on `symbol`, or the reason it
    /// is greyed. A symbol that is no device sheet symbol has no update.
    pub(crate) fn library_update_of(&self, symbol: &ChildSheet) -> Result<Command, MessageId> {
        #[cfg(test)]
        LIBRARY_UPDATE_CHECKS.with(|n| n.set(n.get() + 1));
        let Some(link) = symbol.library_sheet.as_ref() else {
            return Err(ids::SHEET_SYNC_DEVICE_WHY_CURRENT);
        };
        if !self.device_library_is_open(&link.library) {
            return Err(ids::SHEET_SYNC_DEVICE_WHY_CLOSED);
        }
        match self.ui_state.device_sheet.checks.library_sheet(link) {
            None => Err(ids::SHEET_SYNC_DEVICE_WHY_READING),
            Some(Err(_)) => Err(ids::SHEET_SYNC_DEVICE_WHY_UNREADABLE),
            Some(Ok(sheet)) => signex_engine::update_from_library_command(symbol, sheet)
                .ok_or(ids::SHEET_SYNC_DEVICE_WHY_CURRENT),
        }
    }

    /// The facts of the device sheet symbol `symbol` on the sheet at
    /// `sheet`; `None` when it is not one.
    pub(crate) fn device_sheet_facts(
        &self,
        sheet: &Path,
        symbol: Uuid,
    ) -> Option<DeviceSheetFacts> {
        let document = self.document_state.engines.get(sheet)?.document();
        let found = document.child_sheets.iter().find(|s| s.uuid == symbol)?;
        let mark = self.device_sheet_mark(sheet, found)?;
        Some(DeviceSheetFacts {
            symbol,
            link: mark.link.clone(),
            sheet_name: mark.sheet_name,
            update_blocked: self.library_update_of(found).err(),
            changes: mark.changes.cloned(),
        })
    }

    /// What the canvas marks of the device sheet symbol `symbol` on the
    /// sheet at `sheet` show; `None` when it is not one. Unlike
    /// `device_sheet_facts` it works out no Update from Library, as the
    /// view reads it on every frame.
    pub(crate) fn device_sheet_mark<'a>(
        &'a self,
        sheet: &Path,
        symbol: &'a ChildSheet,
    ) -> Option<DeviceSheetMark<'a>> {
        let link = symbol.library_sheet.as_ref()?;
        let checks = &self.ui_state.device_sheet.checks;
        let changes = match checks.check(sheet, symbol.uuid).map(|check| &check.status) {
            Some(DeviceSymbolStatus::Differs(changes)) => Some(changes),
            _ => None,
        };
        let read = checks
            .library_sheet(link)
            .and_then(|read| read.as_ref().ok());
        Some(DeviceSheetMark {
            link,
            sheet_name: super::listing::sheet_name(read.map(|sheet| &**sheet), &link.path),
            changes,
        })
    }

    /// Update from Library on the device sheet symbol `symbol` of the sheet
    /// in view (an undocked window's, from its menu), as one undo step.
    /// A greyed update says why in Messages.
    pub(super) fn update_from_library(&mut self, symbol: Uuid) {
        let i18n = self.ui_state.i18n.clone();
        let found = engine_in_view(self).and_then(|engine| {
            let document = engine.document();
            document
                .child_sheets
                .iter()
                .find(|s| s.uuid == symbol)
                .cloned()
        });
        let Some(found) = found else {
            return;
        };
        let refused = |why: String| {
            let line = t!(i18n, ids::SHEET_SYNC_DEVICE_LOG_UPDATE_REFUSED, "why" => why);
            crate::diagnostics::log_worded_warning(line.into_string());
        };
        let command = match self.library_update_of(&found) {
            Ok(command) => command,
            Err(why) => return refused(t!(i18n, why).into_string()),
        };
        match row_edit_reporting(self, RunShown::COMMAND, vec![command]) {
            Ok(true) => {}
            Ok(false) => {
                return refused(t!(i18n, ids::SHEET_SYNC_DEVICE_WHY_CURRENT).into_string());
            }
            Err(why) => return refused(why),
        }
        let library = found.library_sheet.map(|link| link.library);
        let line = t!(
            i18n,
            ids::SHEET_SYNC_DEVICE_LOG_UPDATED,
            "name" => found.name,
            "library" => library.unwrap_or_default()
        );
        crate::diagnostics::log_worded_info(line.into_string());
    }
}
