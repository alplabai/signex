//! What a finished read of an open document's file brings, and the window's
//! part of landing one on a sheet.

use std::path::Path;

use signex_types::schematic::SchematicSheet;

use crate::app::projector::log_notices;
use crate::app::restore_job::EditStamp;
use crate::app::state::{CommitBytes, ReloadInput};
use crate::app::{Signex, load_gateway};
use crate::persist::ContentHash;
use crate::schematic_runtime::RenderInvalidation;

/// A finished read of an open document's file, besides the document.
#[derive(Debug)]
pub(crate) struct FinishedRead {
    /// The open document as this read may replace it.
    pub(crate) read_from: EditStamp,
    pub(crate) source: ReadSource,
}

/// Why the file was read again.
#[derive(Debug)]
pub(crate) enum ReadSource {
    /// A History restore: it gets a "Restore" commit of the bytes it wrote.
    /// Without them (a test re-reading the file) the commit takes the file.
    Restore(Option<CommitBytes>),
    /// A Reload of a file changed outside, with its fingerprint. It restores
    /// nothing, so it commits nothing.
    Disk(ContentHash),
}

/// Land `sheet`, read again from `path`: replace the open one in the core, end
/// what points into the old engine, then report and draw the result. A refused
/// one is only reported. The one caller of `replace_reloaded_sheet`
/// (`scripts/check_document_load_seam.sh`).
/// Returns whether the sheet was installed, and whether a repair left it
/// differing from its file.
pub(super) fn land_reloaded_sheet(
    app: &mut Signex,
    path: &Path,
    sheet: SchematicSheet,
    read: ReloadInput,
) -> (bool, bool) {
    load_gateway::report_unrecognized_sheet_size(path, &sheet.paper_size);
    // Asked of the engine that goes: the new one may not hold the object.
    let is_typing_here = app.text_edit_targets_sheet_at(path);
    let landed = app.document_state.replace_reloaded_sheet(path, sheet, read);
    if landed.is_refused {
        log_notices(&app.ui_state.i18n, &landed.install.notices);
        return (false, false);
    }
    if read.in_view {
        if landed.install.installed {
            // A cleared selection writes a half-typed parameter name to the
            // sheet at this path, by now the new one.
            app.document_view.panel_ctx.port_net_params = None;
        }
        app.discard_state_of_replaced_engine();
    } else if is_typing_here {
        app.interaction_state.editing_text = None;
    }
    crate::app::sheet_repairs::log_sheet_repairs(path, &landed.repairs);
    if !read.in_view {
        let installed = app.project_replaced_engine(path, landed.install);
        return (installed, landed.is_repaired);
    }
    log_notices(&app.ui_state.i18n, &landed.install.notices);
    load_gateway::show_active_sheet(app, true, false, false);
    // Undocked windows on this sheet: their selections point into the old
    // engine too.
    app.refresh_slots_from_engine(path, false, RenderInvalidation::FULL, true);
    (landed.install.installed, landed.is_repaired)
}

#[cfg(test)]
impl Signex {
    /// A Reload of the document at `path` whose read just finished, with no
    /// edit since it started.
    pub(crate) fn disk_read_of(&self, path: &Path) -> FinishedRead {
        FinishedRead {
            read_from: self.document_state.edit_stamp(path),
            source: ReadSource::Disk(ContentHash::of(b"")),
        }
    }

    /// Land `sheet` as the file of the sheet at `path`, behind a tab not in
    /// view. Returns whether it was installed.
    pub(crate) fn install_schematic_at(&mut self, path: &Path, sheet: SchematicSheet) -> bool {
        let read = ReloadInput {
            in_view: false,
            read_from: self.document_state.sheet_stamp(path),
            disk: None,
        };
        self.land_sheet(path, sheet, read)
    }

    /// [`land_reloaded_sheet`] with any `read`. Returns whether the sheet was
    /// installed.
    pub(crate) fn land_sheet(
        &mut self,
        path: &Path,
        sheet: SchematicSheet,
        read: ReloadInput,
    ) -> bool {
        land_reloaded_sheet(self, path, sheet, read).0
    }
}
