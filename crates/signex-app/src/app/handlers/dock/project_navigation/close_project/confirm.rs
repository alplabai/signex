//! The project-close confirmation modal, and discarding a document's unsaved state.

use super::*;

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
    /// engine and save records, its net colours, its dirty mark, a parked
    /// Export Job draft, and any symbol / footprint editor and tab. The one
    /// discard both Discard All prompts (Close Project, Close Library) run
    /// per file.
    pub(crate) fn discard_document_draft(&mut self, path: &std::path::Path) -> Task<Message> {
        discard_document_draft(self, path)
    }

    /// Drop the symbol/footprint editor behind `path`, and its tab, so a
    /// discarded draft cannot linger as a clean-looking editor that a
    /// later edit would re-dirty and Ctrl+S would write. Such a tab can
    /// have `project_id: None` (a library nested under the project), so
    /// the project-close sweep by `project_id` would never reach it.
    fn discard_primitive_editor(&mut self, path: &std::path::Path) -> Task<Message> {
        discard_primitive_editor(self, path)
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
    // Save Project As is answered by `handle_project_close_choice`; here
    // it closes the prompt like Cancel.
    if matches!(
        choice,
        ProjectCloseChoice::Cancel | ProjectCloseChoice::SaveProjectAs
    ) {
        return Task::none();
    }
    // Look the project up again by id: the list may have shifted while
    // the modal was up.
    if !app
        .document_state
        .projects
        .iter()
        .any(|p| p.id == state.project_id)
    {
        crate::diagnostics::log_warning(format!(
            "Close Project '{}' aborted: the project is no longer open",
            state.project_name
        ));
        app.refresh_panel_ctx();
        return Task::none();
    }
    // A field typed while the prompt was up is an edit of this project
    // too: Save All commits it before the scan below, so it is written.
    // Discard All must not: a refused one leaves the prompt up, and the
    // field would already be an engine edit by then.
    if choice == ProjectCloseChoice::SaveAll {
        app.commit_drafts_of_project(state.project_id);
    }
    // A project opened since the references were read has disk-only
    // children nobody resolved; read again and re-prompt rather than act
    // on stale ownership. One walk serves this check and the scan below.
    let reach = app.document_state.reach_sets(&state.sheet_refs);
    let stale = app
        .document_state
        .stale_causes_with(&state.sheet_refs, &reach);
    if !stale.is_empty() {
        crate::diagnostics::log_warning(format!(
            "Close Project '{}': {}, so the sheet references were re-read; confirm again",
            state.project_name,
            StaleRefs::describe_all(&stale),
        ));
        app.refresh_panel_ctx();
        return app.spawn_close_refs_resolve(state.project_id);
    }
    // An edit since the prompt (an engine reference, a new dirty
    // document) can move a document between `mine` and `kept`. Never act
    // on the stale lists: run the gate again so the user sees the new ones.
    if let Some(idx) = app
        .document_state
        .projects
        .iter()
        .position(|p| p.id == state.project_id)
    {
        let scan = app.current_close_scan_with(idx, &state.sheet_refs, &reach);
        if scan.mine != state.dirty_paths
            || scan.kept != state.kept_paths
            || scan.mine_rows != state.dirty_rows
        {
            crate::diagnostics::log_warning(format!(
                "Close Project '{}': the unsaved documents changed since the prompt; review the list and confirm again",
                state.project_name
            ));
            return app
                .handle_close_refs_resolved(state.project_id, Ok(Box::new(state.sheet_refs)));
        }
    }
    if choice == ProjectCloseChoice::DiscardAll
        && let Some(reason) = state.sheet_refs.discard_blocked_reason()
    {
        // The dialog does not offer Discard All here; a forced message is
        // refused, logged, and the modal stays up for Save All / Cancel.
        crate::diagnostics::log_warning(format!(
            "Close Project '{}': Discard All refused. {reason}",
            state.project_name
        ));
        app.ui_state.project_close_confirm = Some(state);
        app.refresh_panel_ctx();
        return Task::none();
    }
    match choice {
        ProjectCloseChoice::Cancel
        | ProjectCloseChoice::SaveProjectAs
        | ProjectCloseChoice::Review
        | ProjectCloseChoice::CloseAnyway => Task::none(),
        ProjectCloseChoice::SaveAll => {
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
        ProjectCloseChoice::DiscardAll => {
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
        ProjectCloseChoice::DiscardReadOnly => app.discard_read_only_then_close(*state),
    }
}

fn discard_document_draft(app: &mut Signex, path: &std::path::Path) -> Task<Message> {
    app.document_state
        .document_saves
        .forget_where(|p| p == path);
    app.document_state.document_saves.forget_disk_records(path);
    app.document_state.remove_engine(path);
    app.document_state.clear_document_dirty(path);
    app.discard_parked_output_job(path);
    // What was typed while the prompt was up goes with the edits.
    app.drop_drafts_of_closed_sheets();
    app.discard_generated_report_at(path);
    let notebook = app.discard_notebook_at(path);
    Task::batch([notebook, app.discard_primitive_editor(path)])
}

fn discard_primitive_editor(app: &mut Signex, path: &std::path::Path) -> Task<Message> {
    app.keep_owed_cascade(path);
    app.document_state.symbol_editors.remove(path);
    app.document_state.footprint_editors.remove(path);
    let tab_idx = app.document_state.tabs.iter().position(|t| {
        t.path == path
            && matches!(
                t.kind,
                crate::app::TabKind::SymbolEditor(_) | crate::app::TabKind::FootprintEditor(_)
            )
    });
    match tab_idx {
        Some(idx) => app.close_tab_now(idx),
        None => Task::none(),
    }
}
