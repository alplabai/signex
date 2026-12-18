//! Completion of an off-thread library refresh (#1374).

use iced::Task;
use signex_library::LibraryError;

use super::*;
use crate::library::refresh::{RefreshFollowUp, RefreshSnapshotCell};

impl Signex {
    /// Request an off-thread refresh of the library at `root`; the caches
    /// update when the result lands (see [`Self::handle_refresh_finished`]).
    pub(crate) fn refresh_library_task(
        &mut self,
        root: &std::path::Path,
        follow_up: RefreshFollowUp,
    ) -> Task<Message> {
        refresh_library_task(self, root, follow_up)
    }

    /// Apply a finished refresh unless it is stale, then run the follow-ups
    /// that were waiting for it.
    pub(super) fn handle_refresh_finished(
        &mut self,
        path: std::path::PathBuf,
        generation: u64,
        snapshot: RefreshSnapshotCell,
    ) -> Task<Message> {
        handle_refresh_finished(self, path, generation, snapshot)
    }

    /// Apply the previews a worker re-resolved after a primitive save,
    /// unless a newer plan or a closed library made them stale.
    pub(super) fn handle_previews_reread(
        &mut self,
        readout: crate::library::preview_refresh::PreviewReadoutCell,
    ) {
        handle_previews_reread(self, readout)
    }

    /// Apply a row re-read by a worker, unless it went stale.
    pub(super) fn handle_editor_reloaded(
        &mut self,
        readout: crate::library::shared_resolver::OneShotCell<
            crate::library::preview_reads::EditorReloadOutcome,
        >,
    ) -> Task<Message> {
        handle_editor_reloaded(self, readout)
    }

    /// Apply the primitives a worker looked up for a preview tab.
    pub(super) fn handle_preview_tab_resolved(
        &mut self,
        readout: crate::library::shared_resolver::OneShotCell<
            crate::library::preview_reads::TabResolveOutcome,
        >,
    ) {
        handle_preview_tab_resolved(self, readout)
    }

    fn after_refresh_applied(
        &mut self,
        path: &std::path::Path,
        follow_up: RefreshFollowUp,
    ) -> Task<Message> {
        after_refresh_applied(self, path, follow_up)
    }

    fn after_refresh_failed(
        &mut self,
        path: &std::path::Path,
        follow_up: RefreshFollowUp,
        error: &LibraryError,
    ) {
        after_refresh_failed(self, path, follow_up, error)
    }

    fn library_display_name(&self, path: &std::path::Path) -> String {
        library_display_name(self, path)
    }
}

fn refresh_library_task(
    app: &mut Signex,
    root: &std::path::Path,
    follow_up: RefreshFollowUp,
) -> Task<Message> {
    crate::library::refresh::refresh_task(&mut app.library, root, follow_up)
}

fn handle_refresh_finished(
    app: &mut Signex,
    path: std::path::PathBuf,
    generation: u64,
    snapshot: RefreshSnapshotCell,
) -> Task<Message> {
    let snapshot = snapshot.take().unwrap_or_else(|| {
        Err(LibraryError::Backend(
            "refresh result was already taken".into(),
        ))
    });
    let finish = app.library.finish_refresh(&path, generation, snapshot);
    // The library's path now: a relocation may have moved it while the
    // read ran.
    let path = finish.root;
    let applied = matches!(finish.applied, Some(Ok(())));
    let failure = match finish.applied {
        Some(Err(error)) => Some(error),
        Some(Ok(())) => None,
        None => {
            tracing::debug!(
                target: "signex::library",
                path = %path.display(),
                "refresh_finished: superseded or library closed; nothing applied"
            );
            None
        }
    };
    if let Some(error) = &failure {
        // One Messages warning per failed read. A follow-up with its own
        // wording (external edit, pricing) replaces the generic one.
        let has_own_wording = finish.follow_ups.iter().any(|f| {
            matches!(
                f,
                RefreshFollowUp::ExternalEdit { .. }
                    | RefreshFollowUp::PricingSaved
                    | RefreshFollowUp::HistoryRestored
            )
        });
        if !has_own_wording {
            let name = app.library_display_name(&path);
            crate::diagnostics::log_warning(format!(
                "[library] refresh of {name} failed ({error}); its cache may be stale"
            ));
        }
    }
    let mut tasks = Vec::new();
    if applied {
        // An in-use symbol Delete counts its rows again (#2572).
        app.recount_symbol_delete();
        // Who holds which row, for the browser's lock icons (#3437).
        tasks.push(app.list_row_locks_after_refresh(&path));
    }
    for follow_up in finish.follow_ups {
        match &failure {
            None => tasks.push(app.after_refresh_applied(&path, follow_up)),
            Some(error) => app.after_refresh_failed(&path, follow_up, error),
        }
    }
    Task::batch(tasks)
}

fn handle_previews_reread(
    app: &mut Signex,
    readout: crate::library::preview_refresh::PreviewReadoutCell,
) {
    match readout.take() {
        Some(Some(readout)) => app
            .library
            .apply_preview_readout(&mut app.document_state.row_drafts, readout),
        Some(None) => crate::diagnostics::log_warning(
            "[library] re-reading previews after a primitive save did not finish; \
                 open previews may show the earlier copy",
        ),
        None => {}
    }
}

fn handle_editor_reloaded(
    app: &mut Signex,
    readout: crate::library::shared_resolver::OneShotCell<
        crate::library::preview_reads::EditorReloadOutcome,
    >,
) -> Task<Message> {
    use crate::library::preview_reads::ReloadApplied;
    let outcome = match readout.take() {
        Some(Some(outcome)) => outcome,
        Some(None) => {
            crate::diagnostics::log_warning(
                "[library] re-reading a component row did not finish; \
                     the open copy was left as it is",
            );
            return Task::none();
        }
        None => return Task::none(),
    };
    let address = outcome.address().clone();
    match app
        .library
        .apply_editor_reload(&mut app.document_state.row_drafts, outcome)
    {
        ReloadApplied::Failed | ReloadApplied::Refused => {
            app.sync_diagnostics_panel_ctx();
            Task::none()
        }
        ReloadApplied::Replaced {
            resolve_tab: Some(tab),
        } => crate::library::preview_reads::tab_resolve_task(
            &mut app.library,
            &app.document_state.row_drafts,
            &address,
            tab,
        ),
        ReloadApplied::Replaced { resolve_tab: None }
        | ReloadApplied::Rebased
        | ReloadApplied::Dropped => Task::none(),
    }
}

fn handle_preview_tab_resolved(
    app: &mut Signex,
    readout: crate::library::shared_resolver::OneShotCell<
        crate::library::preview_reads::TabResolveOutcome,
    >,
) {
    match readout.take() {
        Some(Some(outcome)) => app
            .library
            .apply_tab_resolve(&mut app.document_state.row_drafts, outcome),
        Some(None) => crate::diagnostics::log_warning(
            "[library] looking up a component preview's primitives did not finish; \
                 switch tabs to try again",
        ),
        None => {}
    }
}

fn after_refresh_applied(
    app: &mut Signex,
    path: &std::path::Path,
    follow_up: RefreshFollowUp,
) -> Task<Message> {
    match follow_up {
        RefreshFollowUp::Nothing | RefreshFollowUp::PricingSaved => {}
        RefreshFollowUp::RevealSelected => return app.reveal_selected_browser_row(path),
        RefreshFollowUp::CleanEditors(rows) => return app.refresh_clean_editors(path, &rows),
        RefreshFollowUp::HistoryRestored => {
            crate::diagnostics::log_info(format!(
                "[reload] LibraryBrowser tab {} refreshed",
                path.display()
            ));
            app.refresh_panel_ctx();
        }
        RefreshFollowUp::ExternalEdit { own_edit, .. } => {
            if !own_edit {
                let name = app.library_display_name(path);
                crate::diagnostics::log_info(format!("[library] {name} changed on disk; reloaded"));
            }
            app.refresh_panel_ctx();
        }
    }
    Task::none()
}

fn after_refresh_failed(
    app: &mut Signex,
    path: &std::path::Path,
    follow_up: RefreshFollowUp,
    error: &LibraryError,
) {
    let name = app.library_display_name(path);
    match follow_up {
        RefreshFollowUp::ExternalEdit { stamp, .. } => {
            crate::diagnostics::log_warning(format!(
                "[library] {name} changed on disk but could not be reloaded: {error}"
            ));
            // Re-stamp so a persistent failure is reported once, not on
            // every tick.
            if let Some(lib) = app.library.library_at_mut(path) {
                lib.observed_stamp = Some(stamp);
            }
            app.refresh_panel_ctx();
        }
        RefreshFollowUp::HistoryRestored => {
            let reason = error.to_string();
            let line = match reason.split_once(crate::library::refresh::REOPEN_FAILED) {
                Some((_, open_error)) => format!(
                    "[reload] LocalGitAdapter::open({}) failed: {open_error}",
                    path.display()
                ),
                None => format!("[reload] reload_tables({}) failed: {error}", path.display()),
            };
            crate::diagnostics::log_warning(line);
        }
        RefreshFollowUp::PricingSaved => {
            crate::diagnostics::log_warning(format!(
                "{name}: prices were saved but the library view could not be reloaded: {error}"
            ));
        }
        // Reported once by `handle_refresh_finished`.
        RefreshFollowUp::Nothing
        | RefreshFollowUp::RevealSelected
        | RefreshFollowUp::CleanEditors(_) => {}
    }
}

fn library_display_name(app: &Signex, path: &std::path::Path) -> String {
    app.library
        .library_at(path)
        .map(|lib| lib.display_name.clone())
        .unwrap_or_else(|| path.display().to_string())
}

impl Signex {
    /// Land the refresh `refresh_library_task` last started for `path`, as
    /// the runtime would once its blocking read finished: same read, same
    /// completion handler, no thread. For tests, which cannot run a `Task`.
    #[doc(hidden)]
    pub fn land_pending_refresh(&mut self, path: &std::path::Path) -> Task<Message> {
        land_pending_refresh(self, path)
    }

    /// [`Self::land_pending_refresh`] for a read stamped `generation`,
    /// which the library may have moved past.
    #[doc(hidden)]
    pub fn land_refresh_with_generation(
        &mut self,
        path: &std::path::Path,
        generation: u64,
    ) -> Task<Message> {
        land_refresh_with_generation(self, path, generation)
    }
}

fn land_pending_refresh(app: &mut Signex, path: &std::path::Path) -> Task<Message> {
    let generation = app.library.refresh_generations[path];
    app.land_refresh_with_generation(path, generation)
}

fn land_refresh_with_generation(
    app: &mut Signex,
    path: &std::path::Path,
    generation: u64,
) -> Task<Message> {
    let library_id = app
        .library
        .library_at(path)
        .expect("library mounted")
        .library_id;
    let adapter = app.library.set.get(library_id).expect("adapter mounted");
    let snapshot = crate::library::state::LibrarySnapshot::read(adapter, path);
    let cell = RefreshSnapshotCell::new(snapshot);
    app.handle_refresh_finished(path.to_path_buf(), generation, cell)
}
