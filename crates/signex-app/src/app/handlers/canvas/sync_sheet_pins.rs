//! "Sync Sheet Pins" — reconcile the selected sheet symbol's pins against the
//! hierarchical / global labels of the child schematic it references (#359).
//!
//! The port model and the reconcile semantics live in `signex-engine`
//! (`ports_for_pin_sync`, `Command::ReconcileChildSheetPins`), the sync of one
//! file and its Messages lines in `state/commands/pin_sync.rs`, which
//! `sync_sheet_pins` plans with too. This file resolves and loads the
//! children of the selected symbols and sends the commands to the core's run,
//! so undo and netlist invalidation work like any other edit.

use crate::app::Signex;
use crate::app::command::RunShown;
use crate::app::handlers::dock::row_edit::row_edit_reporting;
use crate::app::projector::log_notices;
use crate::app::sheet_in_view::engine_in_view;
use crate::app::state::commands::pin_sync::PendingFileSync;

impl Signex {
    /// Run Sync Sheet Pins for every distinct child file referenced by the
    /// selected sheet symbols, reporting each file separately. Every outcome
    /// that is not a successful change is reported to the Messages panel.
    pub(crate) fn sync_selected_sheet_pins(&mut self) {
        sync_selected_sheet_pins(self)
    }
}

fn sync_selected_sheet_pins(app: &mut Signex) {
    let filenames = app.selected_child_sheet_filenames();
    if filenames.is_empty() {
        crate::diagnostics::log_warning("Sync Sheet Pins: no sheet symbol is selected");
        return;
    }
    // Load and validate every file first, then apply all reconciles as
    // ONE batch so a single Ctrl+Z undoes the whole action (#533).
    let mut syncs: Vec<PendingFileSync> = Vec::new();
    for filename in filenames {
        match prepare_file(app, &filename) {
            Ok(sync) => syncs.push(sync),
            Err(why) => crate::diagnostics::log_warning(format!("Sync Sheet Pins: {why}")),
        }
    }
    if syncs.is_empty() {
        return;
    }
    let commands = syncs.iter().map(PendingFileSync::command).collect();
    if let Err(reason) = row_edit_reporting(app, RunShown::COMMAND, commands) {
        for sync in &syncs {
            crate::diagnostics::log_warning(format!(
                "Sync Sheet Pins: could not update pins for '{}': {reason}",
                sync.filename
            ));
        }
        return;
    }
    let Some(engine) = engine_in_view(app) else {
        return;
    };
    for sync in &syncs {
        log_notices(&app.ui_state.i18n, &sync.notices(engine.document()));
    }
}

/// The sync of the child file `filename` on the sheet in view. The menu
/// action reads the file here; `sync_sheet_pins` has it read off the UI
/// thread first (#2199).
fn prepare_file(app: &Signex, filename: &str) -> Result<PendingFileSync, String> {
    let parent = (engine_in_view(app)).ok_or("no active schematic to sync")?;
    let child = app.resolve_child_sheet_path(filename);
    let load =
        |path: &std::path::Path| crate::app::project_sheets::load_sheet(&app.document_state, path);
    PendingFileSync::prepare(parent.document(), filename, child.as_deref(), &load)
}
