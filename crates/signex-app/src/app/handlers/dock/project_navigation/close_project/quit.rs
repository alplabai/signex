//! App quit: the quit request, its confirmation and the gates that hold it.

use super::*;

impl Signex {
    /// Entry point for every app-exit request — chrome ✕, File ▸ Exit,
    /// and OS close (Alt+F4) all funnel here. If any document in the
    /// workspace has unsaved edits (a dirty document, or a dirty
    /// Component Preview row), opens the
    /// app-quit confirmation modal instead of exiting; otherwise closes
    /// the main window, which the daemon turns into process exit via
    /// `SecondaryWindowClosed`.
    ///
    /// A system quit request (`WindowMsg::QuitRequested`) stays pending
    /// until the app exits or answers `iced::system::cancel_quit()`; every
    /// path here that keeps the app open and ends the prompt answers it
    /// (`cancel_quit` does nothing when no request is pending).
    pub(crate) fn handle_app_quit_requested(&mut self) -> Task<Message> {
        if !self.prepare_quit() {
            return Self::decline_quit();
        }
        // Guard against a second close request stacking a duplicate
        // modal while the first is still up.
        if self.ui_state.app_quit_confirm.is_some() {
            // A second quit request raises the open confirm; it never stacks
            // another or exits.
            return self
                .detached_window_of(crate::app::state::ModalId::AppQuitConfirm)
                .map_or_else(Task::none, iced::window::gain_focus);
        }
        // A timing source its sheet refused asks first; Save All cannot
        // write it (#3579). The app stays open until Discard draft.
        if self.ask_before_quitting_with_held_drafts() {
            return Self::decline_quit();
        }
        // A keyboard shortcuts draft kept from a failed write is listed too
        // (#3325); Save All cannot write it.
        let unsaved = self.unsaved_set();
        let keymap_draft = self.has_kept_keymap_draft();
        if unsaved.is_empty() && !keymap_draft {
            return self.close_main_window_now();
        }
        self.ui_state.app_quit_confirm = Some(crate::app::AppQuitConfirmState {
            dirty_paths: unsaved.paths(),
            dirty_rows: unsaved.rows,
            keymap_draft,
        });
        self.ui_state.quit_confirm_refreshed = false;
        self.mark_quit_prompt();
        Task::none()
    }

    /// The app stays open: answer a pending system quit request with a
    /// cancel, and say so in the Messages panel (it does nothing when no
    /// request is pending).
    pub(crate) fn decline_quit() -> Task<Message> {
        crate::diagnostics::log_info("Quit: not quitting, Signex stays open");
        iced::system::cancel_quit()
    }

    /// Drop entries from the open quit prompt that are no longer unsaved — a
    /// Save made while it is up wrote them — and close the prompt once
    /// nothing is left (#1833). Entries are only ever removed here: an edit
    /// made behind the prompt is caught by the Discard All re-check instead.
    ///
    /// The app stays open then, so a system quit request still waiting is
    /// answered with a cancel (`QuitRequested`).
    pub(crate) fn prune_settled_quit_confirm(&mut self) -> Task<Message> {
        if self.ui_state.app_quit_confirm.is_none() {
            return Task::none();
        }
        let live = self.unsaved_set();
        let live_paths = live.paths();
        let live_keymap_draft = self.has_kept_keymap_draft();
        let Some(confirm) = self.ui_state.app_quit_confirm.as_mut() else {
            return Task::none();
        };
        confirm.dirty_paths.retain(|p| live_paths.contains(p));
        confirm.dirty_rows.retain(|r| live.rows.contains(r));
        confirm.keymap_draft &= live_keymap_draft;
        if confirm.dirty_paths.is_empty() && confirm.dirty_rows.is_empty() && !confirm.keymap_draft
        {
            self.ui_state.app_quit_confirm = None;
            self.ui_state.quit_confirm_refreshed = false;
            self.ui_state.quit_prompt_unsaved = None;
            return Self::decline_quit();
        }
        Task::none()
    }

    /// Actually close the main window. In `iced::daemon` this fires a
    /// `Closed` event → `SecondaryWindowClosed(main)` → `iced::exit()`,
    /// so all shutdown bookkeeping stays on the existing path.
    pub(in crate::app::handlers::dock) fn close_main_window_now(&mut self) -> Task<Message> {
        // A keymap write that may not save is waited for before any quit
        // teardown, so a quit that then asks loses nothing (#3325).
        if let Some(wait) = self.wait_for_keymap_write_before_quit() {
            return wait;
        }
        // Flush a debounced dock-layout write first so the last layout is
        // never lost to the quit (#692).
        let close = match self.ui_state.main_window_id {
            Some(id) => iced::window::close(id),
            None => iced::exit(),
        };
        self.flush_quit_writes_then(close)
    }

    /// What every quit does before it may exit, GUI or headless (#1932):
    /// commit pending title-block drafts and the board sketch, and hold the
    /// quit while a rename, delete or rewrite runs, or when the sketch's bake
    /// refuses. `false`: held, and the user was told why.
    pub(crate) fn prepare_quit(&mut self) -> bool {
        self.commit_pending_title_block_drafts();
        if !self.settle_board_sketch_of(None) {
            return false;
        }
        !self.hold_quit_while_path_op()
    }

    /// Quitting between a file move and its completion would leave the
    /// project naming the old file with no prompt, so a quit is held (and
    /// says why) while a rename or delete runs. So is a quit while a New
    /// Project is still being written: exiting then leaves a half-made
    /// project folder (#2280).
    fn hold_quit_while_path_op(&mut self) -> bool {
        if !self.document_state.new_project_writes.is_empty() {
            let detail =
                signex_i18n::Translatable::new(signex_i18n::ids::DIALOG_NEW_PROJECT_QUIT_HELD);
            crate::diagnostics::log_warning(detail.render_en_us());
            self.document_view.error_notice =
                Some(crate::app::state::ErrorNotice::quit_held(detail));
            return true;
        }
        if self.document_state.pending_path_ops.is_empty() {
            return false;
        }
        let detail = signex_i18n::Translatable::new(
            if self.document_state.pending_path_ops.rewrite_running() {
                signex_i18n::ids::NOTICE_QUIT_HELD_REWRITE
            } else {
                signex_i18n::ids::NOTICE_QUIT_HELD_PATH_OP
            },
        );
        crate::diagnostics::log_warning(detail.render_en_us());
        self.document_view.error_notice = Some(crate::app::state::ErrorNotice::quit_held(detail));
        true
    }

    /// Resolve the user's Save All / Discard All / Cancel choice on the
    /// app-quit confirmation modal.
    pub(crate) fn handle_app_quit_confirm(
        &mut self,
        choice: crate::app::ProjectCloseChoice,
    ) -> Task<Message> {
        use crate::app::ProjectCloseChoice;
        // A move may have started behind a prompt that was already open; the
        // prompt stays up so the choice can be made again.
        let declines = matches!(
            choice,
            ProjectCloseChoice::Cancel | ProjectCloseChoice::SaveProjectAs
        );
        if !declines && self.hold_quit_while_path_op() {
            return Task::none();
        }
        let Some(state) = self.ui_state.app_quit_confirm.take() else {
            return Task::none();
        };
        match choice {
            // Save Project As is answered by `handle_app_quit_choice`; here it
            // declines the quit like Cancel.
            ProjectCloseChoice::Cancel | ProjectCloseChoice::SaveProjectAs => {
                self.ui_state.quit_prompt_unsaved = None;
                Self::decline_quit()
            }
            ProjectCloseChoice::DiscardAll => {
                // Discard only what the user was shown. An edit made since
                // (a window that was not locked, a route nobody thought of)
                // is NOT in the list: refresh the confirm, keep it open, and
                // leave every recovery copy alone. A value still typed in a
                // box is committed first, as a quit does, so it counts; so
                // does a further edit to a listed file, row or board sketch
                // (#3996).
                self.commit_pending_title_block_drafts();
                let edited_since = self.edited_behind_quit_prompt();
                let unsaved = self.unsaved_set();
                let (live, live_rows) = (unsaved.paths(), unsaved.rows);
                let keymap_draft = self.has_kept_keymap_draft();
                let unseen = edited_since
                    || live.iter().any(|p| !state.dirty_paths.contains(p))
                    || live_rows.iter().any(|r| !state.dirty_rows.contains(r))
                    || (keymap_draft && !state.keymap_draft);
                if unseen {
                    crate::diagnostics::log_warning(
                        "Exit: unsaved edits changed since the prompt; review the list and \
                         confirm again. Nothing was discarded",
                    );
                    self.ui_state.app_quit_confirm = Some(crate::app::AppQuitConfirmState {
                        dirty_paths: live,
                        dirty_rows: live_rows,
                        keymap_draft,
                    });
                    self.ui_state.quit_confirm_refreshed = true;
                    self.mark_quit_prompt();
                    return Task::none();
                }
                self.discard_kept_keymap_draft();
                // The user declined to keep these edits, so their
                // recovery copies go too, and are gone before the exit.
                let cleanup = self.autosave_discard_all();
                cleanup.chain(self.close_main_window_now())
            }
            ProjectCloseChoice::SaveAll => {
                // Start every dirty file's write off the UI thread; Signex
                // closes once all of them completed, and stays open with a
                // reason for anything still unsaved so nothing is lost. A
                // sketch drawn behind the prompt is applied first, or the
                // prompt stays up.
                if !self.settle_board_sketch_of(None) {
                    self.ui_state.app_quit_confirm = Some(state);
                    return Task::none();
                }
                self.ui_state.quit_prompt_unsaved = None;
                // A read-only project is left out; the quit gate prompts for
                // it again (#2904).
                let paths = self.saveable_paths("Exit", &state.dirty_paths);
                self.begin_save_all(
                    "Save All (exit)",
                    &paths,
                    &state.dirty_rows,
                    crate::app::contracts::SaveAllNext::Quit,
                )
            }
            ProjectCloseChoice::DiscardReadOnly => self.discard_read_only_then_quit(&state),
        }
    }
}
