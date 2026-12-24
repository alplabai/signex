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
use super::store_write::SaveExpect;

use crate::app::state::{CommitBytes, ProjectId};
use crate::app::{Message, ProjectMsg, Signex};
use crate::library::mount::{MountIntent, MountRequest, spawn_pending_mounts};
use crate::persist::{
    DocumentSaveJob, LibraryCreated, ProjectSaveDone, ProjectWritePlan, SaveOutcome,
    run_project_write,
};

/// The follow-up ledger's per-editor stamp; a project has one writer.
const PROJECT_FOLLOW_UP: u64 = 0;

impl Signex {
    /// Save the project's `.snxprj` off the UI thread. A clean project is
    /// not rewritten. While a write of the file runs, one follow-up save is
    /// queued for when it completes and no task is returned.
    pub(crate) fn begin_project_save(&mut self, project_id: ProjectId) -> Result<Task<Message>> {
        begin_person_project_save(self, project_id)
    }

    /// [`Self::begin_project_save`] of the project file at `path`, asked by
    /// `asked_by`.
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

    /// An off-thread `.snxprj` write finished: apply what the worker did,
    /// then start the follow-up save that was asked for meanwhile.
    pub(crate) fn handle_project_file_saved(&mut self, done: ProjectSaveDone) -> Task<Message> {
        handle_project_file_saved(self, done, None)
    }

    /// [`Self::handle_project_file_saved`] of a save `asked_by` asked: its
    /// commit goes as that subject.
    pub(crate) fn handle_project_file_saved_by(
        &mut self,
        done: ProjectSaveDone,
        asked_by: Option<Subject>,
    ) -> Task<Message> {
        handle_project_file_saved(self, done, asked_by)
    }

    fn apply_project_save_done(
        &mut self,
        done: ProjectSaveDone,
        asked_by: Option<Subject>,
    ) -> Task<Message> {
        apply_project_save_done(self, done, asked_by)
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
        let registered = self
            .document_state
            .project_by_id_mut(project_id)
            .filter(|loaded| loaded.path == path)
            .and_then(|loaded| {
                loaded.pending_libraries.remove(&library_id)?;
                crate::library::commands::register_library_entry(
                    &mut loaded.data,
                    &spec.lib_path,
                    library_id,
                    loaded.case_fold,
                );
                Some(())
            });
        if registered.is_none() {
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

    /// Decide what the write's result means for the project: failures reach
    /// the Messages panel, and the dirty marker clears only for the newest
    /// write begun, of the same loaded project, whose bytes are exactly what
    /// the project encodes to now (design doc §3).
    fn settle_project_write(
        &mut self,
        project_id: ProjectId,
        path: &Path,

        saved: CommitBytes,
        result: Result<SaveOutcome, String>,
    ) -> Task<Message> {
        let sequence = saved.sequence;
        if !self.note_project_write_result(path, sequence, result) {
            return Task::none();
        }
        // Later saves compare with what this one wrote.
        self.note_written_baseline(path, &saved);
        // The file holds these library symbol bodies now (#2212).
        self.note_project_bodies_written(project_id, path, &saved.bytes);
        let newest = self
            .document_state
            .document_saves
            .is_newest_begun(path, sequence);
        let unchanged = newest
            && self
                .document_state
                .project_by_id(project_id)
                .is_some_and(|project| {
                    project.path == path
                        && project.pending_libraries.is_empty()
                        && signex_types::project::encode_project(&project.data)
                            .is_ok_and(|now| now == *saved.bytes)
                });
        if unchanged {
            self.finish_clean_project_save(path, saved);
            // The file holds what the copy held: the copy goes (#2141).
            return self.autosave_after_save(path);
        }
        // The file now holds `saved`: undoing back to it is clean unless a
        // non-history edit is pending.
        self.document_state
            .note_project_bytes_on_disk(path, saved.bytes.to_vec(), newest);
        if self.document_state.is_document_dirty(path) {
            crate::diagnostics::log_info(format!(
                "[save] {} changed while it was being written; it stays modified",
                path.display()
            ));
        }
        Task::none()
    }

    /// Record the write's outcome. True when the file was written, so the
    /// caller may go on to decide whether the project is clean.
    fn note_project_write_result(
        &mut self,
        path: &Path,
        sequence: u64,
        result: Result<SaveOutcome, String>,
    ) -> bool {
        note_project_write_result(self, path, sequence, result)
    }

    /// Run the save asked for while the write of `path` was running, if the
    /// project is still loaded there and still unsaved.
    pub(crate) fn start_project_follow_up(
        &mut self,
        project_id: ProjectId,
        path: &Path,
    ) -> Task<Message> {
        start_project_follow_up(self, project_id, path)
    }

    /// The project's bytes on disk match it: clear the marker and queue the
    /// project git commit of exactly `saved`. The caller refreshes the panels.
    fn finish_clean_project_save(&mut self, path: &Path, saved: crate::app::state::CommitBytes) {
        finish_clean_project_save(self, path, saved)
    }
}

/// The loaded project whose file is at `path`.
fn loaded_project_at(app: &Signex, path: &Path) -> Result<ProjectId> {
    (app.document_state.projects.iter())
        .find(|project| project.path == path)
        .map(|project| project.id)
        .with_context(|| format!("no loaded project at {}", path.display()))
}

fn begin_person_project_save(app: &mut Signex, project_id: ProjectId) -> Result<Task<Message>> {
    let person = app.window_subject();
    begin_project_save(app, project_id, person, false)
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
    let saves = &mut app.document_state.document_saves;
    if app.effect_ports.is_none() && saves.is_saving(&path) {
        saves.queue_follow_up(path.clone(), PROJECT_FOLLOW_UP);
        crate::diagnostics::log_info(format!(
            "[save] {} is still being written; it saves again when that write finishes",
            path.display()
        ));
        return Ok(Task::none());
    }
    // Behind its own running write the route queues it, checked when it runs.
    if !saves.is_store_writing(&path) {
        refuse_project_write(app, project_id)?;
    }
    let store = match app.store_route(&path, None, asked_by)? {
        SaveRoute::Sink => None,
        SaveRoute::Store(store) => Some(*store),
        SaveRoute::Held(task) => return Ok(task),
    };
    let plan = plan_project_write(app, project_id)?;
    let Some(store) = store else {
        return Ok(begin_project_sink_write(app, plan));
    };
    let seen = (app.document_state.document_saves)
        .seen_version(&path)
        .filter(|_| is_overwrite);
    let expect = seen.map_or(SaveExpect::Recorded, SaveExpect::Seen);
    Ok(begin_project_store_write(app, store, plan, expect))
}

/// Write `plan` through the sink: only a shell without ports.
fn begin_project_sink_write(app: &mut Signex, plan: ProjectWritePlan) -> Task<Message> {
    let (project_id, path) = (plan.project_id, plan.path.clone());
    let job = app
        .document_state
        .document_saves
        .begin(path.clone(), Vec::new());
    let sequence = job.sequence();
    let write = move || run_project_write(plan, job, DocumentSaveJob::run);
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(write)
                .await
                .unwrap_or_else(|join_error| ProjectSaveDone {
                    project_id,
                    path,
                    sequence,
                    bytes: Vec::new(),
                    libraries: Vec::new(),
                    result: Err(format!("the save task failed: {join_error}")),
                })
        },
        |done| Message::Project(ProjectMsg::FileSaved(Box::new(done))),
    )
}

/// Refuse a save the project may not have now; a refused save writes and
/// creates nothing.
fn refuse_project_write(app: &mut Signex, project_id: ProjectId) -> Result<()> {
    // The write would race a project folder move: it can land in the old
    // folder before the re-key and never reach the new one.
    let project_path = app
        .document_state
        .project_by_id(project_id)
        .map(|project| project.path.clone())
        .with_context(|| format!("project {project_id:?} is no longer loaded"))?;
    app.refuse_while_project_moves(&project_path, "save")?;
    app.refuse_while_path_op(&project_path, "saved")?;
    app.refuse_project_while_delete_pending(project_id, "saved")?;
    app.refuse_during_branch_switch(&project_path)?;
    // A branch switch rewrote the file but the project could not reopen
    // from it (#3076): this content is the old branch's, so it is not
    // written over the new file.
    if (app.document_state.projects_behind_disk).contains(&project_id) {
        anyhow::bail!(
            "{} changed on disk with the branch switch and the project kept its \
                 earlier content; close and reopen the project to read it before saving",
            project_path.display()
        );
    }
    // A project read from a newer minor is read-only: refuse before any
    // pending library is created, so a refused save writes nothing.
    if let Some(refusal) = app.read_only_project_save(project_id) {
        return Err(anyhow::Error::new(refusal));
    }
    let project = app
        .document_state
        .project_by_id(project_id)
        .with_context(|| format!("project {project_id:?} vanished before write"))?;
    for spec in project.pending_libraries.values() {
        app.refuse_while_path_op(&spec.lib_path, "created")?;
    }
    Ok(())
}

/// Everything a project write needs from the model, taken before the
/// worker starts. Also ends the Project tab's typing run, so what is typed
/// after a save is its own undo step.
fn plan_project_write(app: &mut Signex, project_id: ProjectId) -> Result<ProjectWritePlan> {
    if let Some(history) = app.document_state.general_history.get_mut(&project_id) {
        history.close_run();
    }
    let project = app
        .document_state
        .project_by_id(project_id)
        .with_context(|| format!("project {project_id:?} vanished before write"))?;
    let mut pending: Vec<_> = project
        .pending_libraries
        .iter()
        .map(|(id, spec)| (*id, spec.clone()))
        .collect();
    // A stable order, so the entries land in the file the same way on
    // every save.
    pending.sort_by(|a, b| a.1.lib_path.cmp(&b.1.lib_path));
    Ok(ProjectWritePlan {
        project_id,
        path: project.path.clone(),
        snapshot: project.data.clone(),
        fold: project.case_fold,
        pending,
        defaults: app.library.new_library_defaults.clone(),
    })
}

fn handle_project_file_saved(
    app: &mut Signex,
    done: ProjectSaveDone,
    asked_by: Option<Subject>,
) -> Task<Message> {
    let (project_id, path) = (done.project_id, done.path.clone());
    let mounts = app.apply_project_save_done(done, asked_by);
    let follow_up = app.start_project_follow_up(project_id, &path);
    Task::batch([mounts, follow_up])
}

fn apply_project_save_done(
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
    app.document_state.document_saves.finish(&path);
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
        app.document_state
            .document_saves
            .record_failure(path, format!("{error:#}"));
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
    (spawn_pending_mounts(to_mount), failed)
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
    let newest = app
        .document_state
        .document_saves
        .is_newest_begun(path, sequence);
    match result {
        Ok(SaveOutcome::Written) => {}
        // Defensive: one writer per file, so no newer write can have
        // landed first. If one ever did, its completion decides.
        Ok(SaveOutcome::Superseded) => return false,

        // The state this write carried never reached the file.
        Ok(SaveOutcome::DiskChanged(drift)) => {
            app.document_state.forget_project_saved_state(path);
            app.handle_save_found_disk_drift(path.to_path_buf(), drift);
            return false;
        }
        // Defensive, same reason: only the newest write's failure counts.
        Err(reason) if !newest => {
            crate::diagnostics::log_warning(format!(
                "[save] An earlier write of project {} failed after a newer one began: {reason}",
                path.display()
            ));
            return false;
        }
        Err(reason) => {
            // The state this write carried never reached the file.
            app.document_state.forget_project_saved_state(path);
            app.document_state
                .document_saves
                .record_failure(path.to_path_buf(), reason.clone());
            app.report_save_failure("Failed to save project file", &anyhow::anyhow!(reason));
            return false;
        }
    }
    // The file on disk changed behind every engine (#1401).
    app.document_state.note_documents_changed();
    app.document_state.document_saves.clear_failure(path);
    crate::diagnostics::log_info(format!("[save] Wrote project {}", path.display()));
    true
}

fn start_project_follow_up(app: &mut Signex, project_id: ProjectId, path: &Path) -> Task<Message> {
    if app.document_state.document_saves.is_saving(path) {
        return Task::none();
    }
    let asked = app.document_state.document_saves.take_follow_ups(path);
    let still_loaded = app
        .document_state
        .project_by_id(project_id)
        .is_some_and(|project| project.path == path);
    if asked.is_empty() || !still_loaded {
        return Task::none();
    }
    match app.begin_project_save(project_id) {
        Ok(task) => task,
        Err(error) => {
            app.report_save_failure("Failed to save project file", &error);
            Task::none()
        }
    }
}

fn finish_clean_project_save(app: &mut Signex, path: &Path, saved: crate::app::state::CommitBytes) {
    app.document_state.mark_document_clean(path);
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
