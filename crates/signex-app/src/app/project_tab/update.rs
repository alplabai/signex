//! `update` for the Project tab: section switches, General edits, and
//! undo / redo of the General fields. The only mutation site of the tab.

use signex_engine::ProjectGeneralCommand;

use super::{ProjectSection, ProjectTabMsg};
use crate::app::Signex;
use crate::app::state::ProjectId;
use crate::extension::EditKind;

impl Signex {
    pub(crate) fn dispatch_project_tab_message(
        &mut self,
        msg: ProjectTabMsg,
    ) -> iced::Task<crate::app::Message> {
        dispatch_project_tab_message(self, msg)
    }

    pub(super) fn apply_project_tab_message(&mut self, msg: ProjectTabMsg) {
        apply_project_tab_message(self, msg)
    }

    /// True when the project's `schematic_design` section is unreadable, so
    /// an edit of it is refused; Messages says why (DECISIONS 2026-11-23).
    pub(crate) fn refuse_schematic_design_edit(&mut self, project_id: ProjectId) -> bool {
        refuse_schematic_design_edit(self, project_id)
    }

    /// Apply one section edit (#1689-#1693) to the project's data as one
    /// step of its General history and mark the `.snxprj` dirty. `Ok(false)`
    /// when nothing changed or the project is no longer loaded; a refused
    /// variant edit changes nothing.
    pub(crate) fn apply_project_section(
        &mut self,
        project_id: ProjectId,
        command: &signex_engine::ProjectSectionCommand,
    ) -> Result<bool, signex_types::project::VariantProblem> {
        if self
            .refuse_if_project_leased(project_id, EditKind::Edit)
            .is_some()
        {
            return Ok(false);
        }
        let document = &mut self.document_state;
        document.note_project_clean_state(project_id);
        let Some(project) = document.projects.iter_mut().find(|p| p.id == project_id) else {
            crate::diagnostics::log_warning(
                "Project tab: the project was closed; the edit was dropped",
            );
            return Ok(false);
        };
        let history = document.general_history.entry(project_id).or_default();
        if !history.apply_section(&mut project.data, command)? {
            return Ok(false);
        }
        document.sync_project_history_dirty(project_id, true);
        // The list order is a title block's Sheet N of M: redraw the sheets.
        let pages_moved = matches!(
            command,
            signex_engine::ProjectSectionCommand::MoveSheet { .. }
                | signex_engine::ProjectSectionCommand::PlaceSheet { .. }
        );
        self.after_project_general_change(pages_moved);
        let limit_set = matches!(
            command,
            signex_engine::ProjectSectionCommand::SetBoardCoordinateLimit { .. }
        );
        if limit_set {
            crate::app::board_limit_report::report_project_boards(self, project_id);
        }
        Ok(true)
    }

    /// End the General history's typing run: the next edit is its own step.
    pub(super) fn close_general_run(&mut self, project_id: ProjectId) {
        close_general_run(self, project_id)
    }

    /// Rename… in the General section: the same dialog and flow as the
    /// project tree's Rename, its name field focused. Not a document edit, so
    /// nothing is dirtied.
    fn open_project_rename_from_tab(
        &mut self,
        project_id: ProjectId,
    ) -> iced::Task<crate::app::Message> {
        open_project_rename_from_tab(self, project_id)
    }

    fn select_project_section(&mut self, project_id: ProjectId, section: ProjectSection) {
        select_project_section(self, project_id, section)
    }

    /// Apply one General edit to the project's data and mark the `.snxprj`
    /// dirty. An edit for a project that is no longer loaded is dropped.
    pub(crate) fn apply_project_general(
        &mut self,
        project_id: ProjectId,
        command: ProjectGeneralCommand,
    ) {
        if self
            .refuse_if_project_leased(project_id, EditKind::Edit)
            .is_some()
        {
            return;
        }
        let document = &mut self.document_state;
        // The cursor to undo back to is the state before the first edit.
        document.note_project_clean_state(project_id);
        let Some(project) = document.projects.iter_mut().find(|p| p.id == project_id) else {
            crate::diagnostics::log_warning(
                "Project tab: the project was closed; the edit was dropped",
            );
            return;
        };
        let history = document.general_history.entry(project_id).or_default();
        let defaults_before = project.data.schematic_defaults.clone();
        if history.apply(&mut project.data, command) {
            let defaults_moved = project.data.schematic_defaults != defaults_before;
            document.sync_project_history_dirty(project_id, true);
            self.after_project_general_change(defaults_moved);
        }
    }

    /// A General-history change landed: refresh the panel, and redraw every
    /// schematic window when the schematic defaults moved (#2026).
    pub(super) fn after_project_general_change(&mut self, defaults_moved: bool) {
        after_project_general_change(self, defaults_moved)
    }

    /// `(can_undo, can_redo)` of a Project tab's history.
    pub(crate) fn project_tab_history_available(&self, project_id: ProjectId) -> (bool, bool) {
        project_tab_history_available(self, project_id)
    }

    /// Ctrl+Z / Ctrl+Y in a Project tab. Returns whether a step moved.
    pub(crate) fn step_project_tab_history(&mut self, project_id: ProjectId, undo: bool) -> bool {
        let kind = crate::app::document_lease::step_kind(undo);
        if self.refuse_if_project_leased(project_id, kind).is_some() {
            return false;
        }
        let document = &mut self.document_state;
        let document_view = &mut self.document_view;
        let Some(project) = document.projects.iter_mut().find(|p| p.id == project_id) else {
            return false;
        };
        let tab = document_view.project_tabs.get_mut(&project_id);
        let history = document.general_history.get_mut(&project_id);
        if tab.is_none() && history.is_none() {
            return false;
        }
        let defaults_before = project.data.schematic_defaults.clone();
        let pages_before = project.data.sheet_order();
        let rules_before = project.data.rules.clone();
        let requirements_before = project.data.requirements.clone();
        let fonts_before = project.data.project_fonts_raw().cloned();
        let moved = history.is_some_and(|history| {
            if undo {
                history.undo(&mut project.data)
            } else {
                history.redo(&mut project.data)
            }
        });
        // Redraw the sheets when their defaults or page numbers moved.
        let defaults_moved = project.data.schematic_defaults != defaults_before
            || project.data.sheet_order() != pages_before;
        // A fab tier step (#2311) puts the rules back too.
        let rules_moved = project.data.rules != rules_before;
        let fonts_moved = project.data.project_fonts_raw() != fonts_before.as_ref();
        // The boxes show the stored values again.
        if let Some(tab) = tab {
            tab.clear_drafts();
            // Requirement drafts are by id: only a stepped entry's go (#2547).
            tab.requirements
                .follow_step(&requirements_before, &project.data.requirements);
            tab.checklist.clear_drafts();
        }
        if moved {
            // Dirty unless the step landed back on the saved state.
            document.sync_project_history_dirty(project_id, true);
            // A step of the font list reads the files, as the edit did (#4383).
            if fonts_moved {
                document.owe_font_read(project_id);
            }
            if rules_moved {
                self.invalidate_pending_profile_update();
            }
            self.after_project_general_change(defaults_moved);
            // A toast of a step now undone closes (#3051).
            if let Some(history) = self.document_state.general_history.get(&project_id) {
                let position = history.position();
                self.ui_state.toasts.drop_undone(project_id, position);
            }
        }
        // A label opened on the old value must not write over the step.
        self.ui_state.project_preview.close_labels();
        moved
    }
}

fn dispatch_project_tab_message(
    app: &mut Signex,
    msg: ProjectTabMsg,
) -> iced::Task<crate::app::Message> {
    match msg {
        ProjectTabMsg::SetupEdited { project_id, msg } => {
            return app.edit_project_setup(project_id, msg);
        }
        ProjectTabMsg::Requirements { project_id, msg } => {
            return app.dispatch_requirements(project_id, msg);
        }
        ProjectTabMsg::Checklist { project_id, msg } => {
            return app.dispatch_checklist(project_id, msg);
        }
        ProjectTabMsg::ChecklistOpenRequested { project } => {
            return app.open_design_checklist(project);
        }
        ProjectTabMsg::Fonts { project_id, msg } => {
            return app.dispatch_project_fonts(project_id, msg);
        }
        ProjectTabMsg::AddSchematicRequested { project_id } => {
            return app.add_schematic_from_tab(project_id);
        }
        ProjectTabMsg::ErcDialogRequested { project_id } => {
            return app.open_erc_from_tab(project_id);
        }
        ProjectTabMsg::RenameRequested { project_id } => {
            return app.open_project_rename_from_tab(project_id);
        }
        ProjectTabMsg::EnableVersionControlRequested { project_id } => {
            return app.open_version_control_from_tab(project_id);
        }
        ProjectTabMsg::VariantPartsReadRequested { project_id } => {
            return app.read_variant_parts(project_id, true);
        }
        // The Variants row opens the Variant Manager tab (mockup row 32).
        ProjectTabMsg::SectionSelected {
            project_id,
            section: ProjectSection::Variants,
        } => return app.open_variant_manager_tab(project_id),
        ProjectTabMsg::VariantManager { project_id, msg } => {
            return app.dispatch_variant_manager(project_id, msg);
        }
        ProjectTabMsg::PreviewActed { project_id, msg } => {
            return app.act_on_project_preview(project_id, msg);
        }
        ProjectTabMsg::LibraryLocateRequested {
            project_id,
            missing,
        } => return app.pick_located_library(project_id, missing),
        ProjectTabMsg::LibraryLocatePicked {
            project_id,
            missing,
            picked,
        } => return app.finish_library_locate(project_id, &missing, picked),
        _ => {}
    }
    // A variant edit that changed the columns reads the parts again
    // (#1293), and so does a switch of the active variant, which a value
    // may evaluate (#3135).
    let parts_read = match &msg {
        ProjectTabMsg::NewVariantRequested { project_id }
        | ProjectTabMsg::VariantRenameSubmitted { project_id }
        | ProjectTabMsg::VariantRemoved { project_id, .. }
        | ProjectTabMsg::ActiveVariantPicked { project_id, .. } => Some((*project_id, false)),
        _ => None,
    };
    // Showing Version control reads the branch and last commit.
    let repo_read = match &msg {
        ProjectTabMsg::SectionSelected {
            project_id,
            section: ProjectSection::VersionControl,
        } => Some(*project_id),
        _ => None,
    };
    // Showing Fonts counts the texts by family for Used by (#3455).
    let uses_read = match &msg {
        ProjectTabMsg::SectionSelected {
            project_id,
            section: ProjectSection::Fonts,
        } => Some(*project_id),
        _ => None,
    };
    app.apply_project_tab_message(msg);
    if let Some(project_id) = repo_read {
        return app.read_project_repo(project_id);
    }
    if let Some(project_id) = uses_read {
        return app.read_font_uses(project_id);
    }
    match parts_read {
        Some((project_id, force)) => app.read_variant_parts(project_id, force),
        None => iced::Task::none(),
    }
}

fn apply_project_tab_message(app: &mut Signex, msg: ProjectTabMsg) {
    match msg {
        ProjectTabMsg::SectionSelected {
            project_id,
            section,
        } => app.select_project_section(project_id, section),
        ProjectTabMsg::DescriptionEdited { project_id, text } => {
            app.apply_project_general(project_id, ProjectGeneralCommand::SetDescription(text));
        }
        ProjectTabMsg::DesignatorStandardPicked {
            project_id,
            standard,
        } => {
            app.apply_project_general(
                project_id,
                ProjectGeneralCommand::SetDesignatorStandard(standard),
            );
        }
        ProjectTabMsg::ParameterEdited {
            project_id,
            name,
            value,
        } => {
            app.apply_project_general(
                project_id,
                ProjectGeneralCommand::SetParameter { name, value },
            );
        }
        ProjectTabMsg::ParameterSubmitted { project_id } => {
            app.report_project_variable_issues(project_id);
        }
        ProjectTabMsg::ParameterRemoved { project_id, name } => {
            app.close_general_run(project_id);
            app.apply_project_general(project_id, ProjectGeneralCommand::RemoveParameter(name));
        }
        ProjectTabMsg::NewParameterNameEdited { project_id, text } => {
            if let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) {
                tab.new_parameter_name = text;
            }
        }
        ProjectTabMsg::ParameterAdded { project_id } => {
            app.close_general_run(project_id);
            let tab = app
                .document_view
                .project_tabs
                .entry(project_id)
                .or_default();
            let name = std::mem::take(&mut tab.new_parameter_name)
                .trim()
                .to_string();
            let exists = app
                .document_state
                .project_by_id(project_id)
                .is_none_or(|p| p.data.parameters.contains_key(&name));
            // A parameter is a variable (#1987): `${NAME}` and an
            // expression can only name an identifier, and never read
            // one named after a constant (`pi`, #2684).
            let refusal = if name.is_empty() {
                None
            } else if !signex_types::variables::is_variable_name(&name) {
                Some(format!(
                    "Parameter '{name}' was not added: a name is letters, digits and _, \
                         and does not start with a digit."
                ))
            } else if !exists && signex_types::variables::is_reserved_variable_name(&name) {
                let id = signex_i18n::ids::PROJECT_PARAMETER_NOT_ADDED_RESERVED;
                // A Messages line: plain text, no bidi isolation marks.
                let name = signex_i18n::Arg::from(name.clone());
                Some(app.ui_state.i18n.message_plain(id, &[("name", name)]))
            } else {
                None
            };
            if let Some(refusal) = refusal {
                crate::diagnostics::log_warning(refusal);
                // The refused name stays typed, to be corrected.
                if let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) {
                    tab.new_parameter_name = name;
                }
                return;
            }
            if !name.is_empty() && !exists {
                app.apply_project_general(
                    project_id,
                    ProjectGeneralCommand::SetParameter {
                        name,
                        value: String::new(),
                    },
                );
                app.close_general_run(project_id);
            }
        }
        ProjectTabMsg::ParameterFilterEdited { project_id, text } => {
            app.edit_parameter_filter(project_id, text);
        }
        ProjectTabMsg::ParameterGroupToggled { project_id, group } => {
            app.toggle_parameter_group(project_id, group);
        }
        ProjectTabMsg::ParameterRenameEdited {
            project_id,
            from,
            text,
        } => app.edit_parameter_rename(project_id, from, text),
        ProjectTabMsg::ParameterRenameSubmitted { project_id } => {
            app.submit_parameter_rename(project_id);
        }
        ProjectTabMsg::SchematicDefaultEdited {
            project_id,
            field,
            text,
        } => {
            use super::schematic_defaults::DefaultInput;
            // A late message for a closed project must not recreate its
            // tab state.
            if app.document_state.project_by_id(project_id).is_none() {
                crate::diagnostics::log_warning(
                    "Project tab: the project was closed; the edit was dropped",
                );
                return;
            }
            let input = super::schematic_defaults::parse_override(field, &text);
            app.document_view
                .project_tabs
                .entry(project_id)
                .or_default()
                .default_drafts
                .insert(field, text);
            let value = match input {
                DefaultInput::Clear => None,
                DefaultInput::Set(value) => Some(value),
                DefaultInput::Keep => return,
            };
            app.apply_project_general(
                project_id,
                ProjectGeneralCommand::SetSchematicDefault { field, value },
            );
        }
        ProjectTabMsg::SchematicDefaultFontEdited { project_id, text } => {
            app.apply_project_general(
                project_id,
                ProjectGeneralCommand::SetSchematicDefaultFont(Some(text)),
            );
        }
        ProjectTabMsg::SchematicDefaultLineStylePicked { project_id, line } => {
            app.apply_project_general(
                project_id,
                ProjectGeneralCommand::SetSchematicDefaultLineStyle(line),
            );
        }
        ProjectTabMsg::SchematicDefaultShapeFillPicked { project_id, fill } => {
            app.apply_project_general(
                project_id,
                ProjectGeneralCommand::SetSchematicDefaultShapeFill(fill),
            );
        }
        ProjectTabMsg::AgentJournalPicked {
            project_id,
            settings,
        } => app.pick_agent_journal(project_id, settings),
        ProjectTabMsg::AgentJournalLinesEdited { project_id, text } => {
            app.edit_agent_journal_lines(project_id, text);
        }
        ProjectTabMsg::ExploreRequested { project_id } => {
            app.explore_project_folder(project_id);
        }
        ProjectTabMsg::ExtensionDataEdited {
            project_id,
            extension,
            value,
        } => app.store_extension_data(project_id, extension, value),
        // Routed by `dispatch_project_tab_message`, which returns their task.
        ProjectTabMsg::SetupEdited { .. }
        | ProjectTabMsg::Requirements { .. }
        | ProjectTabMsg::Checklist { .. }
        | ProjectTabMsg::ChecklistOpenRequested { .. }
        | ProjectTabMsg::Fonts { .. }
        | ProjectTabMsg::PreviewActed { .. }
        | ProjectTabMsg::VariantPartsReadRequested { .. }
        | ProjectTabMsg::VariantManager { .. } => {}
        // Routed by `dispatch_project_tab_message`: they open a dialog.
        ProjectTabMsg::AddSchematicRequested { .. }
        | ProjectTabMsg::RenameRequested { .. }
        | ProjectTabMsg::ErcDialogRequested { .. }
        | ProjectTabMsg::EnableVersionControlRequested { .. }
        | ProjectTabMsg::LibraryLocateRequested { .. }
        | ProjectTabMsg::LibraryLocatePicked { .. } => {}
        ProjectTabMsg::RowDragged { project_id, msg } => {
            app.act_on_row_drag(project_id, msg);
        }
        ProjectTabMsg::SheetMoved {
            project_id,
            filename,
            step,
        } => app.move_project_sheet(project_id, filename, step),
        ProjectTabMsg::VariantRenameEdited {
            project_id,
            from,
            text,
        } => app.edit_variant_rename(project_id, from, text),
        ProjectTabMsg::VariantRenameSubmitted { project_id } => {
            app.submit_variant_rename(project_id);
        }
        ProjectTabMsg::VariantRemoved { project_id, name } => {
            app.remove_project_variant(project_id, name);
        }
        ProjectTabMsg::ActiveVariantPicked { project_id, name } => {
            app.pick_active_variant(project_id, name);
        }
        ProjectTabMsg::NewVariantRequested { project_id } => app.add_new_variant(project_id),
        ProjectTabMsg::VariantSelected { project_id, name } => {
            app.select_variant(project_id, name);
        }
        ProjectTabMsg::VariantRenameStarted { project_id, name } => {
            app.start_variant_rename(project_id, name);
        }
        ProjectTabMsg::VariantFilterEdited { project_id, text } => {
            if let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) {
                tab.variant_filter = text;
            }
        }
        ProjectTabMsg::VariantDifferingToggled { project_id } => {
            if let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) {
                tab.variants_only_differ = !tab.variants_only_differ;
            }
        }
        ProjectTabMsg::VariantPartsRead {
            project_id,
            generation,
            epoch,
            parts,
            unread,
        } => app.install_variant_parts(project_id, generation, epoch, parts, unread),
        ProjectTabMsg::LibraryMoved {
            project_id,
            path,
            step,
        } => app.move_project_library(project_id, path, step),
        ProjectTabMsg::AnnotateUndoPicked { project_id, choice } => {
            app.pick_project_annotate_undo(project_id, choice);
        }
        ProjectTabMsg::ErcRulesStoreRequested { project_id } => {
            app.store_erc_rules_in(project_id);
        }
        ProjectTabMsg::VersionControlToggled { project_id, on } => {
            app.toggle_project_version_control(project_id, on);
        }
    }
}

fn refuse_schematic_design_edit(app: &mut Signex, project_id: ProjectId) -> bool {
    let unreadable = app
        .document_state
        .project_by_id(project_id)
        .is_some_and(|project| project.data.has_unreadable_schematic_design());
    if unreadable {
        let line = signex_i18n::t!(
            app.ui_state.i18n,
            signex_i18n::ids::DIALOG_SCHEMATIC_DESIGN_UNREADABLE
        );
        crate::diagnostics::log_warning(line.into_string());
        app.sync_diagnostics_panel_ctx();
    }
    unreadable
}

fn close_general_run(app: &mut Signex, project_id: ProjectId) {
    if let Some(history) = app.document_state.general_history.get_mut(&project_id) {
        history.close_run();
    }
}

fn open_project_rename_from_tab(
    app: &mut Signex,
    project_id: ProjectId,
) -> iced::Task<crate::app::Message> {
    match app
        .document_state
        .projects
        .iter()
        .position(|p| p.id == project_id)
    {
        Some(idx) => app.open_project_rename_dialog(vec![idx]),
        None => {
            crate::diagnostics::log_warning(
                "Project tab: the project was closed; nothing to rename",
            );
            iced::Task::none()
        }
    }
}

fn select_project_section(app: &mut Signex, project_id: ProjectId, section: ProjectSection) {
    // A preview's open label and window belong to the section left.
    app.ui_state.project_preview = super::ProjectPreviewUi::default();
    app.ui_state.project_git.close_switcher();
    if let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) {
        tab.section = section;
        tab.row_drag = None;
        // A section switch ends the typing run: the next edit is its own
        // undo step.
        if let Some(history) = app.document_state.general_history.get_mut(&project_id) {
            history.close_run();
        }
        tab.clear_drafts();
        tab.requirements.clear_drafts();
    }
}

fn after_project_general_change(app: &mut Signex, defaults_moved: bool) {
    if defaults_moved {
        app.clear_schematic_content_caches();
    }
    app.refresh_panel_ctx();
}

fn project_tab_history_available(app: &Signex, project_id: ProjectId) -> (bool, bool) {
    app.document_state
        .general_history
        .get(&project_id)
        .map_or((false, false), |history| {
            (history.can_undo(), history.can_redo())
        })
}

impl Signex {
    /// Write the project variables whose `=` expression does not evaluate
    /// (a cycle, an unknown name) to Messages (#1987).
    fn report_project_variable_issues(&self, project_id: ProjectId) {
        report_project_variable_issues(self, project_id)
    }
}

fn report_project_variable_issues(app: &Signex, project_id: ProjectId) {
    let Some(project) = app.document_state.project_by_id(project_id) else {
        return;
    };
    for issue in signex_types::variables::project_variable_issues(&project.data.parameters) {
        crate::diagnostics::log_warning(format!("{}: {issue}", project.data.name));
    }
}
