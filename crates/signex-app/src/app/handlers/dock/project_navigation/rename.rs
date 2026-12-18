//! Rename flows for the project-navigation dock: the dialog, the checks that
//! need only in-memory state, and the start of the move.
//!
//! The `fs::rename` runs on a worker (#859); `rename_apply` re-keys what knew
//! the old path when it reports back. Until then the path is registered in
//! `pending_path_ops`, which refuses saves, opens and second moves of it.

use super::*;
use crate::app::state::scope::CaseFold;
use signex_i18n::RenderTranslatable;

impl Signex {
    /// Open the rename modal for a tree row. The returned task focuses its
    /// name field with the stem selected (mockup row 23) when the dialog
    /// shows in the main window; an own window does it once it opens
    /// ([`Self::focus_rename_field_once_open`]).
    pub(super) fn open_rename_dialog(&mut self, tree_path: Vec<usize>) -> iced::Task<Message> {
        open_rename_dialog(self, tree_path)
    }

    /// The Rename field has focus and its text selected once the dialog's
    /// own window exists; a focus asked for at open time has no window yet.
    pub(crate) fn focus_rename_field_once_open(
        &self,
        modal: crate::app::state::ModalId,
    ) -> iced::Task<Message> {
        focus_rename_field_once_open(self, modal)
    }

    /// The sheet symbols of `owner`'s own project that place `target`: the
    /// ones a file rename re-points (`sheet_references`). Read from the Model
    /// (the walked hierarchies and the open sheets), no disk. Only a
    /// schematic sheet can be placed. The flag says whether the list is
    /// complete: every hierarchy walked and every sheet read.
    pub(crate) fn own_project_placing_symbols(
        &self,
        target: &std::path::Path,
        owner: Option<crate::app::state::ProjectId>,
    ) -> (Vec<crate::app::path_ops::PlacingSymbol>, bool) {
        own_project_placing_symbols(self, target, owner)
    }

    /// The Rename field changed: keep the text, clear the last refusal and
    /// check the new name against the files the Model knows.
    pub(crate) fn handle_rename_buffer_changed(&mut self, buffer: String) {
        handle_rename_buffer_changed(self, buffer)
    }

    /// The new name of a file rename, when another file the Model knows sits
    /// in the same folder under it: a project's file, sheet, board or
    /// library, or an open tab. Compared under the project's case rules; the
    /// file itself (a case-only rename) is no clash. A file only on disk is
    /// left to the worker, which refuses to overwrite it.
    pub(crate) fn rename_name_clash(
        &self,
        dialog: &crate::app::RenameDialogState,
    ) -> Option<String> {
        rename_name_clash(self, dialog)
    }

    /// Open the rename modal seeded with the project name (the `.snxprj`
    /// file stem). On submit, [`handle_rename_submit`] sees
    /// `is_project_rename = true` and renames the project (see `project_rename`).
    /// Returns the field focus of [`Self::open_rename_dialog`].
    pub(crate) fn open_project_rename_dialog(
        &mut self,
        tree_path: Vec<usize>,
    ) -> iced::Task<Message> {
        open_project_rename_dialog(self, tree_path)
    }

    pub(crate) fn handle_rename_submit(&mut self) -> iced::Task<Message> {
        let Some(mut state) = self.ui_state.rename_dialog.clone() else {
            return iced::Task::none();
        };
        // The name is taken by a file the Model knows: the dialog already says
        // so and withholds Rename; Enter in the field is refused the same way.
        if state.name_clash.is_some() {
            return iced::Task::none();
        }
        if !self.repoint_dialog_tree_path(state.project_id, &mut state.tree_path) {
            crate::diagnostics::log_warning(format!(
                "Rename of {} cancelled: its project was closed while the dialog was open.",
                state.target_path.display()
            ));
            self.set_rename_error("The project was closed while this dialog was open.");
            return iced::Task::none();
        }

        // Every rename here rewrites the project file (its entry, or the file
        // itself): a held one refuses it before anything moves (#3076).
        if let Some(line) = self.refuse_if_project_at_leased(state.tree_path.first().copied()) {
            self.set_rename_error(&line);
            return iced::Task::none();
        }
        if state.is_project_rename {
            return self.handle_project_rename_submit(&state);
        }

        let new_name = state.buffer.trim();
        if new_name.is_empty() {
            self.set_rename_error("Name cannot be empty.");
            return iced::Task::none();
        }
        // Reject path separators so users can't escape the project dir
        // and so a fs::rename never crosses filesystem boundaries.
        if new_name.contains(['/', '\\']) {
            self.set_rename_error("Name cannot contain path separators.");
            return iced::Task::none();
        }
        // A native file keeps its extension: dropping or changing it
        // would orphan the file from every editor and project reference.
        let old_ext = state.target_path.extension().and_then(|e| e.to_str());
        let new_ext = std::path::Path::new(new_name)
            .extension()
            .and_then(|e| e.to_str());
        if old_ext != new_ext {
            let msg = match old_ext {
                Some(ext) => format!("The file extension must stay \".{ext}\"."),
                None => "This file has no extension; the new name cannot add one.".to_string(),
            };
            self.set_rename_error(&msg);
            return iced::Task::none();
        }
        let parent = match state.target_path.parent() {
            Some(p) => p,
            None => {
                self.set_rename_error("Target file has no parent directory.");
                return iced::Task::none();
            }
        };
        let new_path = parent.join(new_name);
        if new_path == state.target_path {
            // No-op rename — close the dialog silently.
            self.ui_state.rename_dialog = None;
            return iced::Task::none();
        }
        if let Err(error) = self.refuse_while_project_moves(&state.target_path, "rename") {
            self.set_rename_error(&error.to_string());
            return iced::Task::none();
        }
        if let Err(refusal) = self.refuse_rename_overlap(&state.target_path, &new_path) {
            self.set_rename_error(&refusal);
            return iced::Task::none();
        }
        // An open still reading this file would land on the old path after
        // the move, and a save of that tab would recreate it (#1096).
        if let Some(opening) = self
            .pending_open_under(&state.target_path)
            .or_else(|| self.recovery_check_under(&state.target_path))
        {
            crate::diagnostics::log_warning(format!(
                "Rename of {} refused: {} is still opening.",
                state.target_path.display(),
                opening.display()
            ));
            self.set_rename_error("This file is still opening; rename it once it has opened.");
            return iced::Task::none();
        }
        // A restore still running would rewrite the old path after the move,
        // recreating the file the user just renamed.
        if let Some(restoring) = self
            .document_state
            .pending_restores
            .find_under(&state.target_path)
        {
            let label = restoring.file_name().map_or_else(
                || restoring.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            );
            crate::diagnostics::log_warning(format!(
                "Rename refused: a History restore of {label} is still running."
            ));
            self.set_rename_error(
                "A History restore of this file is still running; rename it once the restore has finished.",
            );
            return iced::Task::none();
        }
        // A project library moves its entry, mount and open documents
        // together once the file rename lands (#739).
        if self.project_library_kind(&state).is_some() {
            return self.begin_library_rename(&state, new_path);
        }
        // No writes into a library open read-only for want of its Git
        // history (mockup row 138): moving a loose file inside it is one.
        if let Some(library) = self
            .library
            .history_missing_library_touching(&state.target_path)
        {
            let reason = self.history_missing_reason(&library);
            self.set_rename_error(&reason);
            crate::diagnostics::log_warning(format!(
                "[rename] refused: {library} is open read-only without its Git history"
            ));
            self.document_view.error_notice =
                Some(crate::app::state::ErrorNotice::history_missing(&library));
            return iced::Task::none();
        }
        // The move also rewrites the saved `.snxprj`: a read-only project
        // refuses it before the file moves (#2904).
        if let Some(refusal) =
            self.read_only_project_rename_refusal(state.tree_path.first().copied())
        {
            self.set_rename_error(&refusal);
            return iced::Task::none();
        }

        // Find every parent sheet that references this file BEFORE it
        // moves, while the hierarchy walk can still reach it.
        // Only a schematic sheet can be a child-sheet target; any other
        // file skips the walk so a malformed sheet cannot raise a notice.
        let is_sheet = crate::app::file_extension::has_extension(&state.target_path, "snxsch");
        let plan = state
            .tree_path
            .first()
            .filter(|_| is_sheet)
            .map(|&idx| self.plan_reference_rewrites(idx, &state.target_path, new_name))
            .unwrap_or_default();

        // Another open project's sheets that place this file are not re-pointed
        // by this rename: refuse rather than leave their symbols dangling.
        {
            let owner = state.project_id.or_else(|| {
                let idx = *state.tree_path.first()?;
                self.document_state.projects.get(idx).map(|p| p.id)
            });
            let users = self.sheet_users(&state.target_path, owner);
            let refusal = if !users.parents.is_empty() {
                let names: Vec<String> = users
                    .parents
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect();
                Some(format!(
                    "Another open project or an open sheet places this sheet and would be left \
                     pointing at the old name: {}",
                    names.join(", ")
                ))
            } else {
                users.unknown.map(|why| {
                    format!(
                        "Whether another project or open sheet places this sheet cannot be ruled \
                         out ({why}). Try again once the project has been read."
                    )
                })
            };
            if let Some(refusal) = refusal {
                crate::diagnostics::log_warning(format!(
                    "Rename of {} refused: {refusal}",
                    state.target_path.display()
                ));
                self.set_rename_error(&refusal);
                return iced::Task::none();
            }
        }

        // A read-only parent (newer Signex) would refuse the re-point after
        // the file moved, breaking the hierarchy: refuse the whole rename
        // while nothing has changed (#1402).
        if !plan.read_only_parents.is_empty() {
            let detail = super::sheet_references::read_only_parents_detail(&plan.read_only_parents);
            crate::diagnostics::log_warning(format!(
                "Rename of {} refused. {}",
                state.target_path.display(),
                detail.render_en_us()
            ));
            self.document_view.error_notice = Some(crate::app::state::ErrorNotice::rename(detail));
            self.ui_state.rename_dialog = None;
            return iced::Task::none();
        }
        // So would a parent an extension's lease hook holds (#3076).
        if let Some(line) = self.refuse_rename_of_held_parents(&plan) {
            self.set_rename_error(&line);
            return iced::Task::none();
        }

        let new_name = new_name.to_string();
        self.start_file_rename(
            &state,
            new_path,
            new_name,
            crate::app::path_ops::FileRenameKind::Document(plan),
        )
    }

    /// Refuse a rename whose source or destination collides with a move or
    /// delete still running. The text leads with the cause.
    pub(super) fn refuse_rename_overlap(
        &self,
        from: &std::path::Path,
        to: &std::path::Path,
    ) -> Result<(), String> {
        refuse_rename_overlap(self, from, to)
    }

    /// Register the move and return the task that runs it. Nothing on disk or
    /// in memory has changed yet: the dialog stays open and `rename_apply`
    /// finishes the job.
    fn start_file_rename(
        &mut self,
        state: &crate::app::RenameDialogState,
        new_path: std::path::PathBuf,
        new_name: String,
        kind: crate::app::path_ops::FileRenameKind,
    ) -> iced::Task<Message> {
        start_file_rename(self, state, new_path, new_name, kind)
    }

    /// A file at or under `target` whose recovery check has not reported:
    /// renaming it now would lose the copy the check finds (#1323).
    fn recovery_check_under(&self, target: &std::path::Path) -> Option<std::path::PathBuf> {
        recovery_check_under(self, target)
    }

    pub(super) fn set_rename_error(&mut self, msg: &str) {
        set_rename_error(self, msg)
    }

    /// Refuse a library rename that would strand an off-thread draft write:
    /// shown in the dialog and logged, naming the draft's file.
    pub(super) fn refuse_rename_while_library_saving(&mut self, draft: &std::path::Path) {
        refuse_rename_while_library_saving(self, draft)
    }

    /// Refuse a rename that would race an off-thread `.snxprj` write: shown
    /// in the dialog and logged to the Messages panel.
    pub(super) fn refuse_rename_while_project_saving(&mut self) {
        refuse_rename_while_project_saving(self)
    }
}

fn open_rename_dialog(app: &mut Signex, tree_path: Vec<usize>) -> iced::Task<Message> {
    if app.refuse_on_missing_child(&tree_path, "Rename", false) {
        return iced::Task::none();
    }
    let Some(target_path) = app.tree_path_to_file_path(&tree_path) else {
        crate::diagnostics::log_warning(
            "Rename cancelled: the selected project-tree row no longer resolves to a file.",
        );
        return iced::Task::none();
    };
    let filename = target_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    let project_id = app.project_id_at_tree_path(&tree_path);
    let (placing_symbols, placing_known) =
        app.own_project_placing_symbols(&target_path, project_id);
    app.ui_state.rename_dialog = Some(Box::new(crate::app::RenameDialogState {
        target_path,
        tree_path,
        project_id,
        buffer: filename,
        error: None,
        is_project_rename: false,
        placing_symbols,
        name_clash: None,
        placing_known,
    }));
    rename_field_focus()
}

fn focus_rename_field_once_open(
    app: &Signex,
    modal: crate::app::state::ModalId,
) -> iced::Task<Message> {
    if modal != crate::app::state::ModalId::RenameDialog || app.ui_state.rename_dialog.is_none() {
        return iced::Task::none();
    }
    rename_field_focus()
}

fn own_project_placing_symbols(
    app: &Signex,
    target: &std::path::Path,
    owner: Option<crate::app::state::ProjectId>,
) -> (Vec<crate::app::path_ops::PlacingSymbol>, bool) {
    let Some(owner) = owner else {
        return (Vec::new(), false);
    };
    if !crate::app::file_extension::has_extension(target, "snxsch") {
        return (Vec::new(), true);
    }
    let elsewhere = app.sheet_users(target, Some(owner)).symbols;
    let users = app.sheet_users(target, None);
    let known = users.unknown.is_none();
    let symbols = users
        .symbols
        .into_iter()
        .filter(|s| !elsewhere.contains(s))
        .collect();
    (symbols, known)
}

fn handle_rename_buffer_changed(app: &mut Signex, buffer: String) {
    let Some(dialog) = app.ui_state.rename_dialog.as_mut() else {
        return;
    };
    dialog.buffer = buffer;
    dialog.error = None;
    let clash = app
        .ui_state
        .rename_dialog
        .as_ref()
        .and_then(|d| app.rename_name_clash(d));
    if let Some(dialog) = app.ui_state.rename_dialog.as_mut() {
        dialog.name_clash = clash;
    }
}

fn rename_name_clash(app: &Signex, dialog: &crate::app::RenameDialogState) -> Option<String> {
    use crate::app::project_sheets::lexically_normalize;
    use crate::app::state::scope::path_key_with;
    if dialog.is_project_rename {
        return None;
    }
    let name = dialog.buffer.trim();
    if name.is_empty() || name.contains(['/', '\\']) {
        return None;
    }
    let candidate = dialog.target_path.parent()?.join(name);
    let ds = &app.document_state;
    let owner = dialog
        .project_id
        .and_then(|id| ds.project_by_id(id))
        .or_else(|| ds.projects.get(*dialog.tree_path.first()?));
    let fold = crate::app::state::project_case::fold_of(owner);
    let key = |p: &std::path::Path| path_key_with(&lexically_normalize(p), fold);
    let wanted = key(&candidate);
    if wanted == key(&dialog.target_path) {
        return None;
    }
    let mut known: Vec<std::path::PathBuf> = Vec::new();
    for project in &ds.projects {
        let dir = project.dir();
        known.push(project.path.clone());
        known.extend(project.data.sheets.iter().map(|s| dir.join(&s.filename)));
        known.extend(project.data.pcb_file.iter().map(|pcb| dir.join(pcb)));
        for entry in &project.data.libraries {
            let library = project.data.resolve_library_path(entry);
            known.extend(library.parent().map(std::path::Path::to_path_buf));
            known.push(library);
        }
    }
    known.extend(ds.tabs.iter().map(|tab| tab.path.clone()));
    known
        .iter()
        .any(|p| key(p) == wanted)
        .then(|| name.to_string())
}

fn open_project_rename_dialog(app: &mut Signex, tree_path: Vec<usize>) -> iced::Task<Message> {
    let Some(&project_idx) = tree_path.first() else {
        return iced::Task::none();
    };
    let Some(project) = app.document_state.projects.get(project_idx) else {
        return iced::Task::none();
    };
    let target_path = project.path.clone();
    let stem = target_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    app.ui_state.rename_dialog = Some(Box::new(crate::app::RenameDialogState {
        target_path,
        tree_path,
        project_id: Some(project.id),
        buffer: stem,
        error: None,
        is_project_rename: true,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }));
    rename_field_focus()
}

fn refuse_rename_overlap(
    app: &Signex,
    from: &std::path::Path,
    to: &std::path::Path,
) -> Result<(), String> {
    app.refuse_start_while_path_op(from, "renamed")
        .and_then(|()| app.refuse_start_while_path_op(to, "renamed"))
        .map_err(|e| e.to_string())
}

fn start_file_rename(
    app: &mut Signex,
    state: &crate::app::RenameDialogState,
    new_path: std::path::PathBuf,
    new_name: String,
    kind: crate::app::path_ops::FileRenameKind,
) -> iced::Task<Message> {
    use crate::app::path_ops::{FileRenameDone, FileRenameRequest, PathOpKind, RenameIoError};
    let owner = app
        .document_state
        .projects
        .get(state.tree_path.first().copied().unwrap_or(usize::MAX))
        .map(|p| p.id);
    let fold = owner.map_or_else(CaseFold::host_default, |id| {
        app.document_state.fold_for_project(id)
    });
    let from = state.target_path.clone();
    // A board already open at the new name, though its file is not on
    // disk (an unsaved board): refused while nothing has moved (#2971).
    if app.document_state.pcb_path_clash(&from, &new_path) {
        app.set_rename_error("A board with that name is already open.");
        return iced::Task::none();
    }
    let crate::app::path_ops::FileRenameKind::Document(plan) = &kind;
    let parents_to_read = app.unopened_rewrite_parents(plan);
    // The worker also re-points the owning project's saved `.snxprj`
    // entry (#1821), a read-modify-write like the library rename's: a
    // project save in flight would land afterwards and put the old name
    // back, so refuse before anything moves.
    let project_file =
        owner.and_then(|id| app.document_state.project_by_id(id).map(|p| p.path.clone()));
    if let Some(project_file) = &project_file {
        if let Err(refusal) = app
            .refuse_start_while_path_op(project_file, "renamed")
            .map_err(|e| e.to_string())
        {
            app.set_rename_error(&refusal);
            return iced::Task::none();
        }
        if app.document_state.document_saves.is_saving(project_file) {
            app.refuse_rename_while_project_saving();
            return iced::Task::none();
        }
    }
    // The unopened parents the worker reads, and the project file it
    // rewrites, are registered too, so opening or saving one meanwhile is
    // refused instead of being replaced by (or replacing) the rewrite.
    // Parents are rewritten on disk too (#1849), open or not, and a saved
    // reference may exist only on disk, so every candidate page is
    // guarded and scanned.
    let parent_candidates = app.disk_parent_candidates(owner, plan, &from);
    let mut dependents = parent_candidates.clone();
    dependents.extend(project_file.iter().cloned());
    let id = app.document_state.pending_path_ops.begin_with_dependents(
        PathOpKind::Rename,
        vec![from.clone(), new_path.clone()],
        dependents,
        fold,
    );
    // A background read of the old file (project Replace) is out of date.
    app.document_state.note_documents_changed();
    let job = crate::app::path_op_jobs::RenameJob {
        from: from.clone(),
        to: new_path.clone(),
        saves: app.document_state.document_saves.barrier(),
        parents_to_read,
        rewrites: plan.rewrites.clone(),
        parent_candidates,
        fold,
        project: project_file.map(|project_file| crate::app::path_op_jobs::ProjectEntryPatch {
            project_file,
            new_name: new_name.clone(),
            fold,
        }),
    };
    let request = FileRenameRequest {
        id,
        from,
        to: new_path,
        new_name,
        owner,
        kind,
    };
    iced::Task::perform(
        crate::app::path_op_jobs::run_blocking(move || job.run()),
        move |joined| {
            let (result, parents, parent_disk) = joined.unwrap_or_else(|e| {
                (
                    Err(RenameIoError::Os(e)),
                    Default::default(),
                    Default::default(),
                )
            });
            Message::Rename(RenameMsg::FileRenamed(Box::new(FileRenameDone {
                request,
                result,
                parents,
                parent_disk,
            })))
        },
    )
}

fn recovery_check_under(app: &Signex, target: &std::path::Path) -> Option<std::path::PathBuf> {
    use crate::app::state::scope::path_is_under;
    let ds = &app.document_state;
    let owner = ds
        .projects
        .iter()
        .find(|p| path_is_under(target, p.dir(), p.case_fold));
    let fold = crate::app::state::project_case::fold_of(owner);
    ds.recovery_check_due
        .iter()
        .chain(ds.autosave.checking_paths())
        .find(|p| path_is_under(p, target, fold))
        .cloned()
}

fn set_rename_error(app: &mut Signex, msg: &str) {
    if let Some(d) = app.ui_state.rename_dialog.as_mut() {
        d.error = Some(msg.to_string());
    }
}

fn refuse_rename_while_library_saving(app: &mut Signex, draft: &std::path::Path) {
    let label = draft.file_name().map_or_else(
        || draft.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let reason = format!("{label} is still being saved; try again in a moment.");
    app.set_rename_error(&reason);
    crate::diagnostics::log_warning(format!("[rename] refused: {reason}"));
}

fn refuse_rename_while_project_saving(app: &mut Signex) {
    const REASON: &str = "The project file is still being saved; try again in a moment.";
    app.set_rename_error(REASON);
    crate::diagnostics::log_warning(format!("[rename] refused: {REASON}"));
}

impl crate::app::RenameDialogState {
    /// A sheet of a project that no symbol of it places: the dialog says so
    /// (mockup row 23), as it names the ones that do. Only once every
    /// hierarchy was walked: an incomplete walk cannot rule a symbol out.
    pub(crate) fn says_no_symbols_place_it(&self) -> bool {
        !self.is_project_rename
            && self.project_id.is_some()
            && self.placing_known
            && self.placing_symbols.is_empty()
            && crate::app::file_extension::has_extension(&self.target_path, "snxsch")
    }
}

/// Focus the Rename name field and select its text. The field holds only
/// the stem (the extension is a fixed suffix), so the stem is selected.
pub(super) fn rename_field_focus() -> iced::Task<Message> {
    use iced::widget::operation;
    let id: &iced::widget::Id = &crate::app::contracts::RENAME_INPUT_ID;
    iced::Task::batch([
        operation::focus(id.clone()),
        operation::text_input::select_all(id.clone()),
    ])
}

#[cfg(test)]
#[path = "rename_dialog_tests.rs"]
mod rename_dialog_tests;

#[cfg(test)]
#[path = "rename_selection_tests.rs"]
mod rename_selection_tests;
