//! What a schematic Save As does to the project that listed the sheet (#1824).
//!
//! Save As moves the tab and engine to the new file and leaves the old file
//! on disk untouched. Without this step the project would keep listing the
//! old file, so reopening it would show the unedited sheet and the edit would
//! live in a file the project does not know about.
//!
//! The rule mirrors Rename (`dock/project_navigation/rename_apply.rs`):
//!
//! - A target in the same folder as the old file takes its place in the page
//!   list and as `schematic_root`. The saved `.snxprj` is patched on a worker
//!   (re-read, one entry changed, written atomically), so other unsaved
//!   project edits held in memory are never written and Discard All still
//!   reverts them. The project file is registered in `pending_path_ops` for
//!   the job, so a project save or rename cannot interleave.
//! - Parent sheets that reference the sheet are re-pointed on disk by the same
//!   job (#1849): each saved parent is re-read and only its child-sheet
//!   filename changes, so a parent's other unsaved edits are never written and
//!   Discard All leaves project and parents naming the same file. Open parents
//!   follow through the engine; one with no other unsaved edits stays clean.
//!   When the project file could not take the new name the parents are not
//!   written: the open ones re-point in memory (dirty) and the project is saved
//!   with them; Messages names what is left.
//! - A target in another folder is not re-pointed: child-sheet filenames are
//!   relative to the sheet's own folder and are not rebased, so the entry
//!   would not resolve on reopen. Messages says the copy is not part of the
//!   project. The same goes for a target outside the project folder.
//! - The old file is never touched.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;

use super::super::super::*;
use super::save::file_label;
use crate::app::contracts::SaveAsProjectPatched;

use super::save_as_retarget::SaveAsRetarget;
use crate::app::project_entry_disk::EntryPatch;
use crate::app::state::{ProjectId, SaveAsListing};
use crate::extension::EditKind;

impl Signex {
    /// The schematic `from` was saved as `to`. `owner` is the project that
    /// held `from` before the move. Returns the job that patches the saved
    /// project file.
    pub(super) fn follow_save_as_in_project(
        &mut self,
        owner: Option<ProjectId>,
        from: &Path,
        to: &Path,
        asked_by: Subject,
    ) -> Task<Message> {
        let Some(project_id) = owner else {
            return Task::none();
        };
        let Some(idx) = self
            .document_state
            .projects
            .iter()
            .position(|p| p.id == project_id)
        else {
            return Task::none();
        };
        let project_file = self.document_state.projects[idx].path.clone();
        match self.save_as_listing(idx, from, to) {
            SaveAsListing::Outside => {
                crate::diagnostics::log_warning(format!(
                    "[save-as] {} is not in the folder of {}, so the project was not \
                     re-pointed: it is a copy that is not part of the project, which still \
                     lists {}",
                    file_label(to),
                    file_label(from),
                    file_label(from)
                ));
                return Task::none();
            }
            SaveAsListing::AlreadyListed => {
                crate::diagnostics::log_warning(format!(
                    "[save-as] The project already lists {}, so it was not re-pointed from {}",
                    file_label(to),
                    file_label(from)
                ));
                return Task::none();
            }
            SaveAsListing::NotListed => {
                self.repoint_parents_of_save_as(idx, from, to);
                return Task::none();
            }
            SaveAsListing::Held => {
                // The lease's own line goes to Messages, once per document.
                drop(self.refuse_if_project_leased(project_id, EditKind::Edit));
                crate::diagnostics::log_warning(format!(
                    "[save-as] The project file is held, so the project was not re-pointed: \
                     {} is a copy that is not part of the project, which still lists {}",
                    file_label(to),
                    file_label(from)
                ));
                return Task::none();
            }
            SaveAsListing::Lists => {}
        }
        let leaf = file_label(to);
        let mut plan = self.plan_reference_rewrites(idx, from, &leaf);
        self.drop_held_parents(&mut plan);
        SaveAsRetarget {
            project_id,
            project_file,
            from: from.to_path_buf(),
            to: to.to_path_buf(),
            plan,
            asked_by,
        }
        .begin(self)
    }

    /// What a Save As of `from` to `to` does to the project at `idx` that
    /// holds `from`: the one decision both the copies of its pictures
    /// ([`Self::project_dir_after_save_as`]) and the re-point of the project
    /// ([`Self::follow_save_as_in_project`]) read (#3275).
    fn save_as_listing(&self, idx: usize, from: &Path, to: &Path) -> SaveAsListing {
        save_as_listing(self, idx, from, to)
    }

    /// The folder of the project that lists `to` once a Save As of `from`
    /// to `to` landed, while it still lists only `from` (#3275), by
    /// [`Self::save_as_listing`]. `None` when the Save As does not re-point
    /// the project. Asked when the copies start and again when the write
    /// lands; a project held in between is owed the pictures again there.
    pub(crate) fn project_dir_after_save_as(&self, from: &Path, to: &Path) -> Option<PathBuf> {
        project_dir_after_save_as(self, from, to)
    }

    /// Re-point the open parents' references and say what was left behind.
    fn repoint_parents_of_save_as(&mut self, idx: usize, from: &Path, to: &Path) {
        repoint_parents_of_save_as(self, idx, from, to)
    }

    /// The patch of the saved project file finished. The in-memory entries
    /// follow; the project is marked dirty only when the file on disk could
    /// not be updated, so edits the user did not save stay unsaved.
    pub(crate) fn handle_save_as_project_patched(&mut self, done: SaveAsProjectPatched) {
        handle_save_as_project_patched(self, done)
    }

    /// The project file did not take the new name, so the parents' saved
    /// references stay on the old file: the open ones follow in memory (dirty)
    /// and are saved with the project.
    pub(super) fn repoint_parents_in_memory(&mut self, id: ProjectId, from: &Path, to: &Path) {
        repoint_parents_in_memory(self, id, from, to)
    }

    /// Follow the parents the worker re-pointed on disk and say what was left.
    fn follow_save_as_parents_and_report(
        &mut self,
        from: &Path,
        plan: &crate::app::path_ops::ReferencePlan,
        disk: &crate::app::parent_reference_disk::ParentDiskOutcomes,
    ) {
        follow_save_as_parents_and_report(self, from, plan, disk)
    }

    /// Point the loaded project's entries at the new file name.
    pub(super) fn repoint_in_memory(&mut self, id: ProjectId, from: &Path, to: &Path, dirty: bool) {
        (self.document_state).repoint_listed_file(id, from, to, !dirty);
    }
}

fn save_as_listing(app: &Signex, idx: usize, from: &Path, to: &Path) -> SaveAsListing {
    let project = &app.document_state.projects[idx];
    let listing = SaveAsListing::of(project, from, to);
    // The lease hook is asked only about a change that would be made.
    let held = listing == SaveAsListing::Lists
        && (app.lease_refusal_line(&project.path, EditKind::Edit)).is_some();
    listing.when_held(held)
}

fn project_dir_after_save_as(app: &Signex, from: &Path, to: &Path) -> Option<PathBuf> {
    let (project, listing) = listing_of(app, from, to)?;
    (listing == SaveAsListing::Lists).then(|| project.dir().to_path_buf())
}

/// The project whose sheets are pointed at `to` once a Save As of `from`
/// landed there, with or without its page list. `None` when it stays as it is.
pub(super) fn project_that_follows<'a>(
    app: &'a Signex,
    from: &Path,
    to: &Path,
) -> Option<&'a LoadedProject> {
    let (project, listing) = listing_of(app, from, to)?;
    matches!(listing, SaveAsListing::Lists | SaveAsListing::NotListed).then_some(project)
}

fn listing_of<'a>(
    app: &'a Signex,
    from: &Path,
    to: &Path,
) -> Option<(&'a LoadedProject, SaveAsListing)> {
    let id = app.document_state.document_project(from)?.id;
    let idx = (app.document_state.projects.iter()).position(|p| p.id == id)?;
    let listing = app.save_as_listing(idx, from, to);
    Some((&app.document_state.projects[idx], listing))
}

fn repoint_parents_of_save_as(app: &mut Signex, idx: usize, from: &Path, to: &Path) {
    let left = app.repoint_open_parents_after_save_as(idx, from, to);
    let mut notes = left.not_rewritten;
    notes.extend(left.unchecked);
    if !notes.is_empty() {
        crate::diagnostics::log_warning(format!(
            "[save-as] Sheets that may still reference {}: {}",
            file_label(from),
            notes.join("; ")
        ));
    }
}

fn handle_save_as_project_patched(app: &mut Signex, done: SaveAsProjectPatched) {
    let SaveAsProjectPatched {
        project_id,
        from,
        to,
        result,
        plan,
        parent_disk,
        asked_by,
    } = done;
    app.document_state
        .pending_path_ops
        .finish_save_as_sheet(&to);
    let name = file_label(&to);
    match result {
        Ok(EntryPatch::Patched(bytes, read)) => {
            app.repoint_in_memory(project_id, &from, &to, false);
            app.commit_written_parents(
                &parent_disk,
                &format!("Re-point sheet reference to {name}"),
                &asked_by,
            );
            app.follow_save_as_parents_and_report(&from, &plan, &parent_disk);
            crate::diagnostics::log_info(format!(
                "[save-as] The saved project file now lists {name}"
            ));
            let project_file = app
                .document_state
                .project_by_id(project_id)
                .map(|p| p.path.clone());
            if let Some(project_file) = project_file {
                app.document_state
                    .note_project_patched(&project_file, &bytes, read);
                app.commit_bytes_to_project_git(
                    &project_file,
                    &format!("Save sheet as {name}"),
                    crate::app::state::CommitBytes {
                        bytes,
                        sequence: 0,
                        asked_by: Some(asked_by.clone()),
                    },
                );
            }
        }
        Ok(EntryPatch::NotListed | EntryPatch::ListedAsShared) => {
            app.repoint_parents_in_memory(project_id, &from, &to);
            // The saved project does not list the sheet, so the in-memory
            // project is the only one that does: it needs a save.
            app.repoint_in_memory(project_id, &from, &to, true);
            crate::diagnostics::log_warning(format!(
                "[save-as] The saved project file does not list {}; save the project to \
                     list {name}",
                file_label(&from)
            ));
        }
        Ok(EntryPatch::NoProjectFile) => {
            app.repoint_parents_in_memory(project_id, &from, &to);
            app.repoint_in_memory(project_id, &from, &to, true);
            crate::diagnostics::log_warning(format!(
                "[save-as] The project has not been saved yet; save it to list {name}"
            ));
        }
        Ok(EntryPatch::Unreadable(reason)) => {
            app.repoint_parents_in_memory(project_id, &from, &to);
            app.repoint_in_memory(project_id, &from, &to, true);
            crate::diagnostics::log_warning(format!(
                "[save-as] The saved project file could not be read ({reason}); save the \
                     project to list {name}"
            ));
        }
        Err(reason) => {
            app.repoint_parents_in_memory(project_id, &from, &to);
            app.repoint_in_memory(project_id, &from, &to, true);
            app.report_save_failure(
                "Save As could not update the project file",
                &anyhow::anyhow!("{reason}; the project file was not changed"),
            );
        }
    }
    app.refresh_panel_ctx();
}

fn repoint_parents_in_memory(app: &mut Signex, id: ProjectId, from: &Path, to: &Path) {
    if let Some(idx) = app.document_state.projects.iter().position(|p| p.id == id) {
        app.repoint_parents_of_save_as(idx, from, to);
    }
}

fn follow_save_as_parents_and_report(
    app: &mut Signex,
    from: &Path,
    plan: &crate::app::path_ops::ReferencePlan,
    disk: &crate::app::parent_reference_disk::ParentDiskOutcomes,
) {
    let left = app.follow_save_as_parents(plan, disk);
    let mut notes = left.not_rewritten;
    notes.extend(left.unchecked);
    if !notes.is_empty() {
        crate::diagnostics::log_warning(format!(
            "[save-as] Sheets that may still reference {}: {}",
            file_label(from),
            notes.join("; ")
        ));
    }
}
