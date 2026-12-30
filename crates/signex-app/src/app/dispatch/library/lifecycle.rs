//! Library lifecycle handlers — the Open / Close library commands, the
//! close-library confirmation modal (Save All / Discard All / Cancel),
//! and the left-dock library-tree node toggle.
//!
//! Split out of the library dispatcher (`dispatch/library`).

use super::*;
use crate::library::access::library_parts;

impl Signex {
    /// File ▸ Library ▸ Open Library… — runs the file picker on
    /// the directory level and lands in [`LibraryMessage::OpenLibraryAt`].
    pub(super) fn handle_open_library_dialog(&mut self) -> Task<Message> {
        handle_open_library_dialog(self)
    }

    /// Result of the `rfd` directory pick — mount the library at `path`,
    /// routing any open error into the recovery flow.
    pub(super) fn handle_open_library_at(&mut self, path: std::path::PathBuf) -> Task<Message> {
        handle_open_library_at(self, path)
    }

    /// [`Self::handle_open_library_at`]; `as_project` ranks `path` as a
    /// project library even though no project lists it yet (Locate Library
    /// repoints the entries only after the mount).
    pub(super) fn open_library_at_as(
        &mut self,
        path: std::path::PathBuf,
        as_project: bool,
    ) -> Task<Message> {
        open_library_at_as(self, path, as_project)
    }

    /// Every library path the open projects list.
    pub(super) fn open_project_library_paths(&self) -> Vec<std::path::PathBuf> {
        open_project_library_paths(self)
    }

    /// The open project that lists `path` as a library, if any.
    pub(crate) fn owning_project_of_library(
        &self,
        path: &std::path::Path,
    ) -> Option<crate::app::state::ProjectId> {
        owning_project_of_library(self, path)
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
        handle_mount_finished(self, path, prepared)
    }

    /// [`Self::handle_mount_finished`] for one mount, before the
    /// required-library check.
    fn finish_one_mount(
        &mut self,
        path: std::path::PathBuf,
        prepared: crate::library::mount::PreparedMountCell,
    ) -> Task<Message> {
        finish_one_mount(self, path, prepared)
    }

    /// Once no mount is pending, say in Messages which libraries the ones
    /// mounted since the last check require and no open library is (#3112).
    /// Waiting for the batch keeps a library mounted later in the same batch
    /// from being reported. Not fatal: parts that use them stay unresolved.
    fn report_required_libraries_once_settled(&mut self) {
        report_required_libraries_once_settled(self)
    }

    /// When `path` is the bundled stock and its mount failed, mount the
    /// stock copies refused while it was mounting (#1894).
    fn readmit_stock_copies(&mut self, path: &std::path::Path) -> Task<Message> {
        readmit_stock_copies(self, path)
    }

    /// Close an open library — diverts to the confirm modal when any
    /// Component Preview editor against it is dirty, so the user can Save
    /// All / Discard All / Cancel rather than lose the edits silently.
    pub(crate) fn handle_close_library(&mut self, path: std::path::PathBuf) -> Task<Message> {
        handle_close_library(self, path)
    }

    /// Direct opener for the close-library confirm modal — used when
    /// callers already know the dirty list.
    pub(super) fn handle_confirm_close_library(
        &mut self,
        library_path: std::path::PathBuf,
        dirty_editors: Vec<EditorAddress>,
    ) -> Task<Message> {
        handle_confirm_close_library(self, library_path, dirty_editors)
    }

    /// Open the close-library confirm modal for `dirty_editors`.
    pub(super) fn raise_close_library_prompt(
        &mut self,
        library_path: std::path::PathBuf,
        dirty_editors: Vec<EditorAddress>,
    ) {
        raise_close_library_prompt(self, library_path, dirty_editors)
    }

    /// Every `.snxlib` a symbol / footprint draft can belong to: the mounted
    /// libraries plus those the open projects list. The candidate set for
    /// [`owning_libraries`](crate::app::state::scope::owning_libraries).
    pub(crate) fn draft_library_roots(&self) -> Vec<std::path::PathBuf> {
        draft_library_roots(self)
    }

    /// Hand the open libraries' `.snxlib` files to the document state, where
    /// a footprint's owner reads them (#3803). Run at the start of each
    /// update and each headless command, and before the end-of-update
    /// revision tracker; handed over only when the set changed.
    pub(crate) fn sync_open_library_files(&mut self) {
        sync_open_library_files(self)
    }

    /// The case rule that decides which library owns the draft at `path`:
    /// the one rule every prompt uses, so a draft has one owner in all of
    /// them on a volume that mixes case rules.
    pub(crate) fn draft_fold(&self, path: &std::path::Path) -> crate::app::state::CaseFold {
        draft_fold(self, path)
    }

    /// [`Self::draft_fold`] for every dirty draft.
    pub(crate) fn dirty_draft_folds(
        &self,
    ) -> std::collections::HashMap<std::path::PathBuf, crate::app::state::CaseFold> {
        dirty_draft_folds(self)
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
        dirty_primitive_paths_of_library(self, root)
    }

    /// User picked Save All / Discard All / Cancel in the close prompt.
    pub(super) fn handle_close_library_confirm(
        &mut self,
        choice: CloseLibraryChoice,
    ) -> Task<Message> {
        handle_close_library_confirm(self, choice)
    }
}

fn handle_open_library_dialog(app: &mut Signex) -> Task<Message> {
    let dialog = app.ui_state.io.picker.dialog().title_in(
        &app.ui_state.i18n,
        signex_i18n::ids::FILE_DIALOG_OPEN_LIBRARY,
    );
    Task::perform(
        async move {
            dialog
                .pick_folder()
                .await
                .map(crate::io_ports::FolderPick::into_path)
        },
        |path| Message::Library(LibraryMessage::OpenLibraryAt(path)),
    )
}

fn handle_open_library_at(app: &mut Signex, path: std::path::PathBuf) -> Task<Message> {
    app.open_library_at_as(path, false)
}

fn open_library_at_as(
    app: &mut Signex,
    path: std::path::PathBuf,
    as_project: bool,
) -> Task<Message> {
    let mut project_paths = app.open_project_library_paths();
    if as_project {
        project_paths.push(path.clone());
    }
    let (library, drafts, asker) = library_parts(app);
    let opened = commands::open_library_among_with_drafts(
        library,
        path.clone(),
        &project_paths,
        drafts,
        &asker,
    );
    if let Err(e) = opened {
        tracing::warn!(target: "signex::library", error = %e, path = %path.display(), "open_library failed");
        // Recoverable failures open their recovery dialog; anything
        // else must still reach the user, so raise the error card.
        if !route_open_error(&mut app.library, &path, &e) {
            app.document_view.error_notice = Some(open_error_notice(
                &app.library,
                &path,
                signex_i18n::ids::NOTICE_LIBRARY_CANNOT_OPEN,
                &e,
            ));
        }
    }
    Task::none()
}

fn open_project_library_paths(app: &Signex) -> Vec<std::path::PathBuf> {
    app.document_state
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

fn owning_project_of_library(
    app: &Signex,
    path: &std::path::Path,
) -> Option<crate::app::state::ProjectId> {
    app.document_state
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

fn handle_mount_finished(
    app: &mut Signex,
    path: std::path::PathBuf,
    prepared: crate::library::mount::PreparedMountCell,
) -> Task<Message> {
    app.library.end_preparation(&prepared);
    let task = app.finish_one_mount(path.clone(), prepared.clone());
    // Dropped, refused or failed: the store must not keep it open.
    let (library, _, asker) = library_parts(app);
    library.release_unmounted(&path, &prepared, &asker);
    app.report_required_libraries_once_settled();
    task
}

fn finish_one_mount(
    app: &mut Signex,
    path: std::path::PathBuf,
    prepared: crate::library::mount::PreparedMountCell,
) -> Task<Message> {
    let Some(intent) = app.library.take_mount_intent(&path) else {
        tracing::debug!(
            target: "signex::library",
            path = %path.display(),
            "mount_finished: no longer pending (closed while preparing); discarding"
        );
        app.picker_mount_settled(&path, Some("cancelled".into()));
        return Task::none();
    };
    let Some(result) = prepared.take() else {
        tracing::warn!(
            target: "signex::library",
            path = %path.display(),
            "mount_finished: payload already taken; library not mounted"
        );
        app.picker_mount_settled(&path, Some("cancelled".into()));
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
    let report = |this: &mut Signex, path: &std::path::Path, err: &signex_library::LibraryError| {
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
            let newly_mounted = app.library.library_at(&prepared.entry.root).is_none();
            let project_paths = app.open_project_library_paths();
            let (library, drafts, asker) = library_parts(app);
            let mounted =
                library.mount_prepared_among_with_drafts(prepared, &project_paths, drafts, &asker);
            if let Err(e) = mounted {
                report(app, &path, &e);
                return app.readmit_stock_copies(&path);
            }
            app.library.drift.check_pending = true;
            app.library.requires_unchecked.push(path.clone());
            // The primitive picker's "Link without copying" binds now.
            let link = app.picker_link_after_mount(&path);
            app.picker_mount_settled(&path, None);
            // Sheets opened before this library mounted skipped its
            // symbols; scan them now (#1449).
            if newly_mounted {
                app.rescan_library_updates_after_mount(library_id);
            }
            link
        }
        Err(e) => {
            // A library server the user has not confirmed: ask, rather
            // than report a failure (`origin_trust.rs`).
            if let Some(origin) = crate::library::database_mounts::unconfirmed_origin_of(&e) {
                app.picker_mount_settled(&path, Some(e.to_string()));
                app.ask_origin_trust(origin, path, intent);
                return Task::none();
            }
            report(app, &path, &e);
            return app.readmit_stock_copies(&path);
        }
    };
    let open = match intent {
        crate::library::mount::MountIntent::Silent => Task::none(),
        crate::library::mount::MountIntent::OpenBrowserTab => app.finish_open_library_browser(path),
    };
    Task::batch([link, open])
}

fn report_required_libraries_once_settled(app: &mut Signex) {
    if !app.library.pending_mounts.is_empty() {
        return;
    }
    for line in app.library.missing_required_messages(&app.ui_state.i18n) {
        crate::diagnostics::log_warning(line);
    }
}

fn readmit_stock_copies(app: &mut Signex, path: &std::path::Path) -> Task<Message> {
    let copies = app.library.readmit_stock_copies_after_failure(path);
    if copies.is_empty() {
        return Task::none();
    }
    crate::library::mount::spawn_pending_mounts(app, copies)
}

fn handle_close_library(app: &mut Signex, path: std::path::PathBuf) -> Task<Message> {
    let dirty = app
        .library
        .dirty_editors_for_library(&app.document_state.row_drafts, &path);
    if dirty.is_empty() && app.dirty_primitive_paths_of_library(&path).is_empty() {
        app.close_library_or_defer(&path);
    } else {
        app.raise_close_library_prompt(path, dirty);
    }
    Task::none()
}

fn handle_confirm_close_library(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    dirty_editors: Vec<EditorAddress>,
) -> Task<Message> {
    app.raise_close_library_prompt(library_path, dirty_editors);
    Task::none()
}

fn raise_close_library_prompt(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    dirty_editors: Vec<EditorAddress>,
) {
    let library_name = app.library.library_label(&library_path);
    let dirty_paths = app.dirty_primitive_paths_of_library(&library_path);
    app.library.close_library_confirm = Some(CloseLibraryConfirmState {
        library_path,
        library_name,
        dirty_editors,
        dirty_paths,
    });
}

fn draft_library_roots(app: &Signex) -> Vec<std::path::PathBuf> {
    let mut roots: Vec<std::path::PathBuf> = app
        .library
        .open_libraries
        .iter()
        .map(|lib| lib.root.clone())
        .collect();
    for project in &app.document_state.projects {
        for entry in &project.data.libraries {
            roots.push(project.data.resolve_library_path(entry));
        }
    }
    roots.sort();
    roots.dedup();
    roots
}

fn sync_open_library_files(app: &mut Signex) {
    let open = app.library.open_libraries.iter().map(|lib| &lib.root);
    let copy = &app.document_state.open_library_files;
    if !open.clone().eq(copy.iter()) {
        (app.document_state).replace_open_library_files(open.cloned().collect());
    }
}

fn draft_fold(app: &Signex, path: &std::path::Path) -> crate::app::state::CaseFold {
    app.identity_fold_for(path)
}

fn dirty_draft_folds(
    app: &Signex,
) -> std::collections::HashMap<std::path::PathBuf, crate::app::state::CaseFold> {
    app.document_state
        .unsaved_drafts()
        .into_iter()
        .map(|path| {
            let fold = app.draft_fold(&path);
            (path, fold)
        })
        .collect()
}

fn dirty_primitive_paths_of_library(
    app: &Signex,
    root: &std::path::Path,
) -> Vec<std::path::PathBuf> {
    use crate::app::state::scope::{owning_libraries, path_key_with};
    let mut roots: Vec<std::path::PathBuf> = app
        .library
        .open_libraries
        .iter()
        .map(|lib| lib.root.clone())
        .collect();
    roots.push(root.to_path_buf());
    roots.sort();
    roots.dedup();
    let mut paths: Vec<std::path::PathBuf> = app
        .document_state
        .unsaved_drafts()
        .into_iter()
        .filter(|path| {
            // Libraries sharing a folder all list its drafts.
            let fold = app.draft_fold(path);
            owning_libraries(path, &roots, fold)
                .into_iter()
                .any(|owner| path_key_with(owner, fold) == path_key_with(root, fold))
        })
        .collect();
    paths.sort();
    paths
}

fn handle_close_library_confirm(app: &mut Signex, choice: CloseLibraryChoice) -> Task<Message> {
    let Some(confirm) = app.library.close_library_confirm.take() else {
        return Task::none();
    };
    match choice {
        CloseLibraryChoice::Cancel => {
            // The user kept the library open: a close still waiting for
            // writes must not unmount it later.
            app.library
                .cancel_pending_close(&confirm.library_path, "the close prompt was cancelled");
            app.drop_library_removal(&confirm.library_path);
        }
        CloseLibraryChoice::DiscardAll => {
            // Discard only what the user was shown: an edit made since
            // is not in the list, so the prompt is raised again with
            // the live list and nothing is discarded.
            let live_rows = app
                .library
                .dirty_editors_for_library(&app.document_state.row_drafts, &confirm.library_path);
            let live_paths = app.dirty_primitive_paths_of_library(&confirm.library_path);
            if live_rows.iter().any(|r| !confirm.dirty_editors.contains(r))
                || live_paths.iter().any(|p| !confirm.dirty_paths.contains(p))
            {
                crate::diagnostics::log_warning(format!(
                    "Close Library '{}': the unsaved edits changed since the prompt; \
                         review the list and confirm again. Nothing was discarded",
                    confirm.library_name
                ));
                app.raise_close_library_prompt(confirm.library_path, live_rows);
                return Task::none();
            }
            // Drop the library's editors now: a close that waits for
            // writes must not find the discarded drafts dirty and ask
            // again when it comes due.
            let root = &confirm.library_path;
            app.document_state
                .row_drafts
                .retain(|key, _| key.library_path != *root);
            app.library
                .editors
                .retain(|key, _| key.library_path != *root);
            let mut tasks = Vec::new();
            for path in &confirm.dirty_paths {
                tasks.push(app.discard_document_draft(path));
            }
            app.close_library_or_defer(root);
            return Task::batch(tasks);
        }
        CloseLibraryChoice::SaveAll => {
            // Persist every dirty editor's row through the adapter
            // (staged PDFs are written on a worker first), then close
            // the library. A failed save keeps the library open with
            // its drafts and raises the Save Failed card: closing
            // anyway would turn "Save All" into a silent discard
            // (#110). The user can retry, or pick Discard All.
            return app.begin_save_all(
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
