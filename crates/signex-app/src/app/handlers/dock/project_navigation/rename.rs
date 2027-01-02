//! Rename flows for the project-navigation dock: the dialog, the checks that
//! need only in-memory state, and the start of the move.
//!
//! The `fs::rename` runs on a worker (#859); `rename_apply` re-keys what knew
//! the old path when it reports back. Until then the path is registered in
//! `pending_path_ops`, which refuses saves, opens and second moves of it.

use super::*;
use crate::app::state::file_rename::{
    CheckedRename, PlacedElsewhere, RenameAnswers, RenameQuestion, RenameRefusal,
};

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

    /// Open the rename modal seeded with the project name (the `.snxprj`
    /// file stem). On submit, [`submit_file_rename`] sees
    /// `is_project_rename = true` and renames the project (see `project_rename`).
    /// Returns the field focus of [`Self::open_rename_dialog`].
    pub(crate) fn open_project_rename_dialog(
        &mut self,
        tree_path: Vec<usize>,
    ) -> iced::Task<Message> {
        open_project_rename_dialog(self, tree_path)
    }

    pub(crate) fn handle_rename_submit(&mut self) -> iced::Task<Message> {
        submit_file_rename(self)
    }

    pub(super) fn set_rename_error(&mut self, msg: &str) {
        set_rename_error(self, msg)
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
        .and_then(|d| app.document_state.rename_name_clash(&d.question()));
    if let Some(dialog) = app.ui_state.rename_dialog.as_mut() {
        dialog.name_clash = clash;
    }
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

/// Rename was confirmed: the core checks it, and the move starts.
fn submit_file_rename(app: &mut Signex) -> iced::Task<Message> {
    let Some(mut state) = app.ui_state.rename_dialog.clone() else {
        return iced::Task::none();
    };
    // The name is taken by a file the Model knows: the dialog already says
    // so and withholds Rename; Enter in the field is refused the same way.
    if state.name_clash.is_some() {
        return iced::Task::none();
    }
    if !app.repoint_dialog_tree_path(state.project_id, &mut state.tree_path) {
        crate::diagnostics::log_warning(format!(
            "Rename of {} cancelled: its project was closed while the dialog was open.",
            state.target_path.display()
        ));
        app.set_rename_error("The project was closed while this dialog was open.");
        return iced::Task::none();
    }
    // Every rename here rewrites the project file (its entry, or the file
    // itself): a held one refuses it before anything moves (#3076).
    if let Some(line) = app.refuse_if_project_at_leased(state.tree_path.first().copied()) {
        app.set_rename_error(&line);
        return iced::Task::none();
    }
    if state.is_project_rename {
        return app.handle_project_rename_submit(&state);
    }
    let (to, new_name, plan) = match check_file_rename(app, &state) {
        Ok(CheckedRename::SameName) => {
            app.ui_state.rename_dialog = None;
            return iced::Task::none();
        }
        Ok(CheckedRename::Library(to)) => return app.begin_library_rename(&state, to),
        Ok(CheckedRename::File { to, new_name, plan }) => (to, new_name, plan),
        Err(refusal) => {
            report_rename_refusal(app, &state, refusal);
            return iced::Task::none();
        }
    };
    // A parent an extension's lease hook holds would refuse the re-point
    // after the file moved (#3076).
    if let Some(line) = app.refuse_rename_of_held_parents(&plan) {
        app.set_rename_error(&line);
        return iced::Task::none();
    }
    let kind = crate::app::path_ops::FileRenameKind::Document(plan);
    super::rename_start::start_file_rename(app, &state, to, new_name, kind)
}

/// The core's check of the rename `dialog` asks for, with what only the
/// shell can answer.
fn check_file_rename(
    app: &Signex,
    dialog: &crate::app::RenameDialogState,
) -> Result<CheckedRename, RenameRefusal> {
    let file = dialog.target_path.as_path();
    let answers = RenameAnswers {
        moved_away: &|file| folder_moved_away(app, file),
        history_missing: &|file| app.library.history_missing_library_touching(file),
        references: &|row, name| app.plan_reference_rewrites(row, file, name),
        placed_elsewhere: &|owner| {
            let users = app.sheet_users(file, owner);
            PlacedElsewhere {
                parents: users.parents,
                unknown: users.unknown,
            }
        },
    };
    app.document_state
        .check_file_rename(&dialog.question(), &answers)
}

/// Say why the rename `dialog` asks for does not start.
fn report_rename_refusal(
    app: &mut Signex,
    dialog: &crate::app::RenameDialogState,
    refusal: RenameRefusal,
) {
    match refusal {
        RenameRefusal::Said(why) => app.set_rename_error(&why),
        RenameRefusal::Logged { shown, log } => {
            crate::diagnostics::log_warning(log);
            app.set_rename_error(&shown);
        }
        RenameRefusal::HistoryMissing(library) => {
            let reason = app.history_missing_reason(&library);
            app.set_rename_error(&reason);
            crate::diagnostics::log_warning(format!(
                "[rename] refused: {library} is open read-only without its Git history"
            ));
            app.document_view.error_notice =
                Some(crate::app::state::ErrorNotice::history_missing(&library));
        }
        RenameRefusal::ReadOnlyProject => {
            let row = dialog.tree_path.first().copied();
            if let Some(why) = app.read_only_project_rename_refusal(row) {
                app.set_rename_error(&why);
            }
        }
        RenameRefusal::ReadOnlyParents(parents) => {
            let detail = super::sheet_references::read_only_parents_detail(&parents);
            crate::diagnostics::log_warning(format!(
                "Rename of {} refused. {}",
                dialog.target_path.display(),
                detail.render_en_us()
            ));
            app.document_view.error_notice = Some(crate::app::state::ErrorNotice::rename(detail));
            app.ui_state.rename_dialog = None;
        }
    }
}

fn set_rename_error(app: &mut Signex, msg: &str) {
    if let Some(d) = app.ui_state.rename_dialog.as_mut() {
        d.error = Some(msg.to_string());
    }
}

fn refuse_rename_while_project_saving(app: &mut Signex) {
    const REASON: &str = "The project file is still being saved; try again in a moment.";
    app.set_rename_error(REASON);
    crate::diagnostics::log_warning(format!("[rename] refused: {REASON}"));
}

impl crate::app::RenameDialogState {
    /// What the dialog asks the core for.
    pub(super) fn question(&self) -> RenameQuestion {
        RenameQuestion {
            file: self.target_path.clone(),
            project: self.project_id,
            row: self.tree_path.first().copied(),
            typed: self.buffer.clone(),
            is_project: self.is_project_rename,
        }
    }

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
