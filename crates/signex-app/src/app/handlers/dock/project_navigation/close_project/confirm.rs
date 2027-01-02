//! The project-close confirmation modal, and discarding a document's unsaved state.

use super::*;
use crate::app::state::document_kinds::document_kinds;
use crate::app::state::{CloseAnswer, ConfirmedClose, ShownClose};

impl Signex {
    /// Resolve the user's Save All / Discard All / Cancel choice on
    /// the project-close confirmation modal. Owned by this module
    /// because it's a follow-up of `close_project_at_tree_path`.
    pub(crate) fn handle_project_close_confirm(
        &mut self,
        choice: crate::app::ProjectCloseChoice,
    ) -> Task<Message> {
        handle_project_close_confirm(self, choice)
    }

    /// Throw away the unsaved state of the document at `path`: its sheet
    /// engine and save records, its net colours, its dirty mark, and what
    /// each kind of document holds there (`state/document_kinds`). The one
    /// discard both Discard All prompts (Close Project, Close Library) run
    /// per file.
    pub(crate) fn discard_document_draft(&mut self, path: &std::path::Path) -> Task<Message> {
        discard_document_draft(self, path)
    }
}

fn handle_project_close_confirm(
    app: &mut Signex,
    choice: crate::app::ProjectCloseChoice,
) -> Task<Message> {
    use crate::app::ProjectCloseChoice;
    // The extension stage answers its own buttons (#3897).
    if let Some(answer) = super::unreviewed::answer_close_prompt(app, choice) {
        return answer;
    }
    // The extension stage's buttons are not this stage's: it stays up.
    if matches!(
        choice,
        ProjectCloseChoice::Review | ProjectCloseChoice::CloseAnyway
    ) {
        return Task::none();
    }
    let Some(state) = app.ui_state.project_close_confirm.take() else {
        return Task::none();
    };
    let target = CloseTarget::Project(state.project_id);
    let answer = match choice {
        ProjectCloseChoice::SaveAll => CloseAnswer::SavesAll,
        ProjectCloseChoice::DiscardAll => CloseAnswer::Discards,
        ProjectCloseChoice::DiscardReadOnly => CloseAnswer::DiscardsReadOnly,
        // Save Project As is answered by `handle_project_close_choice`; here
        // it closes the prompt like Cancel. The other two returned above.
        ProjectCloseChoice::Cancel
        | ProjectCloseChoice::SaveProjectAs
        | ProjectCloseChoice::Review
        | ProjectCloseChoice::CloseAnyway => {
            // The close ended: a Close anyway before it tells nobody (#4206).
            crate::extension::close_anyway::forget_notices(app, target);
            return Task::none();
        }
    };
    // Look the project up again by id: the list may have shifted while
    // the modal was up.
    let Some(closing) = app
        .document_state
        .projects
        .iter()
        .position(|p| p.id == state.project_id)
    else {
        crate::diagnostics::log_warning(format!(
            "Close Project '{}' aborted: the project is no longer open",
            state.project_name
        ));
        app.refresh_panel_ctx();
        return Task::none();
    };
    // A field typed while the prompt was up is an edit of this project too.
    if answer.lands_typed_values() {
        settle_typed_drafts(app, SettleScope::Project(state.project_id));
        // So is a board sketch (#4563); a refused bake leaves the prompt up.
        if !settle_open_modes(app, SettleScope::Project(state.project_id)) {
            app.ui_state.project_close_confirm = Some(state);
            return Task::none();
        }
    }
    let work_now = app.listed_work(&state.dirty_paths, &state.dirty_rows);
    let confirmed = app.document_state.confirmed_close(
        closing,
        answer,
        &ShownClose {
            files: &state.dirty_paths,
            rows: &state.dirty_rows,
            kept: &state.kept_paths,
            work: &state.shown_work,
            work_now: &work_now,
        },
        &state.sheet_refs,
        &library_answers(app),
        &agreed_discards::agreed_for(app, target),
    );
    match confirmed {
        ConfirmedClose::ReadsAgain(stale) => {
            crate::diagnostics::log_warning(format!(
                "Close Project '{}': {}, so the sheet references were re-read; confirm again",
                state.project_name,
                StaleRefs::describe_all(&stale),
            ));
            app.refresh_panel_ctx();
            return app.spawn_close_refs_resolve(state.project_id);
        }
        // Run the gate again so the user sees the new lists.
        ConfirmedClose::AsksAgain => {
            crate::diagnostics::log_warning(format!(
                "Close Project '{}': the unsaved documents changed since the prompt; review the list and confirm again",
                state.project_name
            ));
            return app
                .handle_close_refs_resolved(state.project_id, Ok(Box::new(state.sheet_refs)));
        }
        // The dialog does not offer Discard All here; a forced message is
        // refused, logged, and the modal stays up for Save All / Cancel.
        ConfirmedClose::DiscardRefused(reason) => {
            crate::diagnostics::log_warning(format!(
                "Close Project '{}': Discard All refused. {reason}",
                state.project_name
            ));
            app.ui_state.project_close_confirm = Some(state);
            app.refresh_panel_ctx();
            return Task::none();
        }
        ConfirmedClose::GoesOn => {}
    }
    match answer {
        CloseAnswer::SavesAll => {
            // Start every dirty file's write off the UI thread; the
            // project closes once all of them completed, or stays open
            // with an error modal naming each file AND why it did not
            // save (`handle_save_all_settled`). A read-only project is
            // left out and prompted for again (#2904).
            let paths = app.saveable_paths("Close Project", &state.dirty_paths);
            app.begin_save_all(
                "Save All",
                &paths,
                &state.dirty_rows,
                crate::app::contracts::SaveAllNext::CloseProject {
                    project_id: state.project_id,
                    sheet_refs: Box::new(state.sheet_refs),
                    kept_paths: state.kept_paths,
                },
            )
        }
        CloseAnswer::Discards => {
            // A close refused after the discard would leave the project
            // open without its edits (#4516).
            if is_close_refused(app, state.project_id) {
                return Task::none();
            }
            // Drop dirty engines + clear the dirty flags. The
            // engines map is also swept by
            // `execute_close_project` afterwards,
            // but doing it here too keeps the flow symmetric
            // with SaveAll (after this match the project's
            // dirty marks are gone either way).
            let mut tasks: Vec<Task<Message>> = Vec::new();
            for path in &state.dirty_paths {
                tasks.push(app.discard_document_draft(path));
            }
            // Component Preview rows outlive the project's tabs, so
            // discard their drafts explicitly.
            for address in &state.dirty_rows {
                tasks.push(app.close_component_preview(address));
            }
            tasks.push(app.autosave_sweep());
            tasks.push(app.execute_close_project(
                state.project_id,
                &state.sheet_refs,
                &state.kept_paths,
            ));
            Task::batch(tasks)
        }
        CloseAnswer::DiscardsReadOnly => app.discard_read_only_then_close(*state),
    }
}

fn discard_document_draft(app: &mut Signex, path: &std::path::Path) -> Task<Message> {
    app.document_state.discard_document(path);
    Task::batch(document_kinds().map(|kind| kind.discard(app, path)))
}
