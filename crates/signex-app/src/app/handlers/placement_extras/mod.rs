//! Placement extras on a sheet (#1667): Autoplace Fields, Copy Attributes,
//! Place Design Block and Import Graphics.
//!
//! A design block and imported graphics land on the cursor the way a paste
//! does: the file is read off the UI thread, the content follows the cursor,
//! turns with Space and mirrors with X / Y, and one click places it as one
//! undo step. A read that comes back after Esc, a tool change or a sheet
//! switch is dropped and said in the Messages panel.

mod autoplace;
mod copy_attributes;
mod design_block;
mod import_graphics;
#[cfg(test)]
mod target_tests;

pub(crate) use import_graphics::read_import_text;

use std::path::{Path, PathBuf};

use iced::Task;
use signex_engine::{Command, CopiedSelection};
use signex_types::schematic::Point;

use super::placement_session::payload_commands;
use crate::app::command::{Planned, RunShown, run_on_target};
use crate::app::state::PlacementKind;
use crate::app::{Message, PlacementExtrasMsg, Signex};

impl Signex {
    pub(crate) fn dispatch_placement_extras(&mut self, msg: PlacementExtrasMsg) -> Task<Message> {
        let task = match msg {
            PlacementExtrasMsg::AutoplaceFieldsRequested => {
                self.autoplace_selected_fields();
                Task::none()
            }
            PlacementExtrasMsg::CopyAttributesRequested { at } => self.copy_attributes_at(at),
            PlacementExtrasMsg::DesignBlockRequested => self.design_block_dialog(),
            PlacementExtrasMsg::DesignBlockPicked(path) => self.read_design_block(path),
            PlacementExtrasMsg::DesignBlockRead {
                path,
                target,
                epoch,
                sheet,
                seed,
            } => {
                let armed = self.design_block_read(&path, &target, epoch, sheet, seed.as_deref());
                // The Reuse Block's read numbers Keep unless taken (#3512),
                // only when it was the read put on the cursor (#3549 item 6).
                self.number_reuse_block(epoch, armed);
                // A Snippets card dropped while its file was read (#3141).
                self.place_dropped_snippet(epoch)
            }
            PlacementExtrasMsg::ImportGraphicsRequested => self.import_graphics_dialog(),
            PlacementExtrasMsg::ImportGraphicsPicked(path) => self.read_graphics(path),
            PlacementExtrasMsg::GraphicsRead {
                path,
                target,
                epoch,
                graphics,
            } => {
                self.graphics_read(&path, &target, epoch, graphics);
                Task::none()
            }
            // #1283: snippets and templates.
            PlacementExtrasMsg::SnippetRequested => self.snippet_dialog(),
            PlacementExtrasMsg::SnippetSaveRequested => self.save_selection_as_snippet(),
            PlacementExtrasMsg::SnippetWritten {
                saved,
                result,
                waiting,
            } => self.snippet_written(saved, result, waiting),
            PlacementExtrasMsg::ReuseListed {
                waiting,
                answer,
                rerun_as,
                listing,
            } => self.reuse_listed(waiting, answer, rerun_as, listing),
            // #3512: the Active Bar's Reuse Block picker.
            PlacementExtrasMsg::ReuseBlock(msg) => self.handle_reuse_block_message(msg),
        };
        Task::batch([task, self.finish_update()])
    }

    /// The sheet content from a file would land on: the active schematic,
    /// when it takes an edit. Says why not in the Messages panel.
    pub(crate) fn fragment_target(&mut self, what: &str) -> Option<PathBuf> {
        if !self.has_active_schematic() {
            crate::diagnostics::log_warning(format!("{what} works on a schematic sheet."));
            return None;
        }
        // Nothing is edited yet: the run only says whether an edit may start.
        let nothing = Planned {
            commands: Vec::new(),
            kept: (),
            step: None,
        };
        if let Err(reason) = run_on_target(self, RunShown::PLACED_BATCH, |_| Ok(nothing)) {
            crate::diagnostics::log_warning(format!("{what}: {reason}"));
            return None;
        }
        self.document_state.active_path.clone()
    }

    /// Whether a read asked for at `epoch` for `target` still has a cursor
    /// to land on; said once in the Messages panel when it has not.
    fn fragment_read_is_current(&self, target: &Path, epoch: u64, what: &str) -> bool {
        let current = epoch == self.interaction_state.placement_epoch
            && self.document_state.active_path.as_deref() == Some(target);
        if !current {
            crate::diagnostics::log_info(format!(
                "{what} cancelled: the tool or the sheet changed before the file was read."
            ));
        }
        current
    }

    /// The grid a fragment's anchor snaps to.
    pub(crate) fn fragment_grid_mm(&self) -> f64 {
        crate::canvas::grid::pitch_mm_exact(self.ui_state.grid_size_mm)
    }

    /// Put `copied` on the cursor of `target`: the next click places it as
    /// one undo step, numbered as a paste is. Place ▸ Graphic… shares it
    /// (#1116).
    pub(crate) fn arm_fragment(&mut self, copied: CopiedSelection, target: &Path) {
        self.interaction_state.placement_epoch += 1;
        self.arm_placement_session(copied.payload, target, PlacementKind::Paste);
        self.refresh_paste_ghost();
    }

    /// The commands that place `copied` with its anchor at `at` on the sheet
    /// the edit acts on: the operand form of a click on the cursor content.
    pub(crate) fn fragment_commands(
        &self,
        copied: &CopiedSelection,
        at: Point,
    ) -> Result<Vec<Command>, String> {
        let target = self
            .document_state
            .edit_path()
            .map(Path::to_path_buf)
            .ok_or_else(|| "no schematic is open".to_string())?;
        let payload = self.paste_numbering(&target).apply(&copied.payload);
        payload_commands(&payload, at)
    }
}
