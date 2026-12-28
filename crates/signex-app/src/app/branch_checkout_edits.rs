//! The `Edit` and `TextEdit` families while a branch switch's checkout runs
//! (#4079, #4080, #4081). Most of their messages are a person's actions and
//! are refused. Some are the result of a task started before the switch: a
//! file dialog's answer, a read, a write that already ran, or an answer a
//! command client or a dialog waits for. Those are held and run once the
//! checkout has reported back; each falls to its own stale check there. The
//! action sets are large, so each match defaults to refuse; every result is
//! named.

use super::DuringCheckout::{self, Hold, Refuse};
use crate::app::images::PlaceDialogMsg;
use crate::app::rich_note::RichNoteMsg;
use crate::app::{
    DeviceSheetMsg, EditMsg, ImagesMsg, PlacementExtrasMsg, RailRenameMsg, SheetSyncMsg, TablesMsg,
    TextEditMsg,
};

/// An `Edit` message: the timing results as `TimingMsg` sorts them, and the
/// results of pastes, placement extras, sheet symbols, device sheets, the
/// power port rename, tables and images held.
pub(super) fn edit_during_checkout(message: &EditMsg) -> DuringCheckout {
    match message {
        EditMsg::Timing(timing) => timing.during_checkout(),
        EditMsg::RailRename(rename) => rail_rename_during_checkout(rename),
        // The clipboard's answer, and the project's numbers a paste or the
        // Paste Array dialog's Next free waits for.
        EditMsg::PasteTextRead { .. } | EditMsg::PasteCountersSeeded { .. } => Hold,
        EditMsg::Extras(extras) => extras_during_checkout(extras),
        EditMsg::SheetSync(sync) => sheet_sync_during_checkout(sync),
        EditMsg::DeviceSheet(device) => device_sheet_during_checkout(device),
        EditMsg::Tables(tables) => tables_during_checkout(tables),
        EditMsg::Images(images) => images_during_checkout(images),
        _ => Refuse,
    }
}

/// A power port rename's three steps are all task results: a dropped one
/// would leave the rename running for good, blocking every later rename, or
/// lose its net warning. A held read or disk check that lands after files
/// moved is stale (the landing moves `documents_epoch`) and reads again.
fn rail_rename_during_checkout(message: &RailRenameMsg) -> DuringCheckout {
    match message {
        RailRenameMsg::Read { .. }
        | RailRenameMsg::DiskChecked { .. }
        | RailRenameMsg::NetsCompared(_) => Hold,
    }
}

/// A design block's or DXF file's pick and read, and the reuse listing a
/// command client waits for.
fn extras_during_checkout(message: &PlacementExtrasMsg) -> DuringCheckout {
    match message {
        PlacementExtrasMsg::DesignBlockPicked(_)
        | PlacementExtrasMsg::DesignBlockRead { .. }
        | PlacementExtrasMsg::ImportGraphicsPicked(_)
        | PlacementExtrasMsg::GraphicsRead { .. }
        | PlacementExtrasMsg::ReuseListed { .. } => Hold,
        _ => Refuse,
    }
}

/// Create Sheet Symbol From Sheet's pick and read, and the sync dialog's
/// child read and Apply's disk check, which the dialog waits for.
fn sheet_sync_during_checkout(message: &SheetSyncMsg) -> DuringCheckout {
    match message {
        SheetSyncMsg::CreateSymbolPicked { .. }
        | SheetSyncMsg::CreateSymbolRead(_)
        | SheetSyncMsg::ChildRead { .. }
        | SheetSyncMsg::DiskChecked { .. } => Hold,
        _ => Refuse,
    }
}

/// The picker's listing, the stale check's library sheet reads and Open
/// Device Sheet's read.
fn device_sheet_during_checkout(message: &DeviceSheetMsg) -> DuringCheckout {
    match message {
        DeviceSheetMsg::Listed { .. }
        | DeviceSheetMsg::LibrarySheetsRead { .. }
        | DeviceSheetMsg::Opened { .. } => Hold,
        _ => Refuse,
    }
}

/// The contents sheet's and a CSV export's writes, which already ran, a CSV
/// export's picked file and a CSV import's read.
fn tables_during_checkout(message: &TablesMsg) -> DuringCheckout {
    match message {
        TablesMsg::TableOfContentsWritten { .. }
        | TablesMsg::CsvImportRead { .. }
        | TablesMsg::CsvExportPicked { .. }
        | TablesMsg::CsvExported { .. } => Hold,
        _ => Refuse,
    }
}

/// An image file's pick and read, a picture read for the canvas, an asset
/// scan, a relink's pick and read, a Show in folder launch and the Place
/// Image dialog's listing. A save's image copies stay refused: a running
/// save holds off the switch, so they do not land during one.
fn images_during_checkout(message: &ImagesMsg) -> DuringCheckout {
    match message {
        ImagesMsg::FilePicked(_)
        | ImagesMsg::FileRead { .. }
        | ImagesMsg::PictureRead { .. }
        | ImagesMsg::PictureUndecodable { .. }
        | ImagesMsg::PastedPicturesRead { .. }
        | ImagesMsg::AssetsScanned { .. }
        | ImagesMsg::RelinkPicked { .. }
        | ImagesMsg::RelinkRead { .. }
        | ImagesMsg::FolderShown(_)
        | ImagesMsg::Dialog(PlaceDialogMsg::Listed { .. }) => Hold,
        _ => Refuse,
    }
}

/// A `TextEdit` message: the rich notes' compiles, one of which a command
/// client waits for, are held; in-place text is a person's and is refused.
pub(super) fn text_edit_during_checkout(message: &TextEditMsg) -> DuringCheckout {
    match message {
        TextEditMsg::RichNote(
            RichNoteMsg::Compiled { .. } | RichNoteMsg::CommandCompiled { .. },
        ) => Hold,
        _ => Refuse,
    }
}
