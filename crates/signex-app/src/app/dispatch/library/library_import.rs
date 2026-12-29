//! Library import (#3113, #3114): start a converter run on a worker, then
//! mount what it wrote. The Import Library dialog calls
//! [`Signex::start_library_import`]; the run is admitted here, and the
//! converter's port, git and the global list write are reached from
//! `crate::library_import`, off the update thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::futures::SinkExt as _;
use signex_i18n::{Translatable, ids};

use super::*;
use crate::app::converter_port::converter_access;
use crate::app::state::ErrorNotice;
use crate::ignore::IgnoreResult as _;
use crate::library::import_dialog::result::{Mounted, RequiredLibrary};
use crate::library::messages::LibraryImportMsg;
use crate::library::mount::{MountIntent, MountRequest, spawn_pending_mounts};
use crate::library::refresh::{RefreshFollowUp, refresh_task};
use crate::library::writes::QUIT_WAIT;
use crate::library_import::run_state::{ImportFinished, ImportRun, MountTarget};
use crate::library_import::{
    ExitKind, ImportError, ImportJob, ImportJobOutcome, MountScope, RunFailure, RunMode,
};

/// Progress messages queued before the oldest is dropped; progress is
/// display only, the result is never dropped.
const PROGRESS_QUEUE: usize = 64;

fn import_message(msg: LibraryImportMsg) -> Message {
    Message::Library(LibraryMessage::Import(msg))
}

/// Record `file` in `global_libraries.toml` on a worker: in the list file
/// `prefs` that `update` resolved, merging spellings by `fold`
/// (`Signex::listed_path_fold`).
fn record_global_task(
    prefs: Option<std::path::PathBuf>,
    file: std::path::PathBuf,
    fold: signex_types::path_key::CaseFold,
) -> Task<Message> {
    Task::perform(
        async move {
            let path = file.clone();
            let result = crate::io_ports::worker::run_job(move || {
                let prefs = prefs.ok_or_else(|| "no user config dir available".to_string())?;
                crate::panels::components_panel::global_prefs::add_path_at(&prefs, path, fold)
                    .map(|_| ())
            })
            .await
            .unwrap_or_else(Err);
            (file, result)
        },
        |(file, result)| import_message(LibraryImportMsg::GlobalRecorded { file, result }),
    )
}

impl Signex {
    /// Start `job`, mounting the result for `scope`. Refused while another
    /// import runs. `ThisProject` with no project open mounts for all
    /// projects instead, and says so.
    pub(crate) fn start_library_import(
        &mut self,
        job: ImportJob,
        scope: MountScope,
    ) -> Task<Message> {
        start_library_import(self, job, scope)
    }

    /// Start `job`, mounting the result at `target` (a project the Import
    /// Library dialog was opened for). Refused as [`Self::start_library_import`].
    pub(crate) fn start_library_import_into(
        &mut self,
        job: ImportJob,
        target: MountTarget,
    ) -> Task<Message> {
        start_library_import_into(self, job, target)
    }

    /// Refuse `job` with a notice while another import runs, or for an
    /// update while the library has unsaved work in the app.
    fn refuse_library_import(&mut self, job: &ImportJob) -> bool {
        refuse_library_import(self, job)
    }

    fn run_library_import(&mut self, job: ImportJob, target: MountTarget) -> Task<Message> {
        run_library_import(self, job, target)
    }

    /// The first unsaved editor or document inside the library folder
    /// `dir`, named for the refusal; an update would overwrite it.
    pub(super) fn unsaved_in_library(&self, dir: &std::path::Path) -> Option<String> {
        unsaved_in_library(self, dir)
    }

    /// Settle where an import is mounted while the active project is known.
    fn mount_target_for(&mut self, scope: MountScope) -> MountTarget {
        mount_target_for(self, scope)
    }

    pub(super) fn handle_library_import(&mut self, msg: LibraryImportMsg) -> Task<Message> {
        handle_library_import(self, msg)
    }

    /// A run ended. The Import Library dialog shows the result of a run it
    /// waits for (a dry run, a failed import, a finished import with its
    /// report); no notice repeats it.
    fn finish_library_import(&mut self, finished: ImportFinished) -> Task<Message> {
        finish_library_import(self, finished)
    }

    /// Quitting: the worker and its converter would outlive the window, so
    /// the run is told to stop. Its converter and what that started are
    /// killed at the next poll, which
    /// [`Self::wait_for_library_import_then`] waits for.
    pub(crate) fn stop_library_import_at_quit(&mut self) {
        stop_library_import_at_quit(self)
    }

    /// Quit path, after [`Self::stop_library_import_at_quit`]: wait for the
    /// stopped run's worker, then run `next`. A cancelled update puts its
    /// library back to the last import on that worker; the process exiting
    /// first would leave the library half written. The wait gives up after
    /// `QUIT_WAIT` only while the worker has not reached its restore or
    /// commit; one that has is waited for to the end.
    pub(crate) fn wait_for_library_import_then(&mut self, next: Task<Message>) -> Task<Message> {
        wait_for_library_import_then(self, next)
    }

    fn report_library_import_failure(&mut self, failure: &RunFailure) {
        report_library_import_failure(self, failure)
    }

    /// Record and mount a written library; refresh it when it is already
    /// mounted (a re-import). A preview mounts nothing (`None`). A library
    /// whose id another open library has is neither recorded nor mounted;
    /// the notice saying so is left to the dialog when it shows the result
    /// (`shown`).
    fn mount_imported_library(
        &mut self,
        outcome: &ImportJobOutcome,
        finished: &ImportFinished,
        shown: bool,
    ) -> (Task<Message>, Option<Mounted>) {
        mount_imported_library(self, outcome, finished, shown)
    }

    /// Each of `library_ids` with the name of the open library that has
    /// it, if one does.
    fn required_libraries(&self, library_ids: &[uuid::Uuid]) -> Vec<RequiredLibrary> {
        required_libraries(self, library_ids)
    }

    /// Another open library with `library_id`; a re-import of the same
    /// file is no clash.
    fn library_id_clash(
        &self,
        file: &std::path::Path,
        library_id: Option<uuid::Uuid>,
    ) -> Option<std::path::PathBuf> {
        library_id_clash(self, file, library_id)
    }

    /// Put `file` on the project's library list (once), so the next save
    /// records it in the `.snxprj`. The project's name, or `None` when the
    /// library has no readable id or the project closed meanwhile. The
    /// project file's lease hook is asked first (#3076): a held project is
    /// left as it is and Messages says why.
    fn add_imported_library_to_project(
        &mut self,
        project: &std::path::Path,
        file: &std::path::Path,
        library_id: Option<uuid::Uuid>,
    ) -> Option<String> {
        let Some(library_id) = library_id else {
            log::warn!("Library import: {} has no readable id", file.display());
            return None;
        };
        if self
            .refuse_if_leased(project, crate::extension::EditKind::Edit)
            .is_some()
        {
            return None;
        }
        let Some(loaded) = self
            .document_state
            .projects
            .iter_mut()
            .find(|p| p.path == project)
        else {
            log::warn!(
                "Library import: project {} closed before the import finished",
                project.display()
            );
            return None;
        };
        let name = loaded.data.name.clone();
        if loaded
            .data
            .libraries
            .iter()
            .any(|entry| entry.library_id == Some(library_id))
        {
            return Some(name);
        }
        let fold = loaded.case_fold;
        crate::library::commands::register_library_entry(&mut loaded.data, file, library_id, fold);
        let project_path = loaded.path.clone();
        self.document_state.mark_document_dirty(&project_path);
        Some(name)
    }

    /// Log a written library; a partial import raises a notice unless the
    /// dialog shows its result (`shown`).
    fn log_import_result(
        &mut self,
        outcome: &ImportJobOutcome,
        file: &std::path::Path,
        shown: bool,
    ) {
        log_import_result(self, outcome, file, shown)
    }

    /// The libraries an imported library's manifest `requires` (contract
    /// §6, step 4), by library id. One already open needs nothing; one that
    /// is not is noted here, named in the dialog's result card, and listed
    /// in Messages once the mount settles (`library::requires`). Finding a
    /// library that is not open by its id is not done: nothing records the
    /// ids of libraries that are not mounted.
    pub(crate) fn mount_required_libraries(&mut self, library_ids: &[uuid::Uuid]) -> Task<Message> {
        mount_required_libraries(self, library_ids)
    }
}

fn start_library_import(app: &mut Signex, job: ImportJob, scope: MountScope) -> Task<Message> {
    if app.refuse_library_import(&job) {
        return Task::none();
    }
    let target = app.mount_target_for(scope);
    app.run_library_import(job, target)
}

fn start_library_import_into(
    app: &mut Signex,
    job: ImportJob,
    target: MountTarget,
) -> Task<Message> {
    if app.refuse_library_import(&job) {
        return Task::none();
    }
    app.run_library_import(job, target)
}

fn refuse_library_import(app: &mut Signex, job: &ImportJob) -> bool {
    if let Some(running) = &app.library.import.running {
        app.document_view.error_notice = Some(ErrorNotice::new(
            ids::LIBRARY_IMPORT_FAILED_TITLE,
            Translatable::new(ids::LIBRARY_IMPORT_RUNNING)
                .arg("path", running.output.display().to_string()),
        ));
        return true;
    }
    if job.request.mode == RunMode::Update
        && let Some(what) = app.unsaved_in_library(&job.request.output)
    {
        app.document_view.error_notice = Some(ErrorNotice::new(
            ids::LIBRARY_IMPORT_FAILED_TITLE,
            ImportError::UnsavedInApp { what }.to_translatable(),
        ));
        return true;
    }
    false
}

fn run_library_import(app: &mut Signex, job: ImportJob, target: MountTarget) -> Task<Message> {
    // The import lists its library on the project: a held project file
    // is asked before anything is written (#3076).
    if let MountTarget::Project(project) = &target
        && app
            .refuse_if_leased(project, crate::extension::EditKind::Edit)
            .is_some()
    {
        return Task::none();
    }
    // The converter writes the output folder itself, so it is admitted as a
    // library write before it starts. A refusal is said there.
    let Ok(permit) = app.permit_library_write(&job.request.output) else {
        return Task::none();
    };
    app.library.import.claim = permit.claim;
    let cancel = Arc::new(AtomicBool::new(false));
    app.library.import.running = Some(ImportRun {
        output: job.request.output.clone(),
        mode: job.request.mode,
        target: target.clone(),
        cancel: cancel.clone(),
        stage: job.stage.clone(),
        progress: None,
    });
    let converter = (job.converter_folder()).map(|folder| converter_access(app, &folder));
    log::info!(
        "Library import: {} into {}",
        job.converter,
        job.request.output.display()
    );
    let stream = iced::stream::channel(PROGRESS_QUEUE, async move |mut out| {
        let mut progress = out.clone();
        let failed_target = target.clone();
        let worker = crate::io_ports::worker::run_job(move || {
            let result = job.run(converter, &cancel, &mut |event| {
                progress
                    .try_send(import_message(LibraryImportMsg::ProgressReported(
                        event.clone(),
                    )))
                    .ignore("progress is display only; a full queue skips an update");
            });
            ImportFinished { result, target }
        });
        let finished = worker.await.unwrap_or_else(|e| ImportFinished {
            result: Err(RunFailure::new(
                crate::library_import::ImportError::WaitFailed {
                    detail: e.to_string(),
                },
            )),
            target: failed_target,
        });
        out.send(import_message(LibraryImportMsg::Finished(Box::new(
            finished,
        ))))
        .await
        .ignore("the runtime stopped listening; nothing is left to tell");
    });
    Task::run(stream, |message| message)
}

fn unsaved_in_library(app: &Signex, dir: &std::path::Path) -> Option<String> {
    use crate::app::state::scope::{CaseFold, path_is_under};
    let fold = CaseFold::host_default();
    if let Some(editor) = app
        .library
        .dirty_editors_matching(&app.document_state.row_drafts, |root| {
            path_is_under(root, dir, fold)
        })
        .first()
    {
        return Some(crate::library::state::editor_label(
            &app.document_state.row_drafts,
            editor,
        ));
    }
    app.unsaved_documents(dir, fold)
        .first()
        .map(|p| p.display().to_string())
}

fn mount_target_for(app: &mut Signex, scope: MountScope) -> MountTarget {
    match scope {
        MountScope::AllProjects => MountTarget::Global,
        MountScope::ThisProject => {
            let project = app
                .document_state
                .active_project
                .and_then(|id| app.document_state.project_by_id(id))
                .map(|p| p.path.clone());
            project.map_or_else(
                || {
                    crate::diagnostics::log_warning(
                        Translatable::new(ids::LIBRARY_IMPORT_NO_PROJECT).render_en_us(),
                    );
                    MountTarget::Global
                },
                MountTarget::Project,
            )
        }
    }
}

fn handle_library_import(app: &mut Signex, msg: LibraryImportMsg) -> Task<Message> {
    match msg {
        LibraryImportMsg::ProgressReported(event) => {
            let previous = app
                .library
                .import
                .running
                .as_mut()
                .map(|run| run.progress.replace(event.clone()));
            if let Some(previous) = previous {
                app.import_dialog_progress(previous.as_ref(), &event);
            }
            Task::none()
        }
        LibraryImportMsg::Dialog(msg) => app.handle_import_dialog(msg),
        LibraryImportMsg::CancelRequested => {
            if let Some(run) = &app.library.import.running {
                run.cancel.store(true, Ordering::Relaxed);
                log::info!("Library import: cancelling {}", run.output.display());
            }
            Task::none()
        }
        LibraryImportMsg::Finished(finished) => app.finish_library_import(*finished),
        LibraryImportMsg::GlobalRecorded { file, result } => {
            match result {
                Ok(()) => {
                    let fold = app.listed_path_fold(&file);
                    crate::panels::components_panel::global_prefs::merge_path(
                        &mut app.library.global_libraries,
                        file,
                        fold,
                    );
                }
                Err(reason) => {
                    app.report_global_libraries_save_failure("record the imported library", &reason)
                }
            }
            Task::none()
        }
    }
}

fn finish_library_import(app: &mut Signex, mut finished: ImportFinished) -> Task<Message> {
    let run = app.library.import.running.take();
    app.library.import.claim = None;
    let mode = run.as_ref().map(|run| run.mode);
    let preview = mode.is_some_and(RunMode::is_preview);
    // A staged preview that ended after a stop was asked for (quitting,
    // Back, Close) is nobody's to keep: it is removed, never shown.
    let stopped = run
        .as_ref()
        .is_some_and(|run| run.cancel.load(Ordering::Relaxed));
    let unwanted = match &mut finished.result {
        Ok(outcome) if stopped => outcome.staged.take(),
        _ => None,
    };
    let shown = app.import_dialog_run_finished(&finished, mode);
    // A preview the dialog stopped waiting for (Back, Close) leaves its
    // folder; a failed one was removed by the engine already.
    let leftover = match (&run, shown, &mut finished.result) {
        (Some(run), false, _) if run.mode == RunMode::Preview => {
            super::import_dialog::remove_preview_dir(run.output.clone())
        }
        (_, false, Ok(outcome)) => outcome.staged.take().map_or_else(Task::none, |staged| {
            super::import_dialog::discard_staged(*staged)
        }),
        _ => Task::none(),
    };
    let unwanted = unwanted.map_or_else(Task::none, |staged| {
        super::import_dialog::discard_staged(*staged)
    });
    let parts = app.read_preview_parts();
    let task = match &finished.result {
        Err(failure) if *failure.error == ImportError::Cancelled => {
            log::info!("Library import: cancelled");
            if !shown && !preview {
                app.report_library_import_failure(failure);
            }
            Task::none()
        }
        Err(failure) if shown || preview => {
            crate::diagnostics::log_error(
                "Library import",
                &anyhow::anyhow!("{}\n{}", failure.error, failure.stderr_tail.trim()),
            );
            Task::none()
        }
        Err(failure) => {
            app.report_library_import_failure(failure);
            Task::none()
        }
        Ok(outcome) => {
            let (task, mounted) = app.mount_imported_library(outcome, &finished, shown);
            if shown && let Some(mounted) = mounted {
                let required = app.required_libraries(&outcome.requires);
                app.import_dialog_mounted(mounted, required);
            }
            task
        }
    };
    app.library.import.last = Some(Box::new(finished));
    Task::batch([task, leftover, unwanted, parts])
}

fn stop_library_import_at_quit(app: &mut Signex) {
    if let Some(run) = &app.library.import.running {
        log::info!("Library import: stopped by quit ({})", run.output.display());
        run.cancel.store(true, Ordering::Relaxed);
    }
}

fn wait_for_library_import_then(app: &mut Signex, next: Task<Message>) -> Task<Message> {
    let Some(run) = &app.library.import.running else {
        return next;
    };
    let stage = run.stage.clone();
    Task::perform(
        async move {
            // A panicked wait is logged as a worker failure and counts as
            // done, so quit goes on.
            crate::app::worker_join::wait_finished(
                "Quit: library import wait",
                // ast-grep-ignore: no-raw-blocking-spawn (wait_at_quit reads the clock itself; census edit rule)
                tokio::task::spawn_blocking(move || stage.wait_at_quit(QUIT_WAIT))
                    .await
                    .map_err(|error| error.to_string()),
            )
        },
        |done| {
            if !done {
                crate::diagnostics::log_warning(format!(
                    "Quit: the library import had not stopped after {} s; exiting anyway.",
                    QUIT_WAIT.as_secs()
                ));
            }
            Message::noop()
        },
    )
    .chain(next)
}

fn report_library_import_failure(app: &mut Signex, failure: &RunFailure) {
    let error = failure.error.to_translatable();
    let detail = match &failure.restored {
        None => error,
        Some(Ok(())) => Translatable::new(ids::LIBRARY_IMPORT_UPDATE_RESTORED).arg("error", error),
        Some(Err(reason)) => Translatable::new(ids::LIBRARY_IMPORT_UPDATE_NOT_RESTORED)
            .arg("error", error)
            .arg("reason", reason.as_str()),
    };
    crate::diagnostics::log_error(
        "Library import",
        &anyhow::anyhow!("{}\n{}", failure.error, failure.stderr_tail.trim()),
    );
    app.document_view.error_notice =
        Some(ErrorNotice::new(ids::LIBRARY_IMPORT_FAILED_TITLE, detail));
}

fn mount_imported_library(
    app: &mut Signex,
    outcome: &ImportJobOutcome,
    finished: &ImportFinished,
    shown: bool,
) -> (Task<Message>, Option<Mounted>) {
    let Some(file) = outcome.library_file.clone() else {
        return (Task::none(), None);
    };
    if let Some(other) = app.library_id_clash(&file, outcome.library_id) {
        let detail = Translatable::new(ids::LIBRARY_IMPORT_ID_CLASH)
            .arg("path", file.display().to_string())
            .arg("other", other.display().to_string());
        // Whole: the outcome follows two full paths (#3491).
        crate::diagnostics::log_worded_warning(detail.render_en_us());
        if !shown {
            app.document_view.error_notice =
                Some(ErrorNotice::new(ids::LIBRARY_IMPORT_FAILED_TITLE, detail));
        }
        return (Task::none(), Some(Mounted::Clash(other)));
    }
    let mut tasks = vec![app.mount_required_libraries(&outcome.requires)];
    let mounted = match &finished.target {
        MountTarget::Global => {
            tasks.push(record_global_task(
                crate::panels::components_panel::global_prefs::prefs_path(),
                file.clone(),
                app.listed_path_fold(&file),
            ));
            Mounted::AllProjects
        }
        MountTarget::Project(project) => app
            .add_imported_library_to_project(project, &file, outcome.library_id)
            .map_or(Mounted::Unrecorded, Mounted::Project),
    };
    app.log_import_result(outcome, &file, shown);
    tasks.push(
        match app.library.request_mount(&file, MountIntent::Silent) {
            MountRequest::Spawn => spawn_pending_mounts(vec![file]),
            MountRequest::AlreadyMounted => {
                refresh_task(&mut app.library, &file, RefreshFollowUp::Nothing)
            }
            MountRequest::InFlight => Task::none(),
        },
    );
    app.refresh_panel_ctx();
    (Task::batch(tasks), Some(mounted))
}

fn required_libraries(app: &Signex, library_ids: &[uuid::Uuid]) -> Vec<RequiredLibrary> {
    library_ids
        .iter()
        .map(|&id| RequiredLibrary {
            id,
            open_as: app
                .library
                .open_libraries
                .iter()
                .find(|lib| lib.library_id == id)
                .map(|lib| lib.display_name.clone()),
        })
        .collect()
}

fn library_id_clash(
    app: &Signex,
    file: &std::path::Path,
    library_id: Option<uuid::Uuid>,
) -> Option<std::path::PathBuf> {
    let id = library_id?;
    app.library
        .open_libraries
        .iter()
        .find(|lib| lib.library_id == id && lib.root != file)
        .map(|lib| lib.root.clone())
}

fn log_import_result(
    app: &mut Signex,
    outcome: &ImportJobOutcome,
    file: &std::path::Path,
    shown: bool,
) {
    let summary = &outcome.run.summary;
    let name = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let done = Translatable::new(ids::LIBRARY_IMPORT_DONE)
        .arg("name", name)
        .arg("path", file.display().to_string())
        .arg("parts", summary.counts.parts)
        .arg("skipped", summary.counts.skipped);
    crate::diagnostics::log_info(done.render_en_us());
    for (message, count) in &summary.warnings {
        crate::diagnostics::log_warning(format!("Library import: {message} (×{count})"));
    }
    if outcome.local_commits > 0 {
        crate::diagnostics::log_warning(
            Translatable::new(ids::LIBRARY_IMPORT_LOCAL_COMMITS)
                .arg("count", outcome.local_commits)
                .render_en_us(),
        );
    }
    if outcome.run.exit == ExitKind::Partial && !shown {
        app.document_view.error_notice =
            Some(ErrorNotice::new(ids::LIBRARY_IMPORT_DONE_TITLE, done));
    }
}

fn mount_required_libraries(app: &mut Signex, library_ids: &[uuid::Uuid]) -> Task<Message> {
    for id in library_ids {
        if !app
            .library
            .open_libraries
            .iter()
            .any(|lib| lib.library_id == *id)
        {
            log::info!("Library import: required library {id} is not open");
        }
    }
    Task::none()
}

#[cfg(test)]
#[path = "library_import_tests.rs"]
mod tests;
