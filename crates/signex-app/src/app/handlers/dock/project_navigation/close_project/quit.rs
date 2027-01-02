//! App quit: the quit request, its confirmation and the gates that hold it.

use super::*;
use crate::app::document::unsaved_elsewhere;
use crate::app::handlers::dock::last_quit_wait::{self, LastLook};
use crate::app::handlers::erc::profile_quit_wait;
use crate::app::running_exports::QuitStep;
use crate::app::state::document_kinds::settle_open_documents;
use crate::app::state::{QuitHolds, QuitUnsaved, ShownQuit};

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
        handle_app_quit_requested(self)
    }

    /// A quit the person or the system starts (File ▸ Exit, the main
    /// window's close, a system quit request), as opposed to a step of a
    /// quit already running (`handle_app_quit_requested` after Save All or
    /// a wait). With no Exit prompt up it starts afresh: extensions waived
    /// with Close anyway in an earlier quit that did not exit are asked
    /// again (#3897).
    pub(crate) fn handle_app_quit_started(&mut self) -> Task<Message> {
        handle_app_quit_started(self)
    }

    /// The app stays open: answer a pending system quit request with a
    /// cancel, and say so in the Messages panel (it does nothing when no
    /// request is pending).
    pub(crate) fn decline_quit() -> Task<Message> {
        decline_quit()
    }

    /// Drop entries from the open quit prompt that are no longer unsaved — a
    /// Save made while it is up wrote them — and close the prompt once
    /// nothing is left (#1833). Entries are only ever removed here: an edit
    /// made behind the prompt is caught by the Discard All re-check instead.
    ///
    /// The app stays open then, so a system quit request still waiting is
    /// answered with a cancel (`QuitRequested`).
    pub(crate) fn prune_settled_quit_confirm(&mut self) -> Task<Message> {
        prune_settled_quit_confirm(self)
    }

    /// Actually close the main window, once nothing is left to wait for. In
    /// `iced::daemon` this fires a `Closed` event →
    /// `SecondaryWindowClosed(main)` → the quit's flush → `iced::exit()`,
    /// so all shutdown bookkeeping stays on the existing path.
    pub(in crate::app::handlers::dock) fn close_main_window_now(&mut self) -> Task<Message> {
        close_main_window_now(self)
    }

    /// [`Self::close_main_window_now`], with whether the quit looked for
    /// unsaved work after its last wait already (#4567).
    pub(in crate::app::handlers::dock) fn close_main_window_after(
        &mut self,
        look: LastLook,
    ) -> Task<Message> {
        close_main_window_after(self, look)
    }

    /// What every quit does before it may exit, GUI or headless (#1932):
    /// commit pending title-block drafts and the board sketch, and hold the
    /// quit while a rename, delete or rewrite runs, or when the sketch's bake
    /// refuses. `false`: held, and the user was told why.
    pub(crate) fn prepare_quit(&mut self) -> bool {
        prepare_quit(self)
    }

    /// Quitting between a file move and its completion would leave the
    /// project naming the old file with no prompt, so a quit is held (and
    /// says why) while a rename or delete runs. So is a quit while a New
    /// Project is still being written: exiting then leaves a half-made
    /// project folder (#2280).
    fn hold_quit_while_path_op(&mut self) -> bool {
        hold_quit_while_path_op(self)
    }

    /// Resolve the user's Save All / Discard All / Cancel choice on the
    /// app-quit confirmation modal.
    pub(crate) fn handle_app_quit_confirm(
        &mut self,
        choice: crate::app::ProjectCloseChoice,
    ) -> Task<Message> {
        handle_app_quit_confirm(self, choice)
    }
}

fn handle_app_quit_started(app: &mut Signex) -> Task<Message> {
    // The quit already went through and waits for the extensions told of
    // its Close anyway: the window closes when that ends (#4206).
    if crate::extension::close_anyway::is_telling(app) {
        return Task::none();
    }
    // An open prompt is raised by the request below, its stage kept.
    // A quit waiting for the extensions' answers keeps what it learned, and
    // one in any other wait what was answered in it.
    let waiting =
        close_check::is_waiting(app, CloseTarget::App) || app.ui_state.quit_wait_unsaved.is_some();
    if app.ui_state.app_quit_confirm.is_none() && !waiting {
        close_check::forget(app, CloseTarget::App);
        forget_answers(app);
    }
    handle_app_quit_requested(app)
}

/// What was agreed to go in an earlier quit, or before a Cancel, no longer
/// holds: the next prompt lists it again, and the next quit names the owed
/// library updates again.
fn forget_answers(app: &mut Signex) {
    app.ui_state.quit_end.forget_named_owed();
    agreed_discards::forget(app, CloseTarget::App);
    profile_quit_wait::start_quit(app);
    app.ui_state.quit_end.forget_agreed_draft();
}

fn handle_app_quit_requested(app: &mut Signex) -> Task<Message> {
    // So does every step of it while that wait runs: no gate, no prompt.
    if crate::extension::close_anyway::is_telling(app) {
        return Task::none();
    }
    // The last writes are waited for, or the windows close (#4567).
    if app.ui_state.quit_end.goes_on_by_itself() {
        return Task::none();
    }
    // A quit already waits for the project commits: it goes on, and looks
    // for unsaved work again, once they ended (#4291).
    if !app.agent.commit_waits.begin_quit_request() {
        return Task::none();
    }
    // The same while it waits for an export.
    if app.ui_state.running_exports.is_quit_waiting() {
        app.show_export_wait();
        return Task::none();
    }
    if !app.prepare_quit() {
        return Signex::decline_quit();
    }
    // Guard against a second close request stacking a duplicate
    // modal while the first is still up.
    if app.ui_state.app_quit_confirm.is_some() {
        // A second quit request raises the open confirm; it never stacks
        // another or exits.
        return app
            .detached_window_of(crate::app::state::ModalId::AppQuitConfirm)
            .map_or_else(Task::none, iced::window::gain_focus);
    }
    // A timing source its sheet refused asks first; Save All cannot
    // write it (#3579). The app stays open until Discard draft.
    if app.ask_before_quitting_with_held_drafts() {
        return Signex::decline_quit();
    }
    // An extension holding unreviewed work asks first, in this prompt (#3897),
    // once the answers still owed arrived or their deadline passed (#4149).
    if let Some(wait) = close_check::wait_for_answers(app, CloseTarget::App) {
        return wait;
    }
    let unreviewed = close_check::hold_for_unreviewed_work(app, CloseTarget::App);
    // A keyboard shortcuts draft kept from a failed write is listed too
    // (#3325); Save All cannot write it.
    let unsaved = unsaved_to_ask(app);
    // So is a rule-profile change the quit's wait could not save (#4269).
    let profile_writes = profile_quit_wait::is_asking(app);
    if unsaved.is_empty() && !unreviewed && !profile_writes {
        return app.close_main_window_now();
    }
    app.ui_state.app_quit_confirm = Some(quit_prompt_of(unsaved));
    app.ui_state.quit_confirm_refreshed = false;
    app.mark_quit_prompt();
    supersede_waits(app);
    Task::none()
}

/// The answer to the prompt decides from here, not the end of a wait an
/// earlier quit started (#4567).
fn supersede_waits(app: &mut Signex) {
    app.ui_state.quit_end.supersede_waits();
    app.ui_state.quit_wait_unsaved = None;
}

/// The unsaved work this quit still asks about: not a read-only project's
/// settings whose discard was agreed at an earlier prompt of it.
fn unsaved_to_ask(app: &Signex) -> QuitUnsaved {
    app.document_state.quit_asks(
        unsaved_elsewhere(app),
        app.asks_about_keymap_draft(),
        &agreed_discards::agreed_for(app, CloseTarget::App),
    )
}

/// The Exit prompt that lists `unsaved`.
fn quit_prompt_of(unsaved: QuitUnsaved) -> crate::app::AppQuitConfirmState {
    crate::app::AppQuitConfirmState {
        dirty_paths: unsaved.documents.files,
        dirty_rows: unsaved.documents.rows,
        keymap_draft: unsaved.keymap_draft,
    }
}

/// The Exit prompt comes back with the work that is `unsaved` now, because it
/// is not what the prompt showed.
fn ask_quit_again(app: &mut Signex, unsaved: QuitUnsaved) -> Task<Message> {
    crate::diagnostics::log_warning(
        "Exit: unsaved edits changed since the prompt; review the list and \
         confirm again. Nothing was discarded",
    );
    app.ui_state.app_quit_confirm = Some(quit_prompt_of(unsaved));
    app.ui_state.quit_confirm_refreshed = true;
    app.mark_quit_prompt();
    Task::none()
}

fn decline_quit() -> Task<Message> {
    crate::diagnostics::log_info("Quit: not quitting, Signex stays open");
    iced::system::cancel_quit()
}

fn prune_settled_quit_confirm(app: &mut Signex) -> Task<Message> {
    let Some(confirm) = &app.ui_state.app_quit_confirm else {
        return Task::none();
    };
    let shown = ShownQuit {
        files: &confirm.dirty_paths,
        rows: &confirm.dirty_rows,
        keymap_draft: confirm.keymap_draft,
    };
    let holds = QuitHolds {
        unreviewed: app.extensions.close_check.shown(CloseTarget::App).is_some(),
        profile_writes: profile_quit_wait::is_asking(app),
    };
    let left = app.document_state.quit_still_lists(
        &shown,
        unsaved_elsewhere(app),
        app.asks_about_keymap_draft(),
        holds,
    );
    if let Some(left) = left {
        app.ui_state.app_quit_confirm = Some(quit_prompt_of(left));
        return Task::none();
    }
    close_check::forget(app, CloseTarget::App);
    app.ui_state.app_quit_confirm = None;
    app.ui_state.quit_confirm_refreshed = false;
    app.ui_state.quit_prompt_unsaved = None;
    Signex::decline_quit()
}

fn close_main_window_now(app: &mut Signex) -> Task<Message> {
    close_main_window_after(app, LastLook::Owed)
}

fn close_main_window_after(app: &mut Signex, look: LastLook) -> Task<Message> {
    app.ui_state.quit_end.go_on();
    // A keymap write that may not save is waited for before any quit
    // teardown, so a quit that then asks loses nothing (#3325).
    if let Some(wait) = app.wait_for_keymap_write_before_quit() {
        return wait;
    }
    // So are the rule-profile writes, and one a quit could not save before
    // runs again first (#4269).
    if let Some(wait) = profile_quit_wait::wait_before_quit(app) {
        return wait;
    }
    // So is an export under way. With no window left the exit itself waits.
    let step = match app.ui_state.main_window_opened {
        true => QuitStep::CloseWindow,
        false => QuitStep::Exit,
    };
    if let Some(wait) = app.wait_for_exports_before_quit(step) {
        return wait;
    }
    // So are the project commits still queued or running (#4291).
    if let Some(wait) = app.wait_for_commits_before_quit() {
        return wait;
    }
    // So are the last writes, a debounced dock layout (#692) among them;
    // then the quit looks for unsaved work once more (#4567). With no window
    // to ask in they are in the flush.
    if app.ui_state.main_window_opened && look == LastLook::Owed {
        return last_quit_wait::start(app);
    }
    // The quit goes through: each extension a Close anyway passed over is
    // told now, and waited for at most the budget (#4206).
    if let Some(wait) = crate::extension::close_anyway::tell_before_exit(app) {
        return wait;
    }
    last_quit_wait::finish(app)
}

fn prepare_quit(app: &mut Signex) -> bool {
    settle_open_documents(app, SettleScope::All) && !app.hold_quit_while_path_op()
}

fn hold_quit_while_path_op(app: &mut Signex) -> bool {
    if !app.document_state.new_project_writes.is_empty() {
        let detail = signex_i18n::Translatable::new(signex_i18n::ids::DIALOG_NEW_PROJECT_QUIT_HELD);
        crate::diagnostics::log_warning(detail.render_en_us());
        app.document_view.error_notice = Some(crate::app::state::ErrorNotice::quit_held(detail));
        return true;
    }
    if app.document_state.pending_path_ops.is_empty() {
        return false;
    }
    let detail =
        signex_i18n::Translatable::new(if app.document_state.pending_path_ops.rewrite_running() {
            signex_i18n::ids::NOTICE_QUIT_HELD_REWRITE
        } else {
            signex_i18n::ids::NOTICE_QUIT_HELD_PATH_OP
        });
    crate::diagnostics::log_warning(detail.render_en_us());
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::quit_held(detail));
    true
}

fn handle_app_quit_confirm(
    app: &mut Signex,
    choice: crate::app::ProjectCloseChoice,
) -> Task<Message> {
    use crate::app::ProjectCloseChoice;
    // The extension stage answers its own buttons (#3897).
    if let Some(answer) = super::unreviewed::answer_quit_prompt(app, choice) {
        return answer;
    }
    // A move may have started behind a prompt that was already open; the
    // prompt stays up so the choice can be made again.
    let declines = matches!(
        choice,
        ProjectCloseChoice::Cancel
            | ProjectCloseChoice::SaveProjectAs
            | ProjectCloseChoice::Review
            | ProjectCloseChoice::CloseAnyway
    );
    if !declines && app.hold_quit_while_path_op() {
        return Task::none();
    }
    let Some(state) = app.ui_state.app_quit_confirm.take() else {
        return Task::none();
    };
    match choice {
        // Save Project As is answered by `handle_app_quit_choice`; here it
        // declines the quit like Cancel.
        ProjectCloseChoice::Cancel | ProjectCloseChoice::SaveProjectAs => {
            app.ui_state.quit_prompt_unsaved = None;
            // The next quit runs a failed profile write again first (#4269).
            profile_quit_wait::stop_asking(app);
            close_check::forget(app, CloseTarget::App);
            // An earlier wait may still run: its end closes nothing, and
            // what was answered before it goes.
            supersede_waits(app);
            forget_answers(app);
            Signex::decline_quit()
        }
        ProjectCloseChoice::DiscardAll => {
            // Discard only what the user was shown. An edit made since
            // (a window that was not locked, a route nobody thought of)
            // is NOT in the list: refresh the confirm, keep it open, and
            // leave every recovery copy alone. A value still typed in a
            // box is committed first, as a quit does, so it counts; so
            // does a further edit to a listed file, row or board sketch
            // (#3996).
            settle_typed_drafts(app, SettleScope::All);
            let edited_since = app.edited_behind_quit_prompt();
            let unsaved = unsaved_to_ask(app);
            let shown = ShownQuit {
                files: &state.dirty_paths,
                rows: &state.dirty_rows,
                keymap_draft: state.keymap_draft,
            };
            if unsaved.asks_again(&shown, edited_since) {
                return ask_quit_again(app, unsaved);
            }
            // Only noted here: the quit may still be called off. The edits,
            // and their recovery copies, go in `last_quit_wait::finish`.
            app.agree_to_drop_keymap_draft();
            profile_quit_wait::agree_to_discard(app);
            app.close_main_window_now()
        }
        ProjectCloseChoice::SaveAll => {
            // Start every dirty file's write off the UI thread; Signex
            // closes once all of them completed, and stays open with a
            // reason for anything still unsaved so nothing is lost. A
            // sketch drawn behind the prompt is applied first, or the
            // prompt stays up.
            if !settle_open_modes(app, SettleScope::All) {
                app.ui_state.app_quit_confirm = Some(state);
                return Task::none();
            }
            app.ui_state.quit_prompt_unsaved = None;
            // A failed profile write is run again before the quit closes.
            profile_quit_wait::stop_asking(app);
            // A read-only project is left out; the quit gate prompts for
            // it again (#2904).
            let paths = app.saveable_paths("Exit", &state.dirty_paths);
            app.begin_save_all(
                "Save All (exit)",
                &paths,
                &state.dirty_rows,
                crate::app::contracts::SaveAllNext::Quit,
            )
        }
        ProjectCloseChoice::DiscardReadOnly => {
            // Settings changed behind the prompt were not shown (#4561).
            let dropped = (app.document_state)
                .read_only_discard(&state.dirty_paths, state.dirty_rows.len())
                .files;
            if app.any_edited_behind_quit_prompt(&dropped) {
                let unsaved = unsaved_to_ask(app);
                return ask_quit_again(app, unsaved);
            }
            app.discard_read_only_then_quit(&state)
        }
        // The extension stage's buttons are not this stage's: it stays up.
        ProjectCloseChoice::Review | ProjectCloseChoice::CloseAnyway => {
            app.ui_state.app_quit_confirm = Some(state);
            Task::none()
        }
    }
}
