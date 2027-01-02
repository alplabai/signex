//! Writing a project's `.snxprj` (#1202, #859).
//!
//! Every save is planned in `update`, written by one worker job and applied
//! by [`Signex::handle_project_file_saved`]; no filesystem or git work runs
//! in `update`. The core decides what a save does next and what its end
//! leaves (`state/project_save.rs`); this is the app side of both.
//! The job creates the pending libraries first and then writes
//! the project listing them (`persist::project_save`). Every write goes
//! through the document-save ledger, so a later write always wins over an
//! earlier one, and a save asked for while one runs queues one follow-up
//! instead of starting a second writer. No save path renames the file: the
//! name is the file stem, changed only by the Rename flow. The
//! concurrent-writer rule is in
//! `docs/superpowers/specs/2026-10-26-project-tab-shell-design.md` §3.

use std::path::Path;

use anyhow::Result;
use iced::Task;
use signex_commands::admission::Subject;

use super::external_change::say_disk_drift;
use super::project_store_save::begin_project_store_write;
use super::save_step::carry_out;
use crate::app::handlers::autosave_filing::start_refiles;
use crate::app::handlers::dock::project_navigation::folder_moved_away;
use crate::app::state::{
    CommitBytes, DiskCheck, LibraryEnd, LibraryLanding, ProjectEnd, ProjectId, ProjectLanding,
    ProjectLeft, ProjectSaveAnswers, ProjectSaveRequest, ProjectSaveWrite, ProjectWriteEnd,
    SaveStep, StoreAnswers,
};
use crate::app::{Message, Signex};
use crate::library::mount::{MountIntent, MountRequest, spawn_pending_mounts};
use crate::persist::ProjectSaveDone;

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
        begin_project_save_asked(self, project_id, asked_by)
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

    /// Tell the person, in Messages, that the library `library` got no Git
    /// LFS rules because its `.gitattributes` is not a regular file (#3830).
    pub(crate) fn say_lfs_rules_skipped(&self, library: &str) {
        say_lfs_rules_skipped(self, library)
    }
}

fn begin_project_save_unchecked(app: &mut Signex, path: &Path) -> Result<Task<Message>> {
    let project_id = app.document_state.loaded_project_at(path)?;
    let person = app.window_subject();
    begin_project_save(app, project_id, person, DiskCheck::Overwrite)
}

fn begin_project_save_at(
    app: &mut Signex,
    path: &Path,
    asked_by: Subject,
) -> Result<Task<Message>> {
    let project_id = app.document_state.loaded_project_at(path)?;
    begin_project_save_asked(app, project_id, asked_by)
}

fn begin_project_save_asked(
    app: &mut Signex,
    project_id: ProjectId,
    asked_by: Subject,
) -> Result<Task<Message>> {
    begin_project_save(app, project_id, asked_by, DiskCheck::Compare)
}

fn begin_project_save(
    app: &mut Signex,
    project_id: ProjectId,
    asked_by: Subject,
    check: DiskCheck,
) -> Result<Task<Message>> {
    let path = (app.document_state.loaded_project_file(project_id)?).to_path_buf();
    let request = ProjectSaveRequest {
        project_id,
        check,
        asked_by,
    };
    let step = plan_project_save(app, &path, request)?;
    carry_out(app, &path, step, begin_project_store_write)
}

/// The core's next step of `request`, its questions answered: the folder a
/// rename left on the disk, the store, the running binds, the library
/// defaults.
fn plan_project_save(
    app: &mut Signex,
    path: &Path,
    request: ProjectSaveRequest,
) -> Result<SaveStep<ProjectSaveWrite>> {
    let left = folder_moved_away(app, path).cloned();
    let binds = &app.agent.journal_binds_running;
    let answers = ProjectSaveAnswers {
        store: StoreAnswers {
            has_store: app.effect_ports.is_some(),
            is_binding: &|project| binds.contains(&project),
        },
        left,
        defaults: &app.library.new_library_defaults,
    };
    app.document_state.plan_project_save(request, answers)
}

fn handle_project_file_saved(
    app: &mut Signex,
    done: ProjectSaveDone,
    asked_by: Option<Subject>,
) -> Task<Message> {
    let now = app.ui_state.io.clock.now().into();
    let ProjectLanding {
        project_id,
        path,
        libraries,
        saved,
        end,
        unmade,
    } = (app.document_state).land_project_save(done, asked_by, now);
    let mounts = mount_created_libraries(app, &path, libraries);
    // An extension whose project data this write changed is told (#3901).
    let has_landed = matches!(end, ProjectEnd::Written { .. });
    let told = app.notify_extension_data_saved(project_id, &path, &saved.bytes, has_landed);
    let cleanup = say_project_end(app, &path, saved, end);
    if let Some(why) = unmade {
        app.report_save_failure("Failed to save project file", &anyhow::anyhow!(why));
    }
    app.refresh_panel_ctx();
    Task::batch([mounts, cleanup, told])
}

/// Say what became of each library the worker tried to create, and mount the
/// ones the project lists now.
fn mount_created_libraries(
    app: &mut Signex,
    path: &Path,
    libraries: Vec<LibraryLanding>,
) -> Task<Message> {
    let mut to_mount = Vec::new();
    for library in libraries {
        say_library_end(app, path, &library);
        if library.end != LibraryEnd::Listed {
            continue;
        }
        let lib_path = library.spec.lib_path;
        let request = (app.library).request_mount(&lib_path, MountIntent::Silent);
        if matches!(request, MountRequest::Spawn) {
            to_mount.push(lib_path);
        }
    }
    spawn_pending_mounts(app, to_mount)
}

fn say_library_end(app: &Signex, path: &Path, library: &LibraryLanding) {
    let LibraryLanding {
        library_id, spec, ..
    } = library;
    if let LibraryEnd::StaysPending(error) = &library.end {
        tracing::warn!(
            target: "signex::library",
            project = %path.display(),
            library = %spec.lib_path.display(),
            library_id = %library_id,
            error = %error,
            "pending library not created; keeping entry pending for retry"
        );
        return;
    }
    if library.lfs_rules_skipped {
        app.say_lfs_rules_skipped(&spec.display_name);
    }
    if library.end == LibraryEnd::NotAskedFor {
        crate::diagnostics::log_warning(format!(
            "[save] The library {} was created, but project {} no longer asks for it; \
             it is on disk and not in the open project",
            spec.lib_path.display(),
            path.display()
        ));
        return;
    }
    tracing::info!(
        target: "signex::library",
        project = %path.display(),
        library = %spec.lib_path.display(),
        library_id = %library_id,
        "materialised pending library"
    );
}

fn say_lfs_rules_skipped(app: &Signex, library: &str) {
    let line = app.ui_state.i18n.message_plain(
        signex_i18n::ids::LIBRARY_VCS_LFS_RULES_SKIPPED,
        &[("library", library.into())],
    );
    crate::diagnostics::log_worded_warning(line);
}

/// Tell the person how the write ended and, when it left the project clean,
/// commit it.
fn say_project_end(
    app: &mut Signex,
    path: &Path,
    saved: CommitBytes,
    end: ProjectEnd,
) -> Task<Message> {
    let (left, refiles) = match end {
        ProjectEnd::Written { left, refiles } => (left, refiles),
        ProjectEnd::NotWritten(end) => {
            say_project_not_written(app, path, end);
            return Task::none();
        }
    };
    crate::diagnostics::log_info(format!("[save] Wrote project {}", path.display()));
    let refiled = start_refiles(app, refiles);
    match left {
        ProjectLeft::Clean => {
            commit_clean_project_save(app, path, saved);
            // The file holds what the copy held: the copy goes (#2141).
            Task::batch([refiled, app.autosave_after_save(path)])
        }
        ProjectLeft::Unsaved => {
            crate::diagnostics::log_info(format!(
                "[save] {} changed while it was being written; it stays modified",
                path.display()
            ));
            refiled
        }
        ProjectLeft::Neither => refiled,
    }
}

fn say_project_not_written(app: &mut Signex, path: &Path, end: ProjectWriteEnd) {
    match end {
        ProjectWriteEnd::Written | ProjectWriteEnd::Superseded => {}
        ProjectWriteEnd::DiskChanged(drift) => say_disk_drift(app, path.to_path_buf(), drift),
        ProjectWriteEnd::FailedBeforeNewer(reason) => crate::diagnostics::log_warning(format!(
            "[save] An earlier write of project {} failed after a newer one began: {reason}",
            path.display()
        )),
        ProjectWriteEnd::Failed(reason) => {
            app.report_save_failure("Failed to save project file", &anyhow::anyhow!(reason));
        }
    }
}

/// The project's bytes on disk match it: queue the project git commit of
/// exactly `saved`. The caller refreshes the panels.
fn commit_clean_project_save(app: &mut Signex, path: &Path, saved: CommitBytes) {
    let label = path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    app.commit_bytes_to_project_git(path, &format!("Save {label}"), saved);
}
