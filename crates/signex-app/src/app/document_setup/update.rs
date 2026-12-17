//! Opening the New PCB / New Schematic dialog, its edits, Create and Cancel.

use iced::Task;
use signex_i18n::{ids, t};
use signex_types::project::ResolvedSetup;

use super::{DocumentSetupMsg, DocumentSetupState, SetupKind};
use crate::app::design_reuse::picker::list_templates_task;
use crate::app::design_reuse::{PickerOwner, TemplateFor, TemplatePicker};
use crate::app::new_project::{
    NewProjectMsg, NewProjectState, ProfileStored, ProfileTarget, store_profile,
};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

impl Signex {
    /// The project's setup as a dialog or command starts from it. A default
    /// profile the user no longer has is said in Messages once per profile
    /// per session, by the name it had when removed this session; the stored
    /// values are used.
    pub(crate) fn resolved_project_setup(&mut self, project: ProjectId) -> Option<ResolvedSetup> {
        let loaded = self.document_state.project_by_id(project)?;
        let resolved = super::new_document_setup(&loaded.data, &self.document_state.setup_profiles);
        // Copied so the borrow of `loaded` ends before the warned set is written.
        let project_name = loaded.data.name.clone();
        let ui = &self.ui_state;
        let docs = &mut self.document_state;
        if let Some(missing) = &resolved.missing_profile
            && docs.missing_profiles_warned.insert(missing.clone())
        {
            let project = project_name.as_str();
            let note = match docs.removed_profile_names.get(missing) {
                Some(name) => t!(
                    ui.i18n,
                    ids::SETUP_PROFILE_MISSING,
                    "profile" => name.as_str(),
                    "project" => project
                ),
                None => t!(ui.i18n, ids::SETUP_PROFILE_MISSING_UNKNOWN, "project" => project),
            };
            crate::diagnostics::log_warning(note.into_string());
        }
        Some(resolved)
    }

    /// After every update: a setup dialog whose project was closed closes
    /// too, with a note; nothing is made.
    pub(crate) fn drop_document_setup_of_closed_project(&mut self) {
        let Some(state) = self.ui_state.document_setup.as_ref() else {
            return;
        };
        if self.document_state.project_by_id(state.project).is_some() {
            return;
        }
        let name = state.project_name.clone();
        self.ui_state.document_setup = None;
        crate::diagnostics::log_info(
            t!(self.ui_state.i18n, ids::SETUP_PROJECT_CLOSED, "project" => name).into_string(),
        );
    }

    /// New PCB or New Schematic for `project`, else the project in view:
    /// open the setup dialog, prefilled from the project. Nothing is made or
    /// written. A project that already has a board refuses New PCB here.
    pub(crate) fn open_document_setup(
        &mut self,
        kind: SetupKind,
        project: Option<ProjectId>,
    ) -> Task<Message> {
        self.interaction_state.context_menu = None;
        let Some(project) = project.or_else(|| self.project_in_view()) else {
            match kind {
                SetupKind::Pcb => self.refuse_new_pcb(ids::NEW_PCB_NO_PROJECT.into()),
                SetupKind::Sheet => crate::diagnostics::log_warning(
                    t!(self.ui_state.i18n, ids::SETUP_SHEET_NO_PROJECT).into_string(),
                ),
            }
            return Task::none();
        };
        let Some(loaded) = self.document_state.project_by_id(project) else {
            return Task::none();
        };
        if kind == SetupKind::Pcb {
            // A board already open (or opening) refuses before the dialog;
            // a file on disk is checked after Create, off the update thread.
            let named = Self::project_board(loaded);
            let path = named
                .clone()
                .unwrap_or_else(|| crate::app::update_pcb::new_board_path(&loaded.path));
            if self.document_state.holds_pcb(&path) || self.is_board_opening(&path) {
                self.refuse_new_pcb_taken(&path, named.is_some());
                return Task::none();
            }
        }
        let project_name = loaded.data.name.clone();
        let project_had_designators = loaded.data.designator_standard().is_some();
        let saved = super::has_saved_setup(&loaded.data.project_defaults, kind);
        let Some(resolved) = self.resolved_project_setup(project) else {
            return Task::none();
        };
        let project_setup = saved.then(|| resolved.setup.clone());
        let mut draft = NewProjectState::of_setup(resolved.setup);
        draft.customize_open = true;
        self.ui_state.document_setup = Some(Box::new(DocumentSetupState {
            kind,
            project,
            project_name,
            draft,
            project_had_designators,
            designators_picked: false,
            profile_picked: false,
            project_setup,
            other_profile_open: false,
            templates: None,
        }));
        Task::none()
    }

    /// Add New ▸ Schematic from template... (mockup row 216): the New
    /// Schematic dialog with the sheet template cards of the project and
    /// the library, read off the update thread. Nothing is written until
    /// Create.
    pub(crate) fn open_sheet_template_setup(&mut self, project: ProjectId) -> Task<Message> {
        let opened = self.open_document_setup(SetupKind::Sheet, Some(project));
        let target = TemplateFor::Sheet;
        let roots = self.template_roots(target, Some(project));
        let Some(state) = self.ui_state.document_setup.as_mut() else {
            return opened;
        };
        let mut picker = TemplatePicker::new(target);
        // Counted, so Save current as template… knows when its read landed.
        picker.read_started();
        state.templates = Some(picker);
        let listed = list_templates_task(roots, target, |msg| {
            Message::from(DocumentSetupMsg::Template(msg))
        });
        Task::batch([opened, listed])
    }

    pub(crate) fn dispatch_document_setup_message(
        &mut self,
        msg: DocumentSetupMsg,
    ) -> Task<Message> {
        match msg {
            DocumentSetupMsg::OpenRequested { kind, project } => {
                self.open_document_setup(kind, project)
            }
            DocumentSetupMsg::CancelRequested
            | DocumentSetupMsg::Setup(NewProjectMsg::CancelRequested) => {
                self.ui_state.document_setup = None;
                Task::none()
            }
            DocumentSetupMsg::OtherProfileToggled => {
                self.toggle_other_profile();
                Task::none()
            }
            DocumentSetupMsg::Template(msg) => {
                self.template_picker_message(PickerOwner::DocumentSetup, msg)
            }
            DocumentSetupMsg::TemplateSheetMade {
                project,
                result,
                designators,
            } => {
                self.template_sheet_made(project, result, designators);
                Task::none()
            }
            // Enter in an open Rename field renames; it never creates.
            DocumentSetupMsg::SubmitRequested
            | DocumentSetupMsg::Setup(NewProjectMsg::SubmitRequested)
                if self
                    .ui_state
                    .document_setup
                    .as_ref()
                    .is_some_and(|s| s.draft.renaming.is_some()) =>
            {
                self.edit_document_setup(NewProjectMsg::ProfileRenameConfirmed)
            }
            DocumentSetupMsg::SubmitRequested
            | DocumentSetupMsg::Setup(NewProjectMsg::SubmitRequested) => {
                self.create_from_document_setup()
            }
            DocumentSetupMsg::Setup(NewProjectMsg::ImportRequested) => {
                crate::app::new_project::import_rule_file(
                    &self.ui_state.io.picker,
                    &self.ui_state.i18n,
                    |msg| Message::from(DocumentSetupMsg::Setup(msg)),
                )
            }
            DocumentSetupMsg::Setup(edit) => self.edit_document_setup(edit),
        }
    }

    /// The edits the setup dialog offers; the New Project fields it has not
    /// (name, location, folder, target check, the Customize fold) do nothing.
    fn edit_document_setup(&mut self, edit: NewProjectMsg) -> Task<Message> {
        use NewProjectMsg as M;
        match edit {
            M::Preview(preview) => match self.ui_state.document_setup.as_mut() {
                Some(state) => state
                    .draft
                    .act_on_preview(preview)
                    .map(|msg| Message::from(DocumentSetupMsg::Setup(NewProjectMsg::Preview(msg)))),
                None => Task::none(),
            },
            M::ProfilePicked(_)
            | M::UserProfilePicked(_)
            | M::FabPicked(_)
            | M::RulesFileRead(_)
            | M::DropdownToggled(_)
            | M::LayersStepped(_)
            | M::RuleEdited(..)
            | M::SheetSizePicked(_)
            | M::SheetOrientationPicked(_)
            | M::TitleBlockPicked(_)
            | M::DesignatorsPicked(_)
            | M::SaveProfileOpened
            | M::SaveProfileNameEdited(_)
            | M::SaveProfileConfirmed
            | M::SaveProfileCancelled
            | M::UserProfileRemoveRequested(_)
            | M::UserProfileRemoveConfirmed
            | M::UserProfileRemoveCancelled
            | M::CardHovered { .. }
            | M::CardLayersStepped(..)
            | M::ProfileMenuToggled(_)
            | M::ProfileEditRequested(_)
            | M::ProfileEditSaved
            | M::ProfileEditCancelled
            | M::ProfileResetRequested(_)
            | M::ProfileDuplicateRequested { .. }
            | M::ProfileRenameRequested(_)
            | M::ProfileRenameEdited(_)
            | M::ProfileRenameConfirmed
            | M::ProfileRenameCancelled => {
                let ui = &mut self.ui_state;
                let Some(state) = ui.document_setup.as_mut() else {
                    return Task::none();
                };
                match &edit {
                    M::DesignatorsPicked(_) => state.designators_picked = true,
                    M::UserProfilePicked(_) => state.profile_picked = true,
                    M::ProfileEditRequested(ProfileTarget::Saved(_)) => state.profile_picked = true,
                    _ => {}
                }
                let project = state.project;
                let users = &mut self.document_state.setup_profiles;
                match store_profile(&mut state.draft, users, &edit) {
                    ProfileStored::NotAStore => {
                        state.draft.apply_setup(edit, users);
                        Task::none()
                    }
                    // Removing this project's default profile un-names it, as
                    // the Project tab does.
                    ProfileStored::Removed { profile, at } => {
                        self.clear_removed_default_profile(project, &profile.id);
                        self.after_profile_store(ProfileStored::Removed { profile, at })
                    }
                    stored => self.after_profile_store(stored),
                }
            }
            M::NameEdited(_)
            | M::LocationEdited(_)
            | M::BrowseRequested
            | M::LocationPicked(_)
            | M::MakeFolderToggled(_)
            | M::CustomizeToggled
            | M::ImportRequested
            | M::TargetChecked { .. }
            | M::StartFromPicked(_)
            | M::Template(_)
            | M::SubmitRequested
            | M::Step(_)
            | M::CancelRequested => Task::none(),
        }
    }

    /// "Use another profile..." unfolds the cards under the summary row;
    /// "Keep project setup" folds them and takes the project's setup back
    /// (#2538).
    fn toggle_other_profile(&mut self) {
        let Some(state) = self.ui_state.document_setup.as_mut() else {
            return;
        };
        let Some(project_setup) = state.project_setup.clone() else {
            return;
        };
        state.other_profile_open = !state.other_profile_open;
        if !state.other_profile_open {
            state.draft.setup = project_setup;
            state.draft.refresh_drafts();
            state.draft.editing = None;
            state.draft.profile_menu = None;
            state.profile_picked = false;
        }
    }

    /// Create: close the dialog and make the document with the values shown.
    /// Ignored while a value is not valid.
    fn create_from_document_setup(&mut self) -> Task<Message> {
        let Some(state) = self.ui_state.document_setup.as_ref() else {
            return Task::none();
        };
        if !state.can_create() {
            return Task::none();
        }
        let Some(state) = self.ui_state.document_setup.take() else {
            return Task::none();
        };
        match state.kind {
            SetupKind::Pcb => {
                let setup = state.draft.setup;
                self.request_new_pcb(Some(state.project), Some(setup.pcb), setup.fab)
            }
            // From a template the sheet opens unsaved (mockup row 216); the
            // plain New Schematic asks where to save it.
            SetupKind::Sheet if state.picks_a_template() => {
                let choice = state.sheet_choice();
                self.make_sheet_from_template(state.project, choice)
            }
            SetupKind::Sheet => {
                let choice = state.sheet_choice();
                self.pick_new_schematic_path(state.project, choice)
            }
        }
    }
}
