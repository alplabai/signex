//! The extension stage of the Close Project and Exit prompts (#3897): an
//! extension holding unreviewed work makes the prompt open on its reasons
//! first, with Review, Close anyway and Cancel. Close anyway goes on with
//! the close as if no extension had objected (the unsaved list is asked
//! about next, as always); Review and Cancel keep everything open.

use super::*;
use crate::app::ProjectCloseChoice;
use crate::app::state::sheet_refs::CloseScan;
use crate::extension::close_anyway::{self, CloseAnywayAnswers};
use crate::extension::close_check::{self, CloseTarget, UnreviewedWorkAnswers};

impl Signex {
    /// The detached Close Project prompt's window went away without an
    /// answer: a Cancel, so nothing shown or waived for that close stays.
    pub(crate) fn project_close_prompt_vanished(&mut self) {
        project_close_prompt_vanished(self)
    }

    /// The detached Exit prompt's window went away without an answer: a
    /// Cancel, so nothing shown or waived for the quit stays, and a pending
    /// system quit request is declined.
    pub(crate) fn app_quit_prompt_vanished(&mut self) -> Task<Message> {
        app_quit_prompt_vanished(self)
    }

    /// The extensions' answers a close or quit waited for arrived, or
    /// their deadline passed (#4149): the close goes on with them.
    pub(crate) fn handle_unreviewed_work_answered(
        &mut self,
        answers: UnreviewedWorkAnswers,
    ) -> Task<Message> {
        unreviewed_work_answered(self, answers)
    }

    /// The replies to the quit's Close anyway notices came, or their
    /// deadline passed (#4206): the quit goes on as after its other waits,
    /// asking again when unsaved work changed meanwhile, else the window
    /// closes.
    pub(crate) fn handle_close_anyway_answered(
        &mut self,
        answers: CloseAnywayAnswers,
    ) -> Task<Message> {
        close_anyway_answered(self, answers)
    }
}

fn close_anyway_answered(app: &mut Signex, answers: CloseAnywayAnswers) -> Task<Message> {
    if !close_anyway::answers_arrived(app, answers) {
        return Task::none();
    }
    // With the window open, an extension or a person may have edited in
    // the wait: the quit resumes as the other waits do, and asks again.
    if app.ui_state.main_window_opened {
        return app.resume_quit_after_wait();
    }
    // No window to ask in: the quit's last round exits now.
    app.close_main_window_now()
}

fn unreviewed_work_answered(app: &mut Signex, answers: UnreviewedWorkAnswers) -> Task<Message> {
    let Some(target) = close_check::answers_arrived(app, answers) else {
        return Task::none();
    };
    match target {
        CloseTarget::App => app.handle_app_quit_requested(),
        // The close reads its references again and lists the answers kept.
        CloseTarget::Project(id) if app.document_state.projects.iter().any(|p| p.id == id) => {
            app.spawn_close_refs_resolve(id)
        }
        // The project went meanwhile: nothing is left to close.
        CloseTarget::Project(_) => {
            close_check::forget(app, target);
            Task::none()
        }
    }
}

fn project_close_prompt_vanished(app: &mut Signex) {
    if let Some(state) = app.ui_state.project_close_confirm.take() {
        close_check::forget(app, CloseTarget::Project(state.project_id));
    }
}

fn app_quit_prompt_vanished(app: &mut Signex) -> Task<Message> {
    if app.ui_state.app_quit_confirm.take().is_none() {
        return Task::none();
    }
    close_check::forget(app, CloseTarget::App);
    Signex::decline_quit()
}

/// Open the Close Project prompt on the extensions' reasons, keeping the
/// scan so Close anyway and the unsaved stage act on the same lists.
pub(super) fn open_close_prompt(
    app: &mut Signex,
    project_id: ProjectId,
    project_name: String,
    scan: CloseScan,
    sheet_refs: SheetRefs,
) -> Task<Message> {
    let shown_work = app.listed_work(&scan.mine, &scan.mine_rows);
    app.ui_state.project_close_confirm = Some(Box::new(crate::app::ProjectCloseConfirmState {
        project_id,
        project_name,
        dirty_paths: scan.mine,
        dirty_rows: scan.mine_rows,
        shown_work,
        kept_paths: scan.kept,
        sheet_refs,
    }));
    Task::none()
}

/// The Close Project prompt's answer while its extension stage is up;
/// `None` when it is not, and the unsaved prompt answers.
pub(super) fn answer_close_prompt(
    app: &mut Signex,
    choice: ProjectCloseChoice,
) -> Option<Task<Message>> {
    let project_id = app.ui_state.project_close_confirm.as_ref()?.project_id;
    let target = CloseTarget::Project(project_id);
    app.extensions.close_check.shown(target)?;
    Some(match choice {
        ProjectCloseChoice::Review => {
            app.ui_state.project_close_confirm = None;
            close_check::review(app, target)
        }
        ProjectCloseChoice::CloseAnyway => {
            // The listed extensions are told once the project goes (#4206).
            close_check::waive(app, target);
            match app.ui_state.project_close_confirm.take() {
                // The gate runs again on the same references: what is
                // unsaved is asked about next, else the project closes.
                Some(state) => {
                    app.handle_close_refs_resolved(project_id, Ok(Box::new(state.sheet_refs)))
                }
                None => Task::none(),
            }
        }
        ProjectCloseChoice::Cancel | ProjectCloseChoice::SaveProjectAs => {
            close_check::forget(app, target);
            app.ui_state.project_close_confirm = None;
            Task::none()
        }
        // Not this stage's buttons (Enter, a forced message): it stays up.
        ProjectCloseChoice::SaveAll
        | ProjectCloseChoice::DiscardAll
        | ProjectCloseChoice::DiscardReadOnly => Task::none(),
    })
}

/// The Exit prompt's answer while its extension stage is up; `None` when
/// it is not, and the unsaved prompt answers.
pub(super) fn answer_quit_prompt(
    app: &mut Signex,
    choice: ProjectCloseChoice,
) -> Option<Task<Message>> {
    app.ui_state.app_quit_confirm.as_ref()?;
    app.extensions.close_check.shown(CloseTarget::App)?;
    Some(match choice {
        ProjectCloseChoice::Review => {
            end_quit_prompt(app);
            let review = close_check::review(app, CloseTarget::App);
            Task::batch([Signex::decline_quit(), review])
        }
        ProjectCloseChoice::CloseAnyway => {
            // The listed extensions are told at the quit's last step (#4206).
            close_check::waive(app, CloseTarget::App);
            end_quit_prompt(app);
            // The quit gate runs again: what is unsaved is asked about
            // next, else the app quits.
            app.handle_app_quit_requested()
        }
        ProjectCloseChoice::Cancel | ProjectCloseChoice::SaveProjectAs => {
            close_check::forget(app, CloseTarget::App);
            end_quit_prompt(app);
            Signex::decline_quit()
        }
        // Not this stage's buttons (a forced message): it stays up.
        ProjectCloseChoice::SaveAll
        | ProjectCloseChoice::DiscardAll
        | ProjectCloseChoice::DiscardReadOnly => Task::none(),
    })
}

fn end_quit_prompt(app: &mut Signex) {
    app.ui_state.app_quit_confirm = None;
    app.ui_state.quit_confirm_refreshed = false;
    app.ui_state.quit_prompt_unsaved = None;
}
