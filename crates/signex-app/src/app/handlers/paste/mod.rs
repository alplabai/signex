//! Paste through the system clipboard (#1263), rubber-stamp copy and Paste
//! Array (#1264).
//!
//! Copy and Cut write the copied fragment to the OS clipboard as text
//! (`signex_engine::CopiedSelection::to_clipboard_text`). A paste is a short
//! chain of steps, each a `Task` so `update` never waits on I/O:
//!
//! 1. when Next free numbering needs the project's designators, read them off
//!    the UI thread (`seed`), once and from one state of the project
//!    (`settled`); any other numbering waits only while the sheet it lands on
//!    is read again;
//! 2. ask the OS clipboard for its text; a Signex fragment in it becomes the
//!    copy, anything else leaves the copy made in this window in charge;
//! 3. arm, place or open the dialog.
//!
//! Every commit therefore happens after the numbers landed: a request whose
//! numbers are still being read has not armed or placed anything yet. A
//! request answered after Esc, a tool change or a sheet switch is dropped
//! (`PasteRequest`).

mod array;
mod at_once;
mod designators;
mod seed;
mod settled;
mod stamp;

#[cfg(test)]
pub(crate) mod at_once_tests;
#[cfg(test)]
mod origin_tests;

use iced::Task;
use signex_engine::CopiedSelection;

pub(crate) use at_once::PlacedPaste;
pub use seed::PasteSeed;
pub(crate) use settled::{may_place, refuse_click, rule_in_force, sheet_refusal};

use crate::app::handlers::clipboard_workflows::CopyOutcome;
use crate::app::state::PlacementKind;
use crate::app::{EditMsg, Message, PasteIntent, PasteRequest, Signex};

impl Signex {
    /// Start a paste-family request: read the project's numbers first when
    /// the numbering needs them, then carry on.
    pub(crate) fn begin_paste(&mut self, intent: PasteIntent) -> Task<Message> {
        // A new paste numbers by the preference again: a Smart Paste's own
        // rule held only for the copies it put on the cursor (mockup row 155).
        self.interaction_state.paste_designators_override = None;
        let request = self.new_paste_request(intent);
        if self.paste_reads_numbers(&request) {
            settled::read_numbers(self, request)
        } else {
            settled::start_copy(self, request)
        }
    }

    /// A request made now, by whoever runs the command now.
    fn new_paste_request(&self, intent: PasteIntent) -> PasteRequest {
        PasteRequest {
            intent,
            epoch: self.interaction_state.placement_epoch,
            path: self.sheet_in_view().map(std::path::Path::to_path_buf),
            dialog: 0,
            from_agent: self.agent.origin.is_agent(),
        }
    }

    /// Paste, Smart Paste and Paste Array requests start here.
    pub(crate) fn request_paste(&mut self, intent: PasteIntent) -> Task<Message> {
        self.begin_paste(intent)
    }

    /// The step after the numbers are ready.
    fn continue_paste(&mut self, request: PasteRequest) -> Task<Message> {
        match request.intent {
            PasteIntent::Paste | PasteIntent::SmartPaste | PasteIntent::Array => {
                crate::io_ports::clipboard_text().map(move |text| {
                    Message::Edit(EditMsg::PasteTextRead {
                        request: request.clone(),
                        text,
                    })
                })
            }
            PasteIntent::Duplicate => {
                use crate::app::handlers::clipboard_workflows::DEFAULT_PASTE_OFFSET_MM as OFFSET;
                self.paste_with_offset(OFFSET, OFFSET);
                self.finish_update()
            }
            PasteIntent::Stamp => {
                self.arm_paste_session(PlacementKind::Stamp);
                self.finish_update()
            }
            PasteIntent::ArraySeed => self.finish_update(),
            PasteIntent::Numbers => {
                self.refresh_paste_ghost();
                self.finish_update()
            }
        }
    }

    pub(crate) fn handle_paste_counters_seeded(
        &mut self,
        request: PasteRequest,
        seed: &PasteSeed,
    ) -> Task<Message> {
        if let Some(window) = self.undocked_window_of_paste(&request) {
            return self.run_in_window_document(window, |app| {
                app.handle_paste_counters_seeded(request, seed)
            });
        }
        if request.intent == PasteIntent::ArraySeed {
            // Only the dialog that asked is released; an answer for one that
            // closed or was replaced is dropped without a word.
            let asked = self
                .ui_state
                .paste_array
                .as_mut()
                .filter(|dialog| dialog.id == request.dialog);
            let Some(dialog) = asked else {
                return self.finish_update();
            };
            dialog.seed_pending = false;
        }
        if request.intent == PasteIntent::Numbers {
            settled::mark(self, &request, false);
        }
        if self.paste_request_is_stale(&request) {
            return self.finish_update();
        }
        if let Some(again) = settled::read_again(self, &request, seed) {
            return again;
        }
        self.store_paste_seed(&request, seed);
        self.continue_paste(request)
    }

    /// The undocked window a paste started in, when the main window's active
    /// sheet is another one: its follow-ups come back untagged and finish
    /// there (#1910).
    fn undocked_window_of_paste(&self, request: &PasteRequest) -> Option<iced::window::Id> {
        let path = request.path.as_deref()?;
        if self.sheet_in_view() == Some(path) {
            return None;
        }
        // Without a canvas the stale check says so in the Messages panel.
        self.undocked_canvas_window(path)
    }

    pub(crate) fn handle_paste_text_read(
        &mut self,
        request: PasteRequest,
        text: Option<String>,
    ) -> Task<Message> {
        if let Some(window) = self.undocked_window_of_paste(&request) {
            return self
                .run_in_window_document(window, |app| app.handle_paste_text_read(request, text));
        }
        if self.paste_request_is_stale(&request) {
            return self.finish_update();
        }
        self.adopt_clipboard_text(text.as_deref());
        match request.intent {
            // A person's Paste Special in a window opens the Smart Paste
            // dialog (mockup row 155); an agent and a headless run paste at once.
            PasteIntent::SmartPaste if self.smart_paste_opens_dialog(&request) => {
                self.open_smart_paste()
            }
            PasteIntent::SmartPaste => self.handle_clipboard_smart_paste_requested(),
            PasteIntent::Array => self.open_paste_array(),
            _ => self.handle_clipboard_paste_requested(),
        }
        self.finish_update()
    }

    /// Whether the sheet or the tool state moved on since `request` was made
    /// (Esc, another tool, a tab switch); said once in the Messages panel.
    fn paste_request_is_stale(&self, request: &PasteRequest) -> bool {
        // The numbers for an open dialog stay good across tool changes: only
        // the sheet matters (the dialog closes when it changes).
        let tool_moved = request.intent != PasteIntent::ArraySeed
            && request.epoch != self.interaction_state.placement_epoch;
        let stale = tool_moved || request.path.as_deref() != self.sheet_in_view();
        if stale && request.intent != PasteIntent::ArraySeed {
            crate::diagnostics::log_info(
                "Paste cancelled: the tool or the sheet changed before the paste was ready.",
            );
        }
        stale
    }

    /// A Signex fragment in `text` replaces the in-app copy. Non-Signex text
    /// is none of our business; a fragment that cannot be read is reported
    /// and the in-app copy is used instead.
    fn adopt_clipboard_text(&mut self, text: Option<&str>) {
        let Some(text) = text else { return };
        if self.interaction_state.clipboard_text.as_deref() == Some(text) {
            return;
        }
        let grid = crate::canvas::grid::pitch_mm_exact(self.ui_state.grid_size_mm);
        match CopiedSelection::from_clipboard_text(text, grid) {
            Ok(Some(copied)) => {
                self.interaction_state.clipboard = Some(copied);
                self.interaction_state.clipboard_text = Some(text.to_owned());
                self.interaction_state.pcb_clipboard = None;
            }
            Ok(None) => {}
            Err(error) => crate::diagnostics::log_warning(format!(
                "Paste: the system clipboard holds a Signex fragment that could not be read ({error}); the copy made in this window is used instead."
            )),
        }
    }

    /// Copy the selection and the task that mirrors the result on the system
    /// clipboard.
    pub(crate) fn copy_and_write_clipboard_task(&mut self) -> Task<Message> {
        let outcome = self.handle_selection_copy_requested();
        self.mirror_copy_on_clipboard_task(outcome)
    }

    /// The system-clipboard side of a copy. One that carried nothing empties
    /// it, so an older fragment left there cannot be pasted in its place; a
    /// copy that was not made leaves it alone.
    pub(crate) fn mirror_copy_on_clipboard_task(&mut self, outcome: CopyOutcome) -> Task<Message> {
        match outcome {
            CopyOutcome::Carried => self.clipboard_write_task(),
            CopyOutcome::NothingToCarry => crate::io_ports::copy_text(String::new()),
            CopyOutcome::Failed => Task::none(),
        }
    }

    /// The task that puts the in-app copy on the system clipboard as text.
    /// When it cannot be serialised the clipboard is emptied instead, so an
    /// older fragment left there cannot be pasted in its place; the copy
    /// stays usable inside this window.
    pub(crate) fn clipboard_write_task(&mut self) -> Task<Message> {
        let Some(copied) = self.interaction_state.clipboard.as_ref() else {
            return Task::none();
        };
        match copied.to_clipboard_text() {
            Ok(text) => {
                self.interaction_state.clipboard_text = Some(text.clone());
                crate::io_ports::copy_text(text)
            }
            Err(error) => {
                self.interaction_state.clipboard_text = None;
                crate::diagnostics::log_warning(format!(
                    "Copy: the selection could not be written to the system clipboard ({error}); the clipboard was emptied so an older copy cannot be pasted instead, and this selection can still be pasted in this window."
                ));
                crate::io_ports::copy_text(String::new())
            }
        }
    }
}
