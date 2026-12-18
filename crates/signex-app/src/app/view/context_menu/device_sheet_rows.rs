//! The Sheet Actions rows of a selected device sheet symbol (#3511, mockup
//! row 230 state 3): Update from Library (greyed with the reason while the
//! library is closed or nothing differs), Open Device Sheet, then the child
//! sheet rows greyed with the reason: a device sheet's ports come from its
//! library sheet, and its child is a library file no sync may write.

use super::*;

use super::items::{dd_cmd_disabled, dd_disabled, dd_kb, text};
use crate::app::DeviceSheetMsg;
use crate::icons as ic;
use signex_i18n::{I18n, MessageId, ids};
use signex_types::schematic::SelectedKind;
use signex_types::theme::ThemeId;
use signex_widgets::active_bar_dropdown::DropdownEntry;

/// A selected device sheet symbol, as its rows need it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct DeviceSheetRows {
    pub(super) symbol: uuid::Uuid,
    /// Why Update from Library is greyed; `None` while it is live.
    pub(super) update_blocked: Option<MessageId>,
}

/// The child sheet rows that never apply to a device sheet symbol.
const GREYED: [&str; 3] = [
    "create_sheet_from_sheet_symbol",
    "sync_sheet_pins",
    "sync_sheet_entries",
];

/// `entry` with `reason` as its tooltip, when it is a row.
fn with_tooltip(entry: DropdownEntry<Message>, reason: String) -> DropdownEntry<Message> {
    match entry {
        DropdownEntry::Item(item) => DropdownEntry::Item(item.tooltip(reason)),
        other => other,
    }
}

/// The rows of `device`, in place of a sheet symbol's child sheet rows.
pub(super) fn device_sheet_entries(
    i18n: &I18n,
    tid: ThemeId,
    device: DeviceSheetRows,
    hint: &dyn Fn(&str) -> String,
) -> Vec<DropdownEntry<Message>> {
    let update_label = text(i18n, ids::SHEET_SYNC_DEVICE_UPDATE);
    let book = Some(ic::icon_start_book(tid));
    let update = match device.update_blocked {
        None => dd_kb(
            book,
            &update_label,
            "",
            ContextAction::DeviceSheet(DeviceSheetMsg::UpdateFromLibraryRequested(device.symbol)),
        ),
        Some(why) => with_tooltip(dd_disabled(book, &update_label, None), text(i18n, why)),
    };
    let open = dd_kb(
        Some(ic::icon_dd_open_child_sheet(tid)),
        &text(i18n, ids::SHEET_SYNC_DEVICE_OPEN),
        "",
        ContextAction::OpenChildSheet,
    );
    let ports = text(i18n, ids::SHEET_SYNC_DEVICE_WHY_PORTS);
    let mut rows = vec![update, open];
    rows.extend(
        GREYED.map(|id| with_tooltip(dd_cmd_disabled(i18n, None, id, &hint(id)), ports.clone())),
    );
    rows
}

impl Signex {
    /// The first selected sheet symbol on the sheet `window_id` shows, when
    /// it is a device sheet symbol.
    pub(super) fn device_sheet_rows(&self, window_id: iced::window::Id) -> Option<DeviceSheetRows> {
        device_sheet_rows(self, window_id)
    }
}

fn device_sheet_rows(app: &Signex, window_id: iced::window::Id) -> Option<DeviceSheetRows> {
    let canvas = app.interaction_state.canvas_for_window(window_id);
    let item = (canvas.selected.iter()).find(|item| item.kind == SelectedKind::ChildSheet)?;
    let docs = &app.document_state;
    let sheet = docs.sheet_path_for_window(window_id, &app.ui_state)?;
    let facts = app.device_sheet_facts(sheet, item.uuid)?;
    Some(DeviceSheetRows {
        symbol: facts.symbol,
        update_blocked: facts.update_blocked,
    })
}

#[cfg(test)]
#[path = "device_sheet_rows_tests.rs"]
mod tests;
