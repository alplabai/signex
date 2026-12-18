//! The Design Checklist tab (#1291, mockup row 206): a page tab of its
//! project, `<project> — Design Checklist`, that edits the checklist stored
//! in the `.snxprj`. Empty, it offers the templates (built in and the user's
//! own) and Import from another project; started, it shows the progress per
//! stage, the filter chips with their counts (Mine is the items the user
//! owns), the items grouped by stage with their state, owner, link and the
//! link's result, and the selected item's pane with its link card and
//! history. Every edit is one step of the project's General history and
//! marks the `.snxprj` dirty; nothing is written until Save. Run checks runs
//! the checks the items link to off the UI thread; a linked check that
//! passes shows "Check passes · Mark done" and the owner ticks it; one whose
//! run did not cover the whole design is incomplete, says why and offers no
//! Mark done, and a run's warnings are counted under the item. Rules:
//! `docs/DESIGN_CHECKLIST.md`. Catalog commands: `commands`, `templates`,
//! `transfer` and `links`.

mod bar;
mod columns;
mod commands;
mod detail;
mod empty;
mod history_view;
mod library_file;
mod link_card;
mod links;
mod run;
mod tab;
mod tab_state;
mod templates;
mod transfer;
mod view;
mod words;

#[cfg(test)]
mod library_tests;
#[cfg(test)]
mod link_tests;
#[cfg(test)]
mod narrow_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod transfer_tests;

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_engine::ProjectChecklistCommand;
use signex_types::project::{
    ChecklistField, ChecklistProblem, ChecklistStage, ChecklistTemplate, EditStamp, ItemState,
    NewChecklistItem, SavedTemplate, TemplateRef,
};

pub(crate) use commands::{
    project_add_checklist_item, project_remove_checklist_item, project_run_checklist,
    project_set_checklist_item, project_set_checklist_state, project_start_checklist,
};
pub use links::LinkLanded;
pub(crate) use links::project_open_checklist_link;
pub use templates::LibraryUse;
pub(crate) use templates::{
    project_checklist_templates, project_reset_checklist, project_save_checklist_template,
};
pub use transfer::Imported;
pub(crate) use transfer::{project_export_checklist_csv, project_import_checklist};

pub use tab_state::{
    ChecklistFilter, ChecklistNotice, ChecklistRun, ChecklistTabState, SavedTemplates,
};

use super::ProjectTabMsg;
use crate::app::agent::WaitingCommand;
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectMsg, Signex};
use crate::ignore::IgnoreResult;

/// Messages of the Design Checklist tab, under `ProjectTabMsg::Checklist`.
#[derive(Debug, Clone)]
pub enum ChecklistMsg {
    /// A template card clicked in the empty tab.
    TemplatePicked(TemplateRef),
    /// Start from template: the picked template's items, worded now.
    StartPressed,
    /// Add item: a new open item, selected for typing its title.
    AddPressed,
    FilterPicked(ChecklistFilter),
    SearchEdited(String),
    /// A row clicked: its item opens in the pane.
    ItemSelected(String),
    DetailClosed,
    /// A field as typed, not committed yet.
    FieldEdited {
        item: String,
        field: ChecklistField,
        text: String,
    },
    /// Enter in a field's box: commit what was typed.
    FieldSubmitted {
        item: String,
        field: ChecklistField,
    },
    StagePicked {
        item: String,
        stage: ChecklistStage,
    },
    /// Open or Done, or Mark done on a passing check.
    StatePicked {
        item: String,
        state: ItemState,
    },
    /// Waived…: the reason box opens.
    WaiveStarted {
        item: String,
    },
    ReasonEdited(String),
    /// Waive with the typed reason.
    WaiveSubmitted,
    Removed {
        item: String,
    },
    RunPressed,
    /// The link card's Run check: only this item's check.
    ItemRunPressed {
        item: String,
    },
    /// A run finished; `only` holds the run ids of a one-item run.
    RunFinished {
        run: Arc<ChecklistRun>,
        only: Option<Vec<String>>,
    },
    /// The bar's More menu opened or closed.
    MoreToggled,
    /// More ▸ Save as template…: the name box opens.
    SaveTemplateStarted,
    TemplateNameEdited(String),
    SaveTemplateCancelled,
    SaveTemplateSubmitted,
    /// The library file was written with the template `name`, or not.
    TemplateSaved {
        saved: Result<Vec<SavedTemplate>, String>,
        name: String,
        waiting: Option<WaitingCommand>,
    },
    /// The library file was read, for `then`.
    LibraryRead {
        read: Result<Vec<SavedTemplate>, String>,
        then: LibraryUse,
        waiting: Option<WaitingCommand>,
    },
    /// More ▸ Reset from template.
    ResetPressed,
    /// More ▸ Export CSV…: the save dialog opens.
    ExportPressed,
    ExportPicked(Option<PathBuf>),
    /// Import from another project…: the open dialog opens.
    ImportPressed,
    /// The picked project was read (`None`: the dialog was cancelled).
    ImportRead {
        read: Option<Result<Imported, ChecklistNotice>>,
        waiting: Option<WaitingCommand>,
    },
    /// The link card's Open, or a design object's link clicked: show what
    /// the link names.
    LinkOpenPressed {
        item: String,
    },
    /// The read of a document `project_open_checklist_link` opens was
    /// handled: its command is answered from the install.
    LinkOpenLanded(Box<LinkLanded>),
    /// "Link a design object or check…": the picker opens or closes.
    LinkPickerToggled {
        item: String,
    },
    LinkQueryEdited(String),
    /// A picker row clicked: the item links to `link` (its text form).
    LinkPicked {
        item: String,
        link: String,
    },
}

/// `msg` for the Design Checklist tab of `project_id`.
pub(super) fn message(project_id: ProjectId, msg: ChecklistMsg) -> Message {
    Message::Project(ProjectMsg::Tab(ProjectTabMsg::Checklist {
        project_id,
        msg,
    }))
}

impl Signex {
    /// The day and the editor an edit is stamped with: today by the host
    /// clock (`IoPorts::clock`), and the git identity once it is known.
    pub(super) fn checklist_stamp(&self) -> EditStamp {
        checklist_stamp(self)
    }

    /// Who "Mine" is: the git identity, empty until it is known.
    pub(super) fn checklist_user(&self) -> String {
        checklist_user(self)
    }

    pub(super) fn dispatch_checklist(
        &mut self,
        project_id: ProjectId,
        msg: ChecklistMsg,
    ) -> Task<Message> {
        dispatch_checklist(self, project_id, msg)
    }

    /// The tab's runs, menus, files and links.
    fn dispatch_checklist_more(
        &mut self,
        project_id: ProjectId,
        msg: ChecklistMsg,
    ) -> Task<Message> {
        dispatch_checklist_more(self, project_id, msg)
    }

    pub(super) fn checklist_tab(&mut self, project_id: ProjectId) -> &mut ChecklistTabState {
        checklist_tab(self, project_id)
    }

    /// The tab's state of `project_id`, when it has any.
    pub(super) fn checklist_tab_ref(&self, project_id: ProjectId) -> Option<&ChecklistTabState> {
        checklist_tab_ref(self, project_id)
    }

    /// The start of `template`, its items worded in the current language.
    pub(super) fn start_command(&self, template: ChecklistTemplate) -> ProjectChecklistCommand {
        start_command(self, template)
    }

    /// The items of the built-in `template`, worded in the current language.
    pub(super) fn template_items(&self, template: ChecklistTemplate) -> Vec<NewChecklistItem> {
        template_items(self, template)
    }

    /// Start from template: the picked one, Release review by default. A
    /// saved template is started from the list the tab read.
    fn start_from_tab(&mut self, project_id: ProjectId) {
        start_from_tab(self, project_id)
    }

    /// Add item: a new open item in the selected item's stage (else
    /// Schematic), titled "New item" and selected, so its title is typed next.
    fn add_item_from_tab(&mut self, project_id: ProjectId) {
        add_item_from_tab(self, project_id)
    }

    /// The stage of the selected item, else Schematic.
    fn selected_item_stage(&self, project_id: ProjectId) -> ChecklistStage {
        selected_item_stage(self, project_id)
    }

    fn commit_checklist_field(
        &mut self,
        project_id: ProjectId,
        item: String,
        field: ChecklistField,
        text: String,
    ) {
        commit_checklist_field(self, project_id, item, field, text)
    }

    /// Waive the item the reason box is for, with the typed reason. A blank
    /// reason is refused and the box stays.
    fn waive_from_tab(&mut self, project_id: ProjectId) {
        waive_from_tab(self, project_id)
    }

    /// Apply `command` from the tab and keep its refusal for the tab.
    pub(super) fn edit_checklist_from_tab(
        &mut self,
        project_id: ProjectId,
        command: &ProjectChecklistCommand,
    ) -> Result<bool, ChecklistProblem> {
        edit_checklist_from_tab(self, project_id, command)
    }

    /// Apply one checklist edit to the project's data as one step of its
    /// General history and mark the `.snxprj` dirty: the tab's and the
    /// catalog commands' one commit path. `Ok(false)` when nothing changed
    /// or the project is no longer loaded. Drafts are keyed by item id, so
    /// an edit keeps every other item's. A held project file (#3076) is a
    /// refusal, so the tab keeps what was typed and shows why.
    pub(crate) fn apply_project_checklist(
        &mut self,
        project_id: ProjectId,
        command: &ProjectChecklistCommand,
    ) -> Result<bool, ChecklistProblem> {
        let edit = crate::extension::EditKind::Edit;
        if let Some(line) = self.refuse_if_project_leased(project_id, edit) {
            return Err(ChecklistProblem::Held(line));
        }
        let document = &mut self.document_state;
        document.note_project_clean_state(project_id);
        let Some(project) = document.projects.iter_mut().find(|p| p.id == project_id) else {
            crate::diagnostics::log_warning(
                "Design Checklist: the project was closed; the edit was dropped",
            );
            return Ok(false);
        };
        let history = document.general_history.entry(project_id).or_default();
        if !history.apply_checklist(&mut project.data, command)? {
            return Ok(false);
        }
        document.sync_project_history_dirty(project_id, false);
        self.after_project_general_change(false);
        Ok(true)
    }
}

fn checklist_stamp(app: &Signex) -> EditStamp {
    let day = app.ui_state.io.clock.now().date_naive().to_string();
    let by = app.checklist_user();
    EditStamp::new(Some(day.as_str()), Some(by.as_str()))
}

fn checklist_user(app: &Signex) -> String {
    app.ui_state.validation_panels.identity.author()
}

fn dispatch_checklist(app: &mut Signex, project_id: ProjectId, msg: ChecklistMsg) -> Task<Message> {
    // A late message for a closed project must not recreate its state.
    if app.document_state.project_by_id(project_id).is_none() {
        return app.answer_closed_checklist_wait(msg);
    }
    match msg {
        ChecklistMsg::TemplatePicked(template) => {
            app.checklist_tab(project_id).template = Some(template);
        }
        ChecklistMsg::StartPressed => app.start_from_tab(project_id),
        ChecklistMsg::AddPressed => app.add_item_from_tab(project_id),
        ChecklistMsg::FilterPicked(filter) => app.checklist_tab(project_id).filter = filter,
        ChecklistMsg::SearchEdited(text) => app.checklist_tab(project_id).search = text,
        ChecklistMsg::ItemSelected(item) => {
            let tab = app.checklist_tab(project_id);
            tab.selected = Some(item);
            tab.waiving = None;
            tab.link_picker = None;
            tab.problem = None;
        }
        ChecklistMsg::DetailClosed => {
            let tab = app.checklist_tab(project_id);
            tab.selected = None;
            tab.waiving = None;
            tab.link_picker = None;
        }
        ChecklistMsg::FieldEdited { item, field, text } => {
            let tab = app.checklist_tab(project_id);
            tab.drafts.insert((item, field), text);
            tab.problem = None;
        }
        ChecklistMsg::FieldSubmitted { item, field } => {
            let key = (item, field);
            let Some(text) = app.checklist_tab(project_id).drafts.get(&key).cloned() else {
                return Task::none();
            };
            let (item, field) = key;
            app.commit_checklist_field(project_id, item, field, text);
        }
        ChecklistMsg::StagePicked { item, stage } => {
            let text = stage.key().to_string();
            app.commit_checklist_field(project_id, item, ChecklistField::Stage, text);
        }
        ChecklistMsg::StatePicked { item, state } => {
            let command = ProjectChecklistCommand::SetState {
                item,
                state,
                reason: None,
                stamp: app.checklist_stamp(),
            };
            app.checklist_tab(project_id).waiving = None;
            app.edit_checklist_from_tab(project_id, &command)
                .ignore("the refusal is kept in the tab and shown there");
        }
        ChecklistMsg::WaiveStarted { item } => {
            app.checklist_tab(project_id).waiving = Some((item, String::new()));
        }
        ChecklistMsg::ReasonEdited(text) => {
            let tab = app.checklist_tab(project_id);
            if let Some((_, reason)) = tab.waiving.as_mut() {
                *reason = text;
            }
            tab.problem = None;
        }
        ChecklistMsg::WaiveSubmitted => app.waive_from_tab(project_id),
        ChecklistMsg::Removed { item } => {
            let command = ProjectChecklistCommand::RemoveItem { item };
            if app.edit_checklist_from_tab(project_id, &command).is_ok() {
                let tab = app.checklist_tab(project_id);
                tab.selected = None;
                tab.waiving = None;
                tab.link_picker = None;
            }
        }
        other => return app.dispatch_checklist_more(project_id, other),
    }
    Task::none()
}

fn dispatch_checklist_more(
    app: &mut Signex,
    project_id: ProjectId,
    msg: ChecklistMsg,
) -> Task<Message> {
    match msg {
        ChecklistMsg::RunPressed => app.run_checklist_in_tab(project_id, None),
        ChecklistMsg::ItemRunPressed { item } => app.run_checklist_in_tab(project_id, Some(item)),
        ChecklistMsg::RunFinished { run, only } => {
            app.checklist_run_finished(project_id, run, only);
            Task::none()
        }
        ChecklistMsg::MoreToggled => {
            let tab = app.checklist_tab(project_id);
            tab.more_open = !tab.more_open;
            Task::none()
        }
        ChecklistMsg::SaveTemplateStarted => {
            app.start_template_name(project_id);
            Task::none()
        }
        ChecklistMsg::TemplateNameEdited(text) => {
            if let Some(name) = app.checklist_tab(project_id).template_name.as_mut() {
                *name = text;
            }
            Task::none()
        }
        ChecklistMsg::SaveTemplateCancelled => {
            app.checklist_tab(project_id).template_name = None;
            Task::none()
        }
        ChecklistMsg::SaveTemplateSubmitted => app.save_template_from_tab(project_id),
        ChecklistMsg::TemplateSaved {
            saved,
            name,
            waiting,
        } => app.checklist_template_saved(project_id, saved, name, waiting),
        ChecklistMsg::LibraryRead {
            read,
            then,
            waiting,
        } => app.checklist_library_read(project_id, read, then, waiting),
        ChecklistMsg::ResetPressed => {
            app.reset_from_tab(project_id);
            Task::none()
        }
        ChecklistMsg::ExportPressed => app.export_csv_dialog(project_id),
        ChecklistMsg::ExportPicked(path) => match path {
            Some(path) => app.write_checklist_csv(project_id, path),
            None => Task::none(),
        },
        ChecklistMsg::ImportPressed => app.import_dialog(project_id),
        ChecklistMsg::ImportRead { read, waiting } => match read {
            Some(read) => app.checklist_import_read(project_id, read, waiting),
            None => Task::none(),
        },
        ChecklistMsg::LinkOpenPressed { item } => app.open_checklist_link(project_id, &item).task,
        ChecklistMsg::LinkOpenLanded(landed) => app.checklist_link_landed(*landed),
        ChecklistMsg::LinkPickerToggled { item } => {
            let tab = app.checklist_tab(project_id);
            let open = tab.link_picker.as_deref() == Some(item.as_str());
            tab.link_picker = (!open).then_some(item);
            tab.link_query.clear();
            Task::none()
        }
        ChecklistMsg::LinkQueryEdited(text) => {
            app.checklist_tab(project_id).link_query = text;
            Task::none()
        }
        ChecklistMsg::LinkPicked { item, link } => {
            app.checklist_tab(project_id).link_picker = None;
            app.commit_checklist_field(project_id, item, ChecklistField::Link, link);
            Task::none()
        }
        // The edits above route here only by a router mistake.
        ChecklistMsg::TemplatePicked(_)
        | ChecklistMsg::StartPressed
        | ChecklistMsg::AddPressed
        | ChecklistMsg::FilterPicked(_)
        | ChecklistMsg::SearchEdited(_)
        | ChecklistMsg::ItemSelected(_)
        | ChecklistMsg::DetailClosed
        | ChecklistMsg::FieldEdited { .. }
        | ChecklistMsg::FieldSubmitted { .. }
        | ChecklistMsg::StagePicked { .. }
        | ChecklistMsg::StatePicked { .. }
        | ChecklistMsg::WaiveStarted { .. }
        | ChecklistMsg::ReasonEdited(_)
        | ChecklistMsg::WaiveSubmitted
        | ChecklistMsg::Removed { .. } => Task::none(),
    }
}

fn checklist_tab(app: &mut Signex, project_id: ProjectId) -> &mut ChecklistTabState {
    &mut app
        .document_view
        .project_tabs
        .entry(project_id)
        .or_default()
        .checklist
}

fn checklist_tab_ref(app: &Signex, project_id: ProjectId) -> Option<&ChecklistTabState> {
    app.document_view
        .project_tabs
        .get(&project_id)
        .map(|tab| &tab.checklist)
}

fn start_command(app: &Signex, template: ChecklistTemplate) -> ProjectChecklistCommand {
    ProjectChecklistCommand::Start {
        template: Some(template.key().to_string()),
        items: app.template_items(template),
        stamp: app.checklist_stamp(),
    }
}

fn template_items(app: &Signex, template: ChecklistTemplate) -> Vec<NewChecklistItem> {
    let i18n = &app.ui_state.i18n;
    template
        .items()
        .iter()
        .map(|item| NewChecklistItem {
            stage: item.stage,
            title: signex_i18n::t!(i18n, words::template_item_words(item.key)).to_string(),
            link: item.link.map(|link| link.to_link()),
        })
        .collect()
}

fn start_from_tab(app: &mut Signex, project_id: ProjectId) {
    let picked = app
        .checklist_tab(project_id)
        .template
        .clone()
        .unwrap_or(TemplateRef::Builtin(ChecklistTemplate::ReleaseReview));
    let command = match picked {
        TemplateRef::Builtin(template) => app.start_command(template),
        TemplateRef::Saved(name) => {
            let tab = app.checklist_tab(project_id);
            let Some(saved) = tab.saved.list().iter().find(|t| t.name == name).cloned() else {
                tab.problem = Some(ChecklistProblem::UnknownSavedTemplate(name));
                return;
            };
            app.saved_start_command(&saved)
        }
    };
    app.edit_checklist_from_tab(project_id, &command)
        .ignore("the refusal is kept in the tab and shown there");
}

fn add_item_from_tab(app: &mut Signex, project_id: ProjectId) {
    let stage = app.selected_item_stage(project_id);
    let title = signex_i18n::t!(app.ui_state.i18n, signex_i18n::ids::CHECKLIST_NEW_ITEM);
    let command = ProjectChecklistCommand::AddItem {
        stage: stage.key().to_string(),
        title: title.to_string(),
        stamp: app.checklist_stamp(),
    };
    if app.edit_checklist_from_tab(project_id, &command).is_ok() {
        let added = app
            .document_state
            .project_by_id(project_id)
            .and_then(|project| project.data.design_checklist().ok().flatten())
            .and_then(|checklist| checklist.items.last().map(|item| item.id.clone()));
        let tab = app.checklist_tab(project_id);
        tab.selected = added;
        tab.waiving = None;
    }
}

fn selected_item_stage(app: &Signex, project_id: ProjectId) -> ChecklistStage {
    let selected = app
        .checklist_tab_ref(project_id)
        .and_then(|tab| tab.selected.clone());
    app.document_state
        .project_by_id(project_id)
        .and_then(|project| project.data.design_checklist().ok().flatten())
        .zip(selected)
        .and_then(|(checklist, id)| checklist.item(&id).map(|item| item.stage))
        .unwrap_or(ChecklistStage::Schematic)
}

fn commit_checklist_field(
    app: &mut Signex,
    project_id: ProjectId,
    item: String,
    field: ChecklistField,
    text: String,
) {
    let command = ProjectChecklistCommand::SetField {
        item: item.clone(),
        field,
        text,
        stamp: app.checklist_stamp(),
    };
    if app.edit_checklist_from_tab(project_id, &command).is_ok() {
        app.checklist_tab(project_id).drafts.remove(&(item, field));
    }
}

fn waive_from_tab(app: &mut Signex, project_id: ProjectId) {
    let Some((item, reason)) = app.checklist_tab(project_id).waiving.clone() else {
        return;
    };
    let command = ProjectChecklistCommand::SetState {
        item,
        state: ItemState::Waived,
        reason: Some(reason),
        stamp: app.checklist_stamp(),
    };
    if app.edit_checklist_from_tab(project_id, &command).is_ok() {
        app.checklist_tab(project_id).waiving = None;
    }
}

fn edit_checklist_from_tab(
    app: &mut Signex,
    project_id: ProjectId,
    command: &ProjectChecklistCommand,
) -> Result<bool, ChecklistProblem> {
    let outcome = app.apply_project_checklist(project_id, command);
    let tab = app.checklist_tab(project_id);
    tab.problem = outcome.as_ref().err().cloned();
    tab.notice = None;
    outcome
}
