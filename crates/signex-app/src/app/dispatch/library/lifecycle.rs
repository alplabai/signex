//! Library lifecycle handlers — the Open / Close library commands, the
//! close-library confirmation modal (Save All / Discard All / Cancel),
//! and the left-dock library-tree node toggle.
//!
//! Split out of the library dispatcher (`dispatch/library`).

use super::*;

impl Signex {
    /// File ▸ Library ▸ Open Library… — runs the file picker on
    /// the directory level and lands in [`LibraryMessage::OpenLibraryAt`].
    pub(super) fn handle_open_library_dialog(&mut self) -> Task<Message> {
        let dialog = self.ui_state.io.picker.dialog().title_in(
            &self.ui_state.i18n,
            signex_i18n::ids::FILE_DIALOG_OPEN_LIBRARY,
        );
        Task::perform(async move { dialog.pick_folder().await }, |path| {
            Message::Library(LibraryMessage::OpenLibraryAt(path))
        })
    }

    /// Result of the `rfd` directory pick — mount the library at `path`,
    /// routing any open error into the recovery flow.
    pub(super) fn handle_open_library_at(&mut self, path: std::path::PathBuf) -> Task<Message> {
        self.open_library_at_as(path, false)
    }

    /// [`Self::handle_open_library_at`]; `as_project` ranks `path` as a
    /// project library even though no project lists it yet (Locate Library
    /// repoints the entries only after the mount).
    pub(super) fn open_library_at_as(
        &mut self,
        path: std::path::PathBuf,
        as_project: bool,
    ) -> Task<Message> {
        let mut project_paths = self.open_project_library_paths();
        if as_project {
            project_paths.push(path.clone());
        }
        if let Err(e) = commands::open_library_among_with_drafts(
            &mut self.library,
            path.clone(),
            &project_paths,
            &mut self.document_state.row_drafts,
        ) {
            tracing::warn!(target: "signex::library", error = %e, path = %path.display(), "open_library failed");
            // Recoverable failures open their recovery dialog; anything
            // else must still reach the user, so raise the error card.
            if !route_open_error(&mut self.library, &path, &e) {
                self.document_view.error_notice = Some(open_error_notice(
                    &self.library,
                    &path,
                    signex_i18n::ids::NOTICE_LIBRARY_CANNOT_OPEN,
                    &e,
                ));
            }
        }
        Task::none()
    }

    /// Every library path the open projects list.
    pub(super) fn open_project_library_paths(&self) -> Vec<std::path::PathBuf> {
        self.document_state
            .projects
            .iter()
            .flat_map(|project| {
                project
                    .data
                    .libraries
                    .iter()
                    .map(|e| project.data.resolve_library_path(e))
            })
            .collect()
    }

    /// The open project that lists `path` as a library, if any.
    pub(crate) fn owning_project_of_library(
        &self,
        path: &std::path::Path,
    ) -> Option<crate::app::state::ProjectId> {
        self.document_state
            .projects
            .iter()
            .find(|project| {
                project
                    .data
                    .libraries
                    .iter()
                    .any(|e| project.data.resolve_library_path(e) == path)
            })
            .map(|project| project.id)
    }

    /// A `.snxlib` mount prepared off the UI thread has landed — issue
    /// #99 part 2c.
    ///
    /// Order matters and both early returns are load-bearing:
    ///
    /// 1. **Intent first, from the map.** `take_mount_intent` returning
    ///    `None` means `close_library` cancelled this request while the
    ///    preparation was in flight, so the payload is dropped rather
    ///    than re-mounting a library the user just closed. Reading the
    ///    intent from the map — not from a value captured at spawn time —
    ///    is what preserves a `Silent` → `OpenBrowserTab` upgrade made by
    ///    a second request.
    /// 2. **Then the payload.** The cell is one-shot; a second read
    ///    yields `None`. iced does not clone a `Task::perform` result
    ///    today, so that should be unreachable — it warns instead of
    ///    panicking because a dropped mount is a stale cache, not a
    ///    corrupt one.
    ///
    /// A `Silent` mount opens the Library Missing dialog only when the
    /// `.snxlib` is gone and the path is a library of an open project;
    /// every other `Silent` failure is logged (#532). An `OpenBrowserTab`
    /// mount routes every recoverable error to its dialog and raises a
    /// card for the rest. The synchronous `rfd` directory-pick path
    /// (`handle_open_library_at`) always routes and otherwise raises a card.
    pub(super) fn handle_mount_finished(
        &mut self,
        path: std::path::PathBuf,
        prepared: crate::library::mount::PreparedMountCell,
    ) -> Task<Message> {
        let task = self.finish_one_mount(path, prepared);
        self.report_required_libraries_once_settled();
        task
    }

    /// [`Self::handle_mount_finished`] for one mount, before the
    /// required-library check.
    fn finish_one_mount(
        &mut self,
        path: std::path::PathBuf,
        prepared: crate::library::mount::PreparedMountCell,
    ) -> Task<Message> {
        let Some(intent) = self.library.take_mount_intent(&path) else {
            tracing::debug!(
                target: "signex::library",
                path = %path.display(),
                "mount_finished: no longer pending (closed while preparing); discarding"
            );
            self.picker_mount_settled(&path, Some("cancelled".into()));
            return Task::none();
        };
        let Some(result) = prepared.take() else {
            tracing::warn!(
                target: "signex::library",
                path = %path.display(),
                "mount_finished: payload already taken; library not mounted"
            );
            self.picker_mount_settled(&path, Some("cancelled".into()));
            return Task::none();
        };
        // Raised only for a mount the user asked for by name (#532).
        // `MountIntent::Silent` is the background auto-mount of a
        // project's libraries — popping a blocking card there would
        // greet the user with one modal per stale path at startup, for
        // an operation they never invoked.
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let report =
            |this: &mut Self, path: &std::path::Path, err: &signex_library::LibraryError| {
                this.picker_mount_settled(path, Some(err.to_string()));
                let error = anyhow::anyhow!("could not open library {}: {err}", path.display());
                // Lead with the library name: the Messages panel cuts long lines.
                crate::diagnostics::log_error(&format!("Failed to mount library {name}"), &error);
                // A background mount only logs, except a project library whose
                // file is gone: that gets Library Missing (#1846). Global and
                // stock libraries, and git trouble, never pop a dialog at
                // startup (#532). A mount the user asked for routes fully.
                let silent_missing_owner = match intent {
                    crate::library::mount::MountIntent::OpenBrowserTab => None,
                    crate::library::mount::MountIntent::Silent => {
                        if matches!(err, signex_library::LibraryError::LibraryFileMissing { .. })
                            && !this.library.is_read_only_target(path)
                        {
                            this.owning_project_of_library(path)
                        } else {
                            None
                        }
                    }
                };
                // Several missing libraries queue their dialogs (#1897).
                if let Some(owner) = silent_missing_owner {
                    this.library.raise_missing_library(path, owner);
                    return;
                }
                let routable = matches!(intent, crate::library::mount::MountIntent::OpenBrowserTab);
                if routable && route_open_error(&mut this.library, path, err) {
                    return;
                }
                if matches!(intent, crate::library::mount::MountIntent::OpenBrowserTab) {
                    this.document_view.error_notice = Some(crate::app::state::ErrorNotice::open(
                        crate::app::state::verbatim(format!("{error:#}")),
                    ));
                }
            };
        let link = match result {
            Ok(prepared) => {
                let library_id = prepared.entry.library_id;
                let newly_mounted = self.library.library_at(&prepared.entry.root).is_none();
                let project_paths = self.open_project_library_paths();
                if let Err(e) = self.library.mount_prepared_among_with_drafts(
                    prepared,
                    &project_paths,
                    &mut self.document_state.row_drafts,
                ) {
                    report(self, &path, &e);
                    return self.readmit_stock_copies(&path);
                }
                self.library.drift.check_pending = true;
                self.library.requires_unchecked.push(path.clone());
                // The primitive picker's "Link without copying" binds now.
                let link = self.picker_link_after_mount(&path);
                self.picker_mount_settled(&path, None);
                // Sheets opened before this library mounted skipped its
                // symbols; scan them now (#1449).
                if newly_mounted {
                    self.rescan_library_updates_after_mount(library_id);
                }
                link
            }
            Err(e) => {
                // A library server the user has not confirmed: ask, rather
                // than report a failure (`origin_trust.rs`).
                if let Some(origin) = crate::library::database_mounts::unconfirmed_origin_of(&e) {
                    self.picker_mount_settled(&path, Some(e.to_string()));
                    self.ask_origin_trust(origin, path, intent);
                    return Task::none();
                }
                report(self, &path, &e);
                return self.readmit_stock_copies(&path);
            }
        };
        let open = match intent {
            crate::library::mount::MountIntent::Silent => Task::none(),
            crate::library::mount::MountIntent::OpenBrowserTab => {
                self.finish_open_library_browser(path)
            }
        };
        Task::batch([link, open])
    }

    /// Once no mount is pending, say in Messages which libraries the ones
    /// mounted since the last check require and no open library is (#3112).
    /// Waiting for the batch keeps a library mounted later in the same batch
    /// from being reported. Not fatal: parts that use them stay unresolved.
    fn report_required_libraries_once_settled(&mut self) {
        if !self.library.pending_mounts.is_empty() {
            return;
        }
        for line in self.library.missing_required_messages(&self.ui_state.i18n) {
            crate::diagnostics::log_warning(line);
        }
    }

    /// When `path` is the bundled stock and its mount failed, mount the
    /// stock copies refused while it was mounting (#1894).
    fn readmit_stock_copies(&mut self, path: &std::path::Path) -> Task<Message> {
        let copies = self.library.readmit_stock_copies_after_failure(path);
        if copies.is_empty() {
            return Task::none();
        }
        crate::library::mount::spawn_pending_mounts(copies)
    }

    /// Close an open library — diverts to the confirm modal when any
    /// Component Preview editor against it is dirty, so the user can Save
    /// All / Discard All / Cancel rather than lose the edits silently.
    pub(crate) fn handle_close_library(&mut self, path: std::path::PathBuf) -> Task<Message> {
        let dirty = self
            .library
            .dirty_editors_for_library(&self.document_state.row_drafts, &path);
        if dirty.is_empty() && self.dirty_primitive_paths_of_library(&path).is_empty() {
            self.close_library_or_defer(&path);
        } else {
            self.raise_close_library_prompt(path, dirty);
        }
        Task::none()
    }

    /// Direct opener for the close-library confirm modal — used when
    /// callers already know the dirty list.
    pub(super) fn handle_confirm_close_library(
        &mut self,
        library_path: std::path::PathBuf,
        dirty_editors: Vec<EditorAddress>,
    ) -> Task<Message> {
        self.raise_close_library_prompt(library_path, dirty_editors);
        Task::none()
    }

    /// Open the close-library confirm modal for `dirty_editors`.
    pub(super) fn raise_close_library_prompt(
        &mut self,
        library_path: std::path::PathBuf,
        dirty_editors: Vec<EditorAddress>,
    ) {
        let library_name = self.library.library_label(&library_path);
        let dirty_paths = self.dirty_primitive_paths_of_library(&library_path);
        self.library.close_library_confirm = Some(CloseLibraryConfirmState {
            library_path,
            library_name,
            dirty_editors,
            dirty_paths,
        });
    }

    /// Every `.snxlib` a symbol / footprint draft can belong to: the mounted
    /// libraries plus those the open projects list. The candidate set for
    /// [`owning_libraries`](crate::app::state::scope::owning_libraries).
    pub(crate) fn draft_library_roots(&self) -> Vec<std::path::PathBuf> {
        let mut roots: Vec<std::path::PathBuf> = self
            .library
            .open_libraries
            .iter()
            .map(|lib| lib.root.clone())
            .collect();
        for project in &self.document_state.projects {
            for entry in &project.data.libraries {
                roots.push(project.data.resolve_library_path(entry));
            }
        }
        roots.sort();
        roots.dedup();
        roots
    }

    /// Hand the open libraries' `.snxlib` files to the document state, where
    /// a footprint's owner reads them (#3803). Run at the start of each
    /// update and each headless command, and before the end-of-update
    /// revision tracker; handed over only when the set changed.
    pub(crate) fn sync_open_library_files(&mut self) {
        let open = self.library.open_libraries.iter().map(|lib| &lib.root);
        let copy = &self.document_state.open_library_files;
        if !open.clone().eq(copy.iter()) {
            (self.document_state).replace_open_library_files(open.cloned().collect());
        }
    }

    /// The case rule that decides which library owns the draft at `path`:
    /// the one rule every prompt uses, so a draft has one owner in all of
    /// them on a volume that mixes case rules.
    pub(crate) fn draft_fold(&self, path: &std::path::Path) -> crate::app::state::CaseFold {
        self.identity_fold_for(path)
    }

    /// [`Self::draft_fold`] for every dirty draft.
    pub(crate) fn dirty_draft_folds(
        &self,
    ) -> std::collections::HashMap<std::path::PathBuf, crate::app::state::CaseFold> {
        self.document_state
            .unsaved_drafts()
            .into_iter()
            .map(|path| {
                let fold = self.draft_fold(&path);
                (path, fold)
            })
            .collect()
    }

    /// Dirty symbol and footprint drafts the library at `root` could own,
    /// sorted. Only mounted libraries (and `root`) compete: a library an open
    /// project lists but nobody mounted must not take a draft away from the
    /// one being closed. A draft tied between libraries of one folder is
    /// listed for each of them.
    pub(crate) fn dirty_primitive_paths_of_library(
        &self,
        root: &std::path::Path,
    ) -> Vec<std::path::PathBuf> {
        use crate::app::state::scope::{owning_libraries, path_key_with};
        let mut roots: Vec<std::path::PathBuf> = self
            .library
            .open_libraries
            .iter()
            .map(|lib| lib.root.clone())
            .collect();
        roots.push(root.to_path_buf());
        roots.sort();
        roots.dedup();
        let mut paths: Vec<std::path::PathBuf> = self
            .document_state
            .unsaved_drafts()
            .into_iter()
            .filter(|path| {
                // Libraries sharing a folder all list its drafts.
                let fold = self.draft_fold(path);
                owning_libraries(path, &roots, fold)
                    .into_iter()
                    .any(|owner| path_key_with(owner, fold) == path_key_with(root, fold))
            })
            .collect();
        paths.sort();
        paths
    }

    /// User picked Save All / Discard All / Cancel in the close prompt.
    pub(super) fn handle_close_library_confirm(
        &mut self,
        choice: CloseLibraryChoice,
    ) -> Task<Message> {
        let Some(confirm) = self.library.close_library_confirm.take() else {
            return Task::none();
        };
        match choice {
            CloseLibraryChoice::Cancel => {
                // The user kept the library open: a close still waiting for
                // writes must not unmount it later.
                self.library
                    .cancel_pending_close(&confirm.library_path, "the close prompt was cancelled");
                self.drop_library_removal(&confirm.library_path);
            }
            CloseLibraryChoice::DiscardAll => {
                // Discard only what the user was shown: an edit made since
                // is not in the list, so the prompt is raised again with
                // the live list and nothing is discarded.
                let live_rows = self.library.dirty_editors_for_library(
                    &self.document_state.row_drafts,
                    &confirm.library_path,
                );
                let live_paths = self.dirty_primitive_paths_of_library(&confirm.library_path);
                if live_rows.iter().any(|r| !confirm.dirty_editors.contains(r))
                    || live_paths.iter().any(|p| !confirm.dirty_paths.contains(p))
                {
                    crate::diagnostics::log_warning(format!(
                        "Close Library '{}': the unsaved edits changed since the prompt; \
                         review the list and confirm again. Nothing was discarded",
                        confirm.library_name
                    ));
                    self.raise_close_library_prompt(confirm.library_path, live_rows);
                    return Task::none();
                }
                // Drop the library's editors now: a close that waits for
                // writes must not find the discarded drafts dirty and ask
                // again when it comes due.
                let root = &confirm.library_path;
                self.document_state
                    .row_drafts
                    .retain(|key, _| key.library_path != *root);
                self.library
                    .editors
                    .retain(|key, _| key.library_path != *root);
                let mut tasks = Vec::new();
                for path in &confirm.dirty_paths {
                    tasks.push(self.discard_document_draft(path));
                }
                self.close_library_or_defer(root);
                return Task::batch(tasks);
            }
            CloseLibraryChoice::SaveAll => {
                // Persist every dirty editor's row through the adapter
                // (staged PDFs are written on a worker first), then close
                // the library. A failed save keeps the library open with
                // its drafts and raises the Save Failed card: closing
                // anyway would turn "Save All" into a silent discard
                // (#110). The user can retry, or pick Discard All.
                return self.begin_save_all(
                    "Close Library",
                    &confirm.dirty_paths,
                    &confirm.dirty_editors,
                    crate::app::contracts::SaveAllNext::CloseLibrary {
                        library_path: confirm.library_path,
                    },
                );
            }
        }
        Task::none()
    }
}
