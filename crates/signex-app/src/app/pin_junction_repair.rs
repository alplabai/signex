//! Pin ends that touch a wire mid-span with no dot (2026-11-18).
//!
//! An edit that makes such a contact gets its dot from the engine. A sheet
//! saved before that, or by another tool, is opened as it is: opening never
//! changes a file. Messages says how many pins touch a wire without a
//! junction, once per open, and Repair Pin Junctions adds the dots as one undo
//! step (`signex_engine::pin_junction_repairs`).

use std::path::Path;

use signex_types::schematic::SchematicSheet;

use super::Signex;
use crate::app::core::event::ChangeCause;
use crate::app::mutation_gateway::MutationOutcome;
use crate::diagnostics::MessageLink;
use crate::panels::messages_row::PIN_JUNCTIONS_TARGET;

/// The Messages line for `count` bare contacts in the file `file`.
pub(crate) fn bare_taps_line(file: &str, count: usize) -> String {
    let pins = if count == 1 {
        "1 pin touches".to_string()
    } else {
        format!("{count} pins touch")
    };
    format!("{file}: {pins} a wire without a junction; Repair Pin Junctions adds the dots")
}

/// Tell Messages how many pin ends of the sheet opened from `path` lie inside
/// a wire with no dot; the sheet is left as it is. The count reported. Its
/// Messages row links to Repair Pin Junctions on that sheet, wherever the view
/// is when the link is pressed (`panels::messages_row::row_actions`).
pub(crate) fn report_bare_pin_taps(path: &Path, sheet: &SchematicSheet) -> usize {
    let count = signex_engine::bare_pin_taps(sheet).len();
    if count > 0 {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        crate::diagnostics::log_warning_with_link(
            PIN_JUNCTIONS_TARGET,
            bare_taps_line(&file, count),
            repair_link(path),
        );
    }
    count
}

/// The link a missing-junction row about the sheet at `path` offers.
fn repair_link(path: &Path) -> MessageLink {
    MessageLink::RepairPinJunctions(path.to_path_buf())
}

impl Signex {
    /// Repair Pin Junctions on the sheet at `path`, the one a Messages row
    /// names: its tab comes to the front first. A sheet no longer open is
    /// refused with a notice; the sheet in view is left alone.
    pub(crate) fn repair_pin_junctions_at(&mut self, path: &Path) {
        if !self.activate_tab_for_path(path) {
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            crate::diagnostics::log_warning(format!(
                "{file} is not open; open it to repair its pin junctions"
            ));
            return;
        }
        self.repair_pin_junctions();
    }

    /// Repair Pin Junctions from the menu: [`Self::repair_pin_junctions_on_target`]
    /// on the active sheet. A refusal is already in Messages: the read-only
    /// notice or the gateway's line; with no sheet open there is nothing to
    /// say.
    pub(crate) fn repair_pin_junctions(&mut self) {
        if let Err(reason) = self.repair_pin_junctions_on_target() {
            crate::diagnostics::log_debug(format!("Repair Pin Junctions: {reason}"));
        }
    }

    /// The one Repair Pin Junctions (#2684), for the menu and for the
    /// `repair_pin_junctions` command: a dot on every bare contact of the
    /// sheet an edit acts on (an agent's target, else the active sheet), one
    /// undo step. Refused on a read-only sheet before anything is computed.
    /// Says in Messages how many dots it added, or that there was nothing to
    /// repair; the count added.
    pub(crate) fn repair_pin_junctions_on_target(&mut self) -> Result<usize, String> {
        if let Some(reason) = self.refuse_if_active_read_only() {
            return Err(reason);
        }
        let engine = self
            .document_state
            .edit_engine()
            .ok_or("no schematic is open")?;
        let mut ids = crate::app::engine_ids::app_ids();
        let repairs = signex_engine::pin_junction_repairs(engine.document(), &mut ids);
        if repairs.is_empty() {
            crate::diagnostics::log_info("No pin touches a wire without a junction");
            return Ok(0);
        }
        let count = repairs.len();
        let (outcome, reason) = self.apply_engine_commands_reporting(repairs, true, true);
        if outcome == MutationOutcome::Failed {
            return Err(reason.unwrap_or_else(|| "the engine refused the repair".into()));
        }
        crate::diagnostics::log_info(format!("Added {count} pin junction(s)"));
        Ok(count)
    }

    /// #4110: the open sheet at `path` changed, so its missing-junction row
    /// is recounted. The row goes when no bare contact is left and states
    /// the new count when it changed, whichever way the dots came. A sheet
    /// with no row gets one only from a history step (an undo can bring the
    /// contacts back); an edit dots its own. A closed sheet keeps its row.
    pub(crate) fn recount_bare_pin_taps(&mut self, path: &Path, cause: ChangeCause) {
        recount_bare_pin_taps(self, path, cause)
    }

    /// The Messages links that act on the document at `from` follow it to
    /// `to` after a rename or a Save As (#2684): the logged ring and the
    /// panel's copy of it.
    pub(crate) fn rekey_message_links(&mut self, from: &Path, to: &Path) {
        crate::diagnostics::rekey_links(from, to);
        let shown = self.document_view.panel_ctx.diagnostics.iter_mut();
        crate::diagnostics::rekey_entry_links(shown, from, to);
    }
}

fn recount_bare_pin_taps(app: &mut Signex, path: &Path, cause: ChangeCause) {
    let link = repair_link(path);
    let shown = crate::diagnostics::newest_linked_row(PIN_JUNCTIONS_TARGET, &link);
    if shown.is_none() && cause != ChangeCause::Step {
        return;
    }
    let Some(engine) = app.document_state.engines.get(path) else {
        return;
    };
    let count = signex_engine::bare_pin_taps(engine.document()).len();
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    let line = bare_taps_line(&file, count);
    let unchanged = |row: &crate::diagnostics::DiagnosticEntry| {
        count > 0 && row.message.split_whitespace().eq(line.split_whitespace())
    };
    match &shown {
        Some(row) if unchanged(row) => return,
        None if count == 0 => return,
        _ => {}
    }
    crate::diagnostics::retire_linked_rows(PIN_JUNCTIONS_TARGET, &link);
    (app.document_view.panel_ctx.diagnostics)
        .retain(|row| !crate::diagnostics::is_linked_row(row, PIN_JUNCTIONS_TARGET, &link));
    if count > 0 {
        crate::diagnostics::log_warning_with_link(PIN_JUNCTIONS_TARGET, line, link);
    }
}

#[cfg(test)]
#[path = "pin_junction_repair_tests.rs"]
pub(crate) mod tests;
