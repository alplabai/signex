//! The New Project dialog's update: opening it, its edits, and Create.

use std::path::PathBuf;

use iced::Task;
use iced::widget::operation;

use super::state::NewProjectState;
use super::target::{TargetStatus, check_target};
use super::{NewProjectMsg, check_name};
use crate::app::handlers::dock::project_navigation::add_io::on_blocking_pool;
use crate::app::handlers::document_files::new_project::{NewProjectLayout, NewProjectPlan};
use crate::app::{Message, Signex};

/// Widget id of the name field, focused when the dialog opens.
pub(crate) static NAME_INPUT_ID: std::sync::LazyLock<iced::widget::Id> =
    std::sync::LazyLock::new(|| iced::widget::Id::new("signex.new_project.name"));

/// Name a fresh dialog offers.
pub(super) const SUGGESTED_NAME: &str = "Untitled";

impl Signex {
    /// Where a new project goes by default: beside the open project's folder,
    /// else `Signex` in the user's documents folder.
    pub(super) fn default_project_location(&self) -> String {
        let beside_open = self
            .document_state
            .active_project
            .and_then(|id| self.document_state.project_by_id(id))
            .and_then(|p| p.path.parent())
            .and_then(std::path::Path::parent)
            .map(PathBuf::from);
        let base = beside_open.or_else(|| {
            dirs::document_dir()
                .or_else(dirs::home_dir)
                .map(|d| d.join("Signex"))
        });
        base.map(|p| p.display().to_string()).unwrap_or_default()
    }

    /// File > New Project: open the setup dialog. Writes nothing.
    pub(crate) fn open_new_project_dialog(&mut self) -> Task<Message> {
        self.interaction_state.editing_text = None;
        self.interaction_state.context_menu = None;
        if self.ui_state.new_project.is_some() {
            // Already open: raise its window and focus the name field.
            return Task::batch([
                self.detached_window_of(crate::app::state::ModalId::NewProject)
                    .map_or_else(Task::none, iced::window::gain_focus),
                operation::focus(NAME_INPUT_ID.clone()),
            ]);
        }
        let mut state = NewProjectState::new(self.default_project_location());
        state.name = SUGGESTED_NAME.to_string();
        self.ui_state.new_project = Some(Box::new(state));
        self.refresh_new_project_steps();
        Task::batch([
            operation::focus(NAME_INPUT_ID.clone()),
            operation::text_input::select_all(NAME_INPUT_ID.clone()),
            self.recheck_new_project_target(),
        ])
    }

    /// The name field has focus and its text selected once the dialog's own
    /// window exists (the focus asked for at open time has no window yet).
    pub(crate) fn focus_new_project_name_once_open(
        &self,
        modal: crate::app::state::ModalId,
    ) -> Task<Message> {
        if modal != crate::app::state::ModalId::NewProject || self.ui_state.new_project.is_none() {
            return Task::none();
        }
        Task::batch([
            operation::focus(NAME_INPUT_ID.clone()),
            operation::text_input::select_all(NAME_INPUT_ID.clone()),
        ])
    }

    /// Ask the blocking pool whether the described project fits on disk.
    fn recheck_new_project_target(&mut self) -> Task<Message> {
        let Some(state) = self.ui_state.new_project.as_mut() else {
            return Task::none();
        };
        state.generation += 1;
        state.target = TargetStatus::Unchecked;
        // The name, location or folder choice changed: a reason given for
        // the old target no longer applies.
        state.create_error = None;
        if !state.wants_target_check() {
            return Task::none();
        }
        let generation = state.generation;
        let (name, location, make_folder) = (
            state.name.clone(),
            state.location.clone(),
            state.make_folder,
        );
        Task::perform(
            on_blocking_pool(move || Ok(check_target(&name, &location, make_folder))),
            move |result| {
                let status = result
                    .unwrap_or_else(|why| TargetStatus::Problem(super::TargetProblem::Other(why)));
                Message::from(NewProjectMsg::TargetChecked { generation, status })
            },
        )
    }

    /// Handle `msg`, then ask the step hooks again with the draft as it is
    /// now (#3889).
    pub(crate) fn dispatch_new_project_message(&mut self, msg: NewProjectMsg) -> Task<Message> {
        let task = self.apply_new_project_message(msg);
        self.refresh_new_project_steps();
        task
    }

    fn apply_new_project_message(&mut self, msg: NewProjectMsg) -> Task<Message> {
        use NewProjectMsg as M;
        if self.ui_state.new_project.is_none() && !matches!(msg, M::CancelRequested) {
            return Task::none();
        }
        match msg {
            M::NameEdited(name) => {
                self.with_new_project(|s| s.name = name);
                self.recheck_new_project_target()
            }
            M::LocationEdited(location) => {
                self.with_new_project(|s| s.location = location);
                self.recheck_new_project_target()
            }
            M::LocationPicked(Some(path)) => {
                self.with_new_project(|s| s.location = path.display().to_string());
                self.recheck_new_project_target()
            }
            M::LocationPicked(None) => Task::none(),
            M::BrowseRequested => self.browse_new_project_location(),
            M::MakeFolderToggled(on) => {
                self.with_new_project(|s| s.make_folder = on);
                self.recheck_new_project_target()
            }
            M::ImportRequested => {
                import_rule_file(&self.ui_state.io.picker, &self.ui_state.i18n, Message::from)
            }
            M::TargetChecked { generation, status } => {
                self.with_new_project(|s| {
                    if s.generation == generation {
                        s.target = status;
                    }
                });
                Task::none()
            }
            // Enter in an open Rename field renames; it never creates.
            M::SubmitRequested
                if self
                    .ui_state
                    .new_project
                    .as_ref()
                    .is_some_and(|s| s.renaming.is_some()) =>
            {
                self.dispatch_new_project_message(M::ProfileRenameConfirmed)
            }
            // With extension steps (#3073), Enter is Next until the last page.
            M::SubmitRequested => self.advance_new_project(),
            M::Step(step) => self.dispatch_new_project_step(step),
            // While Create writes, Cancel and Esc wait: the project would be
            // created and opened anyway.
            M::CancelRequested
                if self
                    .ui_state
                    .new_project
                    .as_ref()
                    .is_some_and(|s| s.creating.is_some()) =>
            {
                crate::diagnostics::log_info(
                    "New Project: cancel ignored, the project is still being created",
                );
                Task::none()
            }
            M::CancelRequested => self.cancel_new_project_dialog(),
            M::StartFromPicked(start_from) => self.pick_new_project_start(start_from),
            M::Template(msg) => {
                self.template_picker_message(crate::app::design_reuse::PickerOwner::NewProject, msg)
            }
            M::Preview(preview) => match self.ui_state.new_project.as_mut() {
                Some(state) => state
                    .act_on_preview(preview)
                    .map(|msg| Message::from(M::Preview(msg))),
                None => Task::none(),
            },
            setup => {
                let ui = &mut self.ui_state;
                let Some(state) = ui.new_project.as_mut() else {
                    return Task::none();
                };
                let users = &mut self.document_state.setup_profiles;
                match super::store_profile(state, users, &setup) {
                    super::ProfileStored::NotAStore => {
                        state.apply_setup(setup, users);
                        Task::none()
                    }
                    stored => self.after_profile_store(stored),
                }
            }
        }
    }

    /// Start from: Profile or Template. The library's project templates are
    /// read the first time Template shows (mockup row 216); nothing is
    /// written.
    fn pick_new_project_start(&mut self, start_from: super::StartFrom) -> Task<Message> {
        let Some(state) = self.ui_state.new_project.as_mut() else {
            return Task::none();
        };
        state.start_from = start_from;
        state.dropdown_open = false;
        if start_from != super::StartFrom::Template || state.templates.is_listed() {
            return Task::none();
        }
        // Counted, so Save current as template… knows when its read landed.
        state.templates.read_started();
        let target = crate::app::design_reuse::TemplateFor::Project;
        let roots = self.template_roots(target, None);
        crate::app::design_reuse::picker::list_templates_task(roots, target, |msg| {
            Message::from(NewProjectMsg::Template(msg))
        })
    }

    fn with_new_project(&mut self, edit: impl FnOnce(&mut NewProjectState)) {
        if let Some(state) = self.ui_state.new_project.as_mut() {
            edit(state);
        }
    }

    fn browse_new_project_location(&mut self) -> Task<Message> {
        let start = self
            .ui_state
            .new_project
            .as_deref()
            .and_then(NewProjectState::location_path);
        let base = self.ui_state.io.picker.dialog().title_in(
            &self.ui_state.i18n,
            signex_i18n::ids::DIALOG_NEW_PROJECT_PICK_LOCATION_TITLE,
        );
        Task::perform(
            async move {
                let mut dialog = base;
                if let Some(dir) = start.filter(|d| d.is_dir()) {
                    dialog = dialog.set_directory(dir);
                }
                dialog
                    .pick_folder()
                    .await
                    .map(crate::io_ports::FolderPick::into_path)
            },
            |picked| Message::from(NewProjectMsg::LocationPicked(picked)),
        )
    }

    /// Create: close the dialog and write the project off-thread. Ignored
    /// while Create is unavailable (an unchecked target, a bad value).
    pub(super) fn create_project_from_dialog(&mut self) -> Task<Message> {
        let Some(state) = self.ui_state.new_project.as_ref() else {
            return Task::none();
        };
        if !state.can_create() {
            return Task::none();
        }
        let (Some(location), Ok(name)) = (state.location_path(), check_name(&state.name)) else {
            return Task::none();
        };
        let layout = if state.make_folder {
            NewProjectLayout::NamedFolder
        } else {
            NewProjectLayout::InPlace
        };
        let plan = NewProjectPlan {
            layout,
            setup: Some(state.setup.clone()),
            // Start from: Template's picked card (mockup row 216); read
            // before anything is made, as `template=` is.
            template: state.chosen_template(),
            extension_data: state.steps.values.clone(),
        };
        let chosen = location.join(format!("{name}.snxprj"));
        // A Create that would not start says why in the dialog instead of
        // leaving it waiting.
        let refusal = if self.document_state.pending_opens.contains(&chosen) {
            Some(
                signex_i18n::t!(
                    self.ui_state.i18n,
                    signex_i18n::ids::DIALOG_NEW_PROJECT_ERR_CREATE_PENDING
                )
                .into_string(),
            )
        } else {
            crate::app::handlers::document_files::new_project::new_project_parts(&chosen)
                .err()
                .map(|e| format!("{e:#}"))
        };
        if let Some(why) = refusal {
            if let Some(state) = self.ui_state.new_project.as_mut() {
                state.create_error = Some(why);
            }
            return Task::none();
        }
        // The dialog stays open, its Create off, until the writes land: a
        // failure keeps the setup and shows why (`finish_dialog_create`).
        if let Some(state) = self.ui_state.new_project.as_mut() {
            state.creating = Some(chosen.clone());
            state.create_error = None;
        }
        match self.start_new_project(chosen, plan) {
            Ok(task) => task,
            Err(why) => {
                if let Some(state) = self.ui_state.new_project.as_mut() {
                    state.creating = None;
                    state.create_error = Some(why);
                }
                Task::none()
            }
        }
    }

    /// The writes of the dialog's Create landed. `None` when they failed and
    /// were the dialog's: it stays open with the reason, and the caller
    /// raises no error card. On success the dialog closes, and the task
    /// tells the steps' extensions the project's path (#3889); for writes
    /// that were not the dialog's it does nothing.
    pub(crate) fn finish_dialog_create(
        &mut self,
        path: &std::path::Path,
        result: &Result<PathBuf, String>,
    ) -> Option<Task<Message>> {
        let Some(state) = self.ui_state.new_project.as_mut() else {
            return Some(Task::none());
        };
        if state.creating.as_deref() != Some(path) {
            return Some(Task::none());
        }
        state.creating = None;
        match result {
            Ok(project) => {
                self.ui_state.new_project = None;
                let created = crate::extension::NewProjectClosed::Created {
                    project: project.clone(),
                };
                Some(self.extensions.new_project_closed(&created))
            }
            Err(why) => {
                state.create_error = Some(why.clone());
                crate::diagnostics::log_error(
                    "Failed to create new project",
                    &anyhow::anyhow!(why.clone()),
                );
                None
            }
        }
    }
}

/// Read a rule file and parse it. The read goes through the shell's capped
/// read (#3750): a pipe or device is refused without blocking, and a file
/// over the cap is the rule file's own TooLarge, wherever the cap falls in
/// its text.
pub(super) fn read_rule_file(
    path: &std::path::Path,
) -> Result<signex_types::project::RuleTemplate, super::RuleReadError> {
    use crate::app::state::untrusted_file::UntrustedRead;
    use signex_types::project::{MAX_RULE_FILE_BYTES, RuleFileError, RuleTemplate};
    let read_failed = |detail: String| super::RuleReadError::Read {
        path: path.display().to_string(),
        detail,
    };
    let bytes =
        crate::io_ports::read_capped(path, MAX_RULE_FILE_BYTES as u64).map_err(
            |why| match why {
                UntrustedRead::TooLarge { .. } => {
                    super::RuleReadError::File(RuleFileError::TooLarge(MAX_RULE_FILE_BYTES))
                }
                UntrustedRead::NotARegularFile => {
                    read_failed("it is not a regular file".to_string())
                }
                UntrustedRead::Io(error) => read_failed(error.to_string()),
            },
        )?;
    let text = String::from_utf8(bytes).map_err(|error| read_failed(error.to_string()))?;
    RuleTemplate::parse(&text).map_err(super::RuleReadError::File)
}

/// Import rules: pick a rule file and read it off the update thread. `wrap`
/// routes the result to the surface that asked (the dialog or the Project
/// tab).
pub(crate) fn import_rule_file(
    picker: &crate::io_ports::Picker,
    i18n: &signex_i18n::I18n,
    wrap: impl Fn(NewProjectMsg) -> Message + Send + 'static,
) -> Task<Message> {
    use signex_i18n::ids;
    let dialog = picker
        .dialog()
        .title_in(i18n, ids::DIALOG_NEW_PROJECT_PICK_RULES_TITLE)
        .filter_in(i18n, ids::DIALOG_NEW_PROJECT_PICK_RULES_FILTER, &["toml"]);
    Task::perform(
        async move {
            let path = dialog.pick_file().await?;
            let shown = path.display().to_string();
            let read = on_blocking_pool(move || Ok(read_rule_file(&path)))
                .await
                .unwrap_or_else(|detail| {
                    Err(super::RuleReadError::Read {
                        path: shown,
                        detail,
                    })
                });
            Some(read)
        },
        move |read| wrap(NewProjectMsg::RulesFileRead(read)),
    )
}
