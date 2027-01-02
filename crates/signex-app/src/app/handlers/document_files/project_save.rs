//! Writing a project's `.snxprj` (#1202, #859).
//!
//! Every save is planned in `update`, written by one worker job and applied
//! by [`Signex::handle_project_file_saved`]; no filesystem or git work runs
//! in `update`. The job creates the pending libraries first and then writes
//! the project listing them (`persist::project_save`). Every write goes
//! through the document-save ledger, so a later write always wins over an
//! earlier one, and a save asked for while one runs queues one follow-up
//! instead of starting a second writer. No save path renames the file: the
//! name is the file stem, changed only by the Rename flow. The
//! concurrent-writer rule is in
//! `docs/superpowers/specs/2026-10-26-project-tab-shell-design.md` §3.

use std::path::Path;

use anyhow::{Context, Result};
use iced::Task;
use signex_commands::admission::Subject;

use super::project_store_save::begin_project_store_write;
use super::save_port::SaveRoute;
use super::save_start::may_save_start;

use crate::app::handlers::autosave_filing::start_due_refiles;
use crate::app::state::{CommitBytes, DiskCheck, ProjectId, ProjectWriteEnd, save_order};
use crate::app::{Message, Signex};
use crate::library::mount::{MountIntent, MountRequest, spawn_pending_mounts};
use crate::persist::{LibraryCreated, ProjectSaveDone, SaveOutcome};

impl Signex {
    /// Save the project's `.snxprj` off the UI thread, asked by `asked_by`.
    /// A clean project is not rewritten. While a write of the file runs, one
    /// follow-up save is queued for when it completes and no task is
    /// returned.
    pub(crate) fn begin_project_save_asked(
        &mut self,
        project_id: ProjectId,
        asked_by: Subject,
    ) -> Result<Task<Message>> {
        begin_project_save(self, project_id, asked_by, false)
    }

    /// [`Self::begin_project_save_asked`] by the window's person, for tests.
    #[cfg(test)]
    pub(crate) fn begin_project_save(&mut self, project_id: ProjectId) -> Result<Task<Message>> {
        self.begin_project_save_asked(project_id, self.window_subject())
    }

    /// [`Self::begin_project_save_asked`] of the project file at `path`.
    pub(crate) fn begin_project_save_at(
        &mut self,
        path: &Path,
        asked_by: Subject,
    ) -> Result<Task<Message>> {
        begin_project_save_at(self, path, asked_by)
    }

    /// The save the person chose on the File Changed card: it replaces what
    /// the refused save found there, and asks again when the file changed
    /// since.
    pub(crate) fn begin_project_save_unchecked(&mut self, path: &Path) -> Result<Task<Message>> {
        begin_project_save_unchecked(self, path)
    }

    /// An off-thread `.snxprj` write finished: apply what the worker did.
    /// Its commit goes as `asked_by`, the subject that asked the save.
    pub(crate) fn handle_project_file_saved(
        &mut self,
        done: ProjectSaveDone,
        asked_by: Option<Subject>,
    ) -> Task<Message> {
        handle_project_file_saved(self, done, asked_by)
    }

    /// Register and mount each library the worker created, if the project is
    /// still the one that asked for it. Returns the mount task and the
    /// libraries that could not be created (they stay pending).
    fn apply_created_libraries(
        &mut self,
        project_id: ProjectId,
        path: &Path,
        libraries: Vec<LibraryCreated>,
    ) -> (Task<Message>, Vec<String>) {
        apply_created_libraries(self, project_id, path, libraries)
    }

    /// Tell the person, in Messages, that the library `library` got no Git
    /// LFS rules because its `.gitattributes` is not a regular file (#3830).
    pub(crate) fn say_lfs_rules_skipped(&self, library: &str) {
        say_lfs_rules_skipped(self, library)
    }

    /// List a created library on the project that still has it pending and
    /// drop the pending entry. False, with a Messages warning, when that
    /// project is gone or no longer wants it.
    fn register_created_library(
        &mut self,
        project_id: ProjectId,
        path: &Path,
        library_id: uuid::Uuid,
        spec: &crate::library::commands::PendingLibrarySpec,
    ) -> bool {
        let is_registered =
            (self.document_state).register_created_library(project_id, path, library_id, spec);
        if !is_registered {
            crate::diagnostics::log_warning(format!(
                "[save] The library {} was created, but project {} no longer asks for it; \
                 it is on disk and not in the open project",
                spec.lib_path.display(),
                path.display()
            ));
            return false;
        }
        tracing::info!(
            target: "signex::library",
            project = %path.display(),
            library = %spec.lib_path.display(),
            library_id = %library_id,
            "materialised pending library"
        );
        true
    }

    /// Tell the person how the write ended (`DocumentState::project_save_ended`)
    /// and, when it left the project clean, commit it.
    fn settle_project_write(
        &mut self,
        project_id: ProjectId,
        path: &Path,
        saved: CommitBytes,
        result: Result<SaveOutcome, String>,
    ) -> Task<Message> {
        if !self.note_project_write_result(path, saved.sequence, result) {
            return Task::none();
        }
        // Later saves compare with what this one wrote.
        self.note_written_baseline(path, &saved);
        let is_clean = (self.document_state).project_save_landed(project_id, path, &saved);
        let refiled = start_due_refiles(self);
        if is_clean {
            self.commit_clean_project_save(path, saved);
            // The file holds what the copy held: the copy goes (#2141).
            return Task::batch([refiled, self.autosave_after_save(path)]);
        }
        if self.document_state.is_document_dirty(path) {
            crate::diagnostics::log_info(format!(
                "[save] {} changed while it was being written; it stays modified",
                path.display()
            ));
        }
        refiled
    }

    /// Record the write's outcome and say it. True when the file was written,
    /// so the caller may go on to decide whether the project is clean.
    fn note_project_write_result(
        &mut self,
        path: &Path,
        sequence: u64,
        result: Result<SaveOutcome, String>,
    ) -> bool {
        note_project_write_result(self, path, sequence, result)
    }

    /// The project's bytes on disk match it: queue the project git commit of
    /// exactly `saved`. The caller refreshes the panels.
    fn commit_clean_project_save(&mut self, path: &Path, saved: CommitBytes) {
        commit_clean_project_save(self, path, saved)
    }
}

/// The loaded project whose file is at `path`.
fn loaded_project_at(app: &Signex, path: &Path) -> Result<ProjectId> {
    (app.document_state.projects.iter())
        .find(|project| project.path == path)
        .map(|project| project.id)
        .with_context(|| format!("no loaded project at {}", path.display()))
}

fn begin_project_save_at(
    app: &mut Signex,
    path: &Path,
    asked_by: Subject,
) -> Result<Task<Message>> {
    let project_id = loaded_project_at(app, path)?;
    begin_project_save(app, project_id, asked_by, false)
}

fn begin_project_save_unchecked(app: &mut Signex, path: &Path) -> Result<Task<Message>> {
    let project_id = loaded_project_at(app, path)?;
    let person = app.window_subject();
    begin_project_save(app, project_id, person, true)
}

fn begin_project_save(
    app: &mut Signex,
    project_id: ProjectId,
    asked_by: Subject,
    is_overwrite: bool,
) -> Result<Task<Message>> {
    let project = app
        .document_state
        .project_by_id(project_id)
        .with_context(|| format!("project {project_id:?} is no longer loaded"))?;
    let path = project.path.clone();
    if !app.document_state.is_document_dirty(&path) {
        return Ok(Task::none());
    }
    // Behind its own running write the route queues it, checked when it runs.
    if !app.document_state.document_saves.is_store_writing(&path) {
        // The write would race a project folder move: it can land in the old
        // folder before the re-key and never reach the new one.
        may_save_start(app, &path, save_order::PROJECT, None)?;
        app.document_state.refuse_project_save(project_id)?;
    }
    let store = match app.store_route(&path, None, asked_by)? {
        SaveRoute::Store(store) => *store,
        SaveRoute::Held(task) => return Ok(task),
    };
    let defaults = app.library.new_library_defaults.clone();
    let plan = (app.document_state).plan_project_write(project_id, defaults)?;
    let check = if is_overwrite {
        DiskCheck::Overwrite
    } else {
        DiskCheck::Compare
    };
    let expect = (app.document_state).save_expectation(check, &path, false);
    Ok(begin_project_store_write(app, store, plan, expect))
}

fn handle_project_file_saved(
    app: &mut Signex,
    done: ProjectSaveDone,
    asked_by: Option<Subject>,
) -> Task<Message> {
    let ProjectSaveDone {
        project_id,
        path,
        sequence,
        bytes,
        libraries,
        result,
    } = done;
    app.document_state.project_write_reported(&path);
    // First, whatever the write's own result: a library the worker
    // created is on disk, so the project must list it and drop it from
    // the pending set, or the next save would fail on "already exists".
    let (mounts, failed) = app.apply_created_libraries(project_id, &path, libraries);
    // An extension whose project data this write changed is told (#3901).
    let landed = matches!(result, Ok(SaveOutcome::Written));
    let told = app.notify_extension_data_saved(project_id, &path, &bytes, landed);
    let saved = CommitBytes {
        bytes: std::sync::Arc::new(bytes),
        sequence,
        asked_by,
    };
    let cleanup = app.settle_project_write(project_id, &path, saved, result);
    if !failed.is_empty() {
        let error = unmaterialised_error(&path, &failed);
        // Save All names this reason for the file it kept unsaved.
        (app.document_state).store_save_failed(path, format!("{error:#}"));
        app.report_save_failure("Failed to save project file", &error);
    }
    app.refresh_panel_ctx();
    Task::batch([mounts, cleanup, told])
}

fn apply_created_libraries(
    app: &mut Signex,
    project_id: ProjectId,
    path: &Path,
    libraries: Vec<LibraryCreated>,
) -> (Task<Message>, Vec<String>) {
    let mut failed = Vec::new();
    let mut to_mount = Vec::new();
    for created in libraries {
        let LibraryCreated {
            library_id,
            spec,
            result,
            lfs_rules_skipped,
        } = created;
        if let Err(error) = result {
            tracing::warn!(
                target: "signex::library",
                project = %path.display(),
                library = %spec.lib_path.display(),
                library_id = %library_id,
                error = %error,
                "pending library not created; keeping entry pending for retry"
            );
            failed.push(format!("{} ({error})", spec.display_name));
            continue;
        }
        if lfs_rules_skipped {
            app.say_lfs_rules_skipped(&spec.display_name);
        }
        if !app.register_created_library(project_id, path, library_id, &spec) {
            continue;
        }
        let request = app
            .library
            .request_mount(&spec.lib_path, MountIntent::Silent);
        if matches!(request, MountRequest::Spawn) {
            to_mount.push(spec.lib_path);
        }
    }
    (spawn_pending_mounts(app, to_mount), failed)
}

fn say_lfs_rules_skipped(app: &Signex, library: &str) {
    let line = app.ui_state.i18n.message_plain(
        signex_i18n::ids::LIBRARY_VCS_LFS_RULES_SKIPPED,
        &[("library", library.into())],
    );
    crate::diagnostics::log_worded_warning(line);
}

fn note_project_write_result(
    app: &mut Signex,
    path: &Path,
    sequence: u64,
    result: Result<SaveOutcome, String>,
) -> bool {
    match (app.document_state).project_save_ended(path, sequence, result) {
        ProjectWriteEnd::Written => {
            crate::diagnostics::log_info(format!("[save] Wrote project {}", path.display()));
            return true;
        }
        ProjectWriteEnd::Superseded => {}
        ProjectWriteEnd::DiskChanged(drift) => {
            app.handle_save_found_disk_drift(path.to_path_buf(), drift);
        }
        ProjectWriteEnd::FailedBeforeNewer(reason) => crate::diagnostics::log_warning(format!(
            "[save] An earlier write of project {} failed after a newer one began: {reason}",
            path.display()
        )),
        ProjectWriteEnd::Failed(reason) => {
            app.report_save_failure("Failed to save project file", &anyhow::anyhow!(reason));
        }
    }
    false
}

fn commit_clean_project_save(app: &mut Signex, path: &Path, saved: CommitBytes) {
    let label = path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    app.commit_bytes_to_project_git(path, &format!("Save {label}"), saved);
}

/// The error for a project written without some of its new libraries.
fn unmaterialised_error(path: &Path, missing: &[String]) -> anyhow::Error {
    anyhow::anyhow!(
        "{} was written without {} new librar{} that could not be created: {}",
        path.display(),
        missing.len(),
        if missing.len() == 1 { "y" } else { "ies" },
        missing.join("; ")
    )
}
