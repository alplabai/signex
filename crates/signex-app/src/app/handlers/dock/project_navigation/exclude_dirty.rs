//! Exclude-from-project on a document with unsaved edits (#738).
//!
//! The Remove modal's second stage: Save / Discard / Cancel. Cancel is
//! `RemoveMsg::Close`, so Esc and the close button need no extra wiring.
//! The stage covers the target itself and every dirty document under it (a
//! `.snxlib` row or a folder), and Discard is withheld while another open
//! project still uses the target, because engines and editors are keyed by
//! path alone and a discard would wipe that project's edits too.

use super::*;
use crate::app::RemoveDialogState;
use crate::app::state::document_kinds::{PathTest, document_kinds};
use crate::app::state::scope::{CaseFold, KeyMap, path_is_under, path_key_with};

/// Why the unsaved-edits prompt withholds Discard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DiscardBlock {
    /// Another open project reaches the target, or lists a library holding it.
    Shared,
    /// Another open project has sheets that are not loaded, so whether it
    /// reaches the target cannot be told without reading disk.
    Unknown,
    /// A sheet symbol still places the target, so excluding it does not take
    /// it out of the design and its edits would be lost with it still shown.
    Placed,
}

impl DiscardBlock {
    fn prompt_reason(self) -> &'static str {
        match self {
            Self::Shared => "Another open project also uses it, so the edits cannot be discarded.",
            Self::Unknown => {
                "Another open project has sheets that are not loaded, so it cannot be ruled out \
                 that it uses this, and the edits cannot be discarded."
            }
            Self::Placed => {
                "A sheet symbol still places it, so excluding it does not take it out of the \
                 design, and the edits cannot be discarded."
            }
        }
    }

    fn log_reason(self) -> &'static str {
        match self {
            Self::Shared => "another open project also uses it.",
            Self::Unknown => {
                "another open project has sheets that are not loaded, so shared use cannot be \
                 ruled out."
            }
            Self::Placed => "a sheet symbol still places it.",
        }
    }
}

/// How many document names the prompt lists before saying "and N more".
const PROMPT_NAMES_SHOWN: usize = 3;

impl Signex {
    /// Dirty documents at or under `target`, sorted.
    pub(crate) fn unsaved_documents(
        &self,
        target: &std::path::Path,
        fold: CaseFold,
    ) -> Vec<std::path::PathBuf> {
        unsaved_documents(self, target, fold)
    }

    /// Does `target`, or anything under it, still hold unsaved edits?
    pub(crate) fn has_unsaved_edits(&self, target: &std::path::Path, fold: CaseFold) -> bool {
        has_unsaved_edits(self, target, fold)
    }

    /// The key rules of the project this dialog was opened for: its probed
    /// per-volume fold (#694), or the host default for a dialog on no project.
    pub(crate) fn dialog_fold(&self, state: &RemoveDialogState) -> CaseFold {
        dialog_fold(self, state)
    }

    /// The key rule for "does another open project use this?": the dialog's
    /// fold, case-folded when any open project's volume folds. Folding can
    /// only report more sharing, and another project's probe describes its
    /// own folder, not the volume of a file it reaches (#1034).
    pub(super) fn shared_use_fold(&self, state: &RemoveDialogState) -> CaseFold {
        shared_use_fold(self, state)
    }

    /// `state` with `tree_path[0]` re-pointed at its project's current index
    /// (#855), or `None` after a Messages-panel warning when that project was
    /// closed while the dialog was open.
    pub(crate) fn repointed_dialog(&self, state: &RemoveDialogState) -> Option<RemoveDialogState> {
        repointed_dialog(self, state)
    }

    /// Does another open project list a `.snxlib` that is `path`, lies under
    /// it, or contains it? The ownership walk only sees sheets, so library
    /// entries are checked here, each resolved against its own project's
    /// directory. Both sides are normalised lexically (`..` and `.` folded,
    /// no IO) and compared under the prompt's case rule, so `b/../Lib.snxlib`
    /// and `Lib.snxlib` are one library.
    pub(super) fn library_listed_by_other_project(
        &self,
        owner: usize,
        path: &std::path::Path,
        fold: CaseFold,
    ) -> bool {
        library_listed_by_other_project(self, owner, path, fold)
    }

    /// Why Discard is withheld for this modal, if it is: another open project
    /// uses the target (or an unsaved document under it), or the other
    /// projects' sheets are not all loaded so what they reach is unknown.
    ///
    /// The ownership walk is built from the loaded engines only. Reading the
    /// other projects' sheets from disk would block `update`, and the Remove
    /// modal has no resolved `SheetRefs` to reuse, so an incomplete walk is
    /// treated as shared.
    pub(crate) fn discard_block(&self, state: &RemoveDialogState) -> Option<DiscardBlock> {
        discard_block(self, state)
    }

    /// Is Discard withheld for this modal?
    pub(crate) fn discard_blocked_by_other_project(&self, state: &RemoveDialogState) -> bool {
        discard_blocked_by_other_project(self, state)
    }

    /// Body text of the unsaved-edits prompt, and whether Discard is offered.
    pub(crate) fn exclude_dirty_prompt(&self, state: &RemoveDialogState) -> (String, bool) {
        exclude_dirty_prompt(self, state)
    }

    /// Resolve the Save / Discard choice of the unsaved-edits stage.
    pub(crate) fn handle_exclude_dirty_choice(
        &mut self,
        choice: crate::app::ExcludeDirtyChoice,
    ) -> iced::Task<Message> {
        handle_exclude_dirty_choice(self, choice)
    }

    /// The files the Save of the prompt writes: each unsaved document and
    /// every spelling it is held under. A spelling the write keeps unsaved
    /// (its folder's case rule is unknown) is then named by the Save All and
    /// stops the exclusion.
    fn exclude_save_paths(&self, docs: &[std::path::PathBuf]) -> Vec<std::path::PathBuf> {
        exclude_save_paths(self, docs)
    }

    /// `taken` re-pointed at its project, or `None` when that project closed
    /// or the Exclude is refused now (both said in Messages). The prompt's
    /// choice and the tail of its Save both ask this.
    fn exclude_still_allowed(&mut self, taken: &RemoveDialogState) -> Option<RemoveDialogState> {
        exclude_still_allowed(self, taken)
    }

    /// Every write of the prompt's Save under `ticket` landed: exclude the
    /// target, after the checks the prompt made, since its project and its
    /// documents may have changed while the writes ran.
    pub(crate) fn exclude_after_save(&mut self, ticket: u64) -> iced::Task<Message> {
        exclude_after_save(self, ticket)
    }

    /// A write of the prompt's Save under `ticket` failed: show the prompt
    /// again for a retry or Cancel, and return the name it excludes.
    pub(crate) fn reopen_held_exclude_prompt(&mut self, ticket: u64) -> Option<String> {
        reopen_held_exclude_prompt(self, ticket)
    }

    /// Show the unsaved-edits prompt of `dialog` again, unless another
    /// Remove dialog opened meanwhile.
    fn reopen_exclude_prompt(&mut self, dialog: RemoveDialogState) {
        reopen_exclude_prompt(self, dialog)
    }

    /// Drop the engines / editors and dirty markers held for `docs`, so a
    /// later Save All writes nothing for them.
    fn discard_unsaved_edits(
        &mut self,
        docs: &[std::path::PathBuf],
        display_name: &str,
        fold: CaseFold,
    ) {
        discard_unsaved_edits(self, docs, display_name, fold)
    }
}

fn unsaved_documents(
    app: &Signex,
    target: &std::path::Path,
    fold: CaseFold,
) -> Vec<std::path::PathBuf> {
    let doc = &app.document_state;
    let document_view = &app.document_view;
    let mut found: Vec<std::path::PathBuf> = doc
        .dirty_document_paths()
        .into_iter()
        .chain(
            // A sheet whose only change is a pending title-block draft, a
            // sheet-variable value or text typed into a note is unsaved
            // too: the draft is what Save would write (#2027).
            document_view.drafts.title_block_sheets(),
        )
        .chain(document_view.drafts.sheet_variable_sheets())
        .chain(app.typed_note_sheets())
        .chain(app.writable_zone_draft_sheets())
        .filter(|p| path_is_under(p, target, fold))
        // A project file's own dirty marker is metadata, not a document
        // the user can lose by excluding a row.
        .filter(|p| {
            let key = path_key_with(p, fold);
            !doc.projects
                .iter()
                .any(|lp| path_key_with(&lp.path, fold) == key)
        })
        .collect();
    found.sort();
    // One entry per file: the project's key rule decides what is the same
    // sheet (case, separators), not the spelling a draft was typed under.
    let mut seen = std::collections::HashSet::new();
    found.retain(|p| seen.insert(path_key_with(p, fold)));
    found
}

fn has_unsaved_edits(app: &Signex, target: &std::path::Path, fold: CaseFold) -> bool {
    !app.unsaved_documents(target, fold).is_empty()
}

fn dialog_fold(app: &Signex, state: &RemoveDialogState) -> CaseFold {
    state.project_id.map_or_else(CaseFold::host_default, |id| {
        app.document_state.fold_for_project(id)
    })
}

fn shared_use_fold(app: &Signex, state: &RemoveDialogState) -> CaseFold {
    let fold = app.dialog_fold(state);
    let any_folds = app
        .document_state
        .projects
        .iter()
        .any(|p| p.case_fold.fold_case);
    CaseFold {
        fold_case: fold.fold_case || any_folds,
        ..fold
    }
}

fn repointed_dialog(app: &Signex, state: &RemoveDialogState) -> Option<RemoveDialogState> {
    let mut state = state.clone();
    if app.repoint_dialog_tree_path(state.project_id, &mut state.tree_path) {
        return Some(state);
    }
    crate::diagnostics::log_warning(format!(
        "Remove \"{}\" cancelled: its project was closed while the dialog was open.",
        state.display_name
    ));
    None
}

fn library_listed_by_other_project(
    app: &Signex,
    owner: usize,
    path: &std::path::Path,
    fold: CaseFold,
) -> bool {
    let keys = KeyMap::lexical(fold);
    let target = std::path::PathBuf::from(keys.lexical_key(path));
    app.document_state
        .projects
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != owner)
        .flat_map(|(_, p)| {
            p.data
                .libraries
                .iter()
                .map(|entry| p.data.resolve_library_path(entry))
        })
        .map(|lib| std::path::PathBuf::from(keys.lexical_key(&lib)))
        .any(|lib| lib.starts_with(&target) || target.starts_with(&lib))
}

fn discard_block(app: &Signex, state: &RemoveDialogState) -> Option<DiscardBlock> {
    let owner = state.tree_path.first().copied()?;
    if !app.sheet_users(&state.target_path, None).parents.is_empty() {
        return Some(DiscardBlock::Placed);
    }
    let docs = app.unsaved_documents(&state.target_path, app.dialog_fold(state));
    let share_fold = app.shared_use_fold(state);
    let reach = app.document_state.lexical_reach_sets(share_fold);
    let shared = |p: &std::path::Path| {
        reach.reached_under_by_other(owner, p)
            || app.library_listed_by_other_project(owner, p, share_fold)
    };
    if shared(&state.target_path) || docs.iter().any(|p| shared(p)) {
        return Some(DiscardBlock::Shared);
    }
    reach
        .other_walk_incomplete(owner)
        .then_some(DiscardBlock::Unknown)
}

fn discard_blocked_by_other_project(app: &Signex, state: &RemoveDialogState) -> bool {
    app.discard_block(state).is_some()
}

fn exclude_dirty_prompt(app: &Signex, state: &RemoveDialogState) -> (String, bool) {
    // Re-point the owner as the handler does. A view must not log, so a
    // closed project keeps its old index; the handler cancels on click.
    let mut state = state.clone();
    app.repoint_dialog_tree_path(state.project_id, &mut state.tree_path);
    let state = &state;
    let docs = app.unsaved_documents(&state.target_path, app.dialog_fold(state));
    let name = &state.display_name;
    let mut body = if docs.len() <= 1 {
        format!("\"{name}\" has unsaved edits.")
    } else {
        let names: Vec<String> = docs
            .iter()
            .take(PROMPT_NAMES_SHOWN)
            .map(|p| {
                p.file_name()
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p.display().to_string())
            })
            .collect();
        let more = docs.len().saturating_sub(PROMPT_NAMES_SHOWN);
        let tail = if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        };
        format!(
            "\"{name}\" holds {} documents with unsaved edits: {}{tail}.",
            docs.len(),
            names.join(", ")
        )
    };
    let block = app.discard_block(state);
    match block {
        None => body.push_str(" Save them before excluding it from the project?"),
        Some(why) => {
            body.push(' ');
            body.push_str(why.prompt_reason());
            body.push_str(" Save them to exclude it, or Cancel.");
        }
    }
    (body, block.is_none())
}

fn handle_exclude_dirty_choice(
    app: &mut Signex,
    choice: crate::app::ExcludeDirtyChoice,
) -> iced::Task<Message> {
    use crate::app::{ExcludeDirtyChoice, RemoveChoice};

    let Some(taken) = app.ui_state.remove_dialog.take() else {
        return iced::Task::none();
    };
    if !taken.unsaved_prompt {
        app.ui_state.remove_dialog = Some(taken);
        return iced::Task::none();
    }
    let Some(state) = app.exclude_still_allowed(&taken) else {
        return iced::Task::none();
    };
    // `docs` is listed under the project's fold (the host default while it
    // is undecided) but each save below decides its own spelling. That is
    // safe: a spelling the save keeps stays dirty, so the quit gate still
    // asks about it.
    let fold = app.dialog_fold(&state);
    let docs = app.unsaved_documents(&state.target_path, fold);
    match choice {
        ExcludeDirtyChoice::Save => {
            // Saving is what commits a draft: the drafts under the target
            // become its edit, then the save below writes them.
            app.commit_title_block_drafts_where(|sheet| {
                path_is_under(sheet, &state.target_path, fold)
            });
            // The writes run off the UI thread as Save All's do, and the
            // exclusion follows once every one of them landed (#3734).
            let paths = app.exclude_save_paths(&docs);
            let ticket = app.ui_state.exclude_saves.hold(state);
            app.begin_save_all(
                "Exclude from Project",
                &paths,
                &[],
                crate::app::contracts::SaveAllNext::ExcludeFromProject(ticket),
            )
        }
        ExcludeDirtyChoice::Discard => {
            if let Some(why) = app.discard_block(&state) {
                crate::diagnostics::log_warning(format!(
                    "Cannot discard the unsaved edits of {}: {} Save them or cancel.",
                    state.display_name,
                    why.log_reason()
                ));
                app.ui_state.remove_dialog = Some(state);
                app.refresh_panel_ctx();
                return iced::Task::none();
            }
            // Discard drops the drafts with the rest of the edits.
            app.document_view
                .drafts
                .retain_sheets(|sheet| !path_is_under(sheet, &state.target_path, fold));
            let under = |sheet: &std::path::Path| path_is_under(sheet, &state.target_path, fold);
            app.drop_note_drafts_where(&under);
            app.drop_zone_drafts_where(&under);
            let mut tasks: Vec<iced::Task<Message>> = docs
                .iter()
                .flat_map(|p| app.close_tabs_of_removed(p, fold))
                .collect();
            tasks.push(app.apply_remove(&state, RemoveChoice::ExcludeFromProject));
            app.discard_unsaved_edits(&docs, &state.display_name, fold);
            tasks.push(app.autosave_sweep());
            // The discard was logged after `apply_remove` refreshed the panels.
            app.refresh_panel_ctx();
            iced::Task::batch(tasks)
        }
    }
}

fn exclude_save_paths(app: &Signex, docs: &[std::path::PathBuf]) -> Vec<std::path::PathBuf> {
    let mut paths: Vec<std::path::PathBuf> = docs
        .iter()
        .flat_map(|doc| {
            app.document_state
                .held_spellings(doc, app.identity_decision(doc).fold)
        })
        .collect();
    paths.sort();
    paths.dedup();
    paths
}

fn exclude_still_allowed(app: &mut Signex, taken: &RemoveDialogState) -> Option<RemoveDialogState> {
    let Some(state) = app.repointed_dialog(taken) else {
        app.refresh_panel_ctx();
        return None;
    };
    if app.refuse_remove(&state, crate::app::RemoveChoice::ExcludeFromProject) {
        app.refresh_panel_ctx();
        return None;
    }
    Some(state)
}

fn exclude_after_save(app: &mut Signex, ticket: u64) -> iced::Task<Message> {
    use crate::app::RemoveChoice;
    let Some(dialog) = app.ui_state.exclude_saves.take(ticket) else {
        return iced::Task::none();
    };
    let Some(state) = app.exclude_still_allowed(&dialog) else {
        return iced::Task::none();
    };
    // Edited while the writes ran: ask again rather than lose the edit.
    let fold = app.dialog_fold(&state);
    if !app.unsaved_documents(&state.target_path, fold).is_empty() {
        crate::diagnostics::log_warning(format!(
            "Exclude from Project: {} was edited while it was saved, so it was not excluded",
            state.display_name
        ));
        app.reopen_exclude_prompt(state);
        return iced::Task::none();
    }
    app.apply_remove(&state, RemoveChoice::ExcludeFromProject)
}

fn reopen_held_exclude_prompt(app: &mut Signex, ticket: u64) -> Option<String> {
    let dialog = app.ui_state.exclude_saves.take(ticket)?;
    let name = dialog.display_name.clone();
    app.reopen_exclude_prompt(dialog);
    Some(name)
}

fn reopen_exclude_prompt(app: &mut Signex, dialog: RemoveDialogState) {
    if app.ui_state.remove_dialog.is_none() {
        app.ui_state.remove_dialog = Some(dialog);
    }
    app.refresh_panel_ctx();
}

fn discard_unsaved_edits(
    app: &mut Signex,
    docs: &[std::path::PathBuf],
    display_name: &str,
    fold: CaseFold,
) {
    let keys: std::collections::HashSet<String> =
        docs.iter().map(|p| path_key_with(p, fold)).collect();
    let is_discarded = |p: &std::path::Path| keys.contains(&path_key_with(p, fold));
    drop_gone_documents(app, &is_discarded);
    app.document_state.discard_documents_where(is_discarded);
    crate::diagnostics::log_warning(format!(
        "Excluded {display_name} from the project: discarded {} unsaved document(s)",
        docs.len()
    ));
}

/// Drop what every kind holds for the files `is_gone` names, once they were
/// deleted, or excluded with their edits discarded, and their tabs closed.
/// The caller clears the dirty marks.
pub(super) fn drop_gone_documents(app: &mut Signex, is_gone: PathTest<'_>) {
    let notebooks: Vec<_> = app.document_state.notebooks.keys().copied().collect();
    let doc = &mut app.document_state;
    for kind in document_kinds() {
        kind.drop_gone(doc, is_gone);
    }
    // The tab's side of a diagram or notebook holds discarded text too: a
    // Properties value still being typed, the last compiled pages.
    app.document_view.block_diagrams.retain(|p, _| !is_gone(p));
    for id in notebooks {
        if !app.document_state.notebooks.contains_key(&id) {
            app.ui_state.notebook_tabs.remove(&id);
        }
    }
}
