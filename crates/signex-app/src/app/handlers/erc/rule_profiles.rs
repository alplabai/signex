//! Rule profiles in the ERC flow (#1085): "Save as profile", "Update from
//! profile" with a confirmed diff, the drift note, and the first-run move of
//! the preferences into the user's default profile.
//!
//! All file IO runs in a `Task` (`spawn_blocking`); the handlers here only
//! read and mutate memory. Nothing replaces a project's rules except
//! [`Signex::handle_profile_update_confirmed`], after the user has seen the
//! diff.

use std::sync::Arc;

use iced::Task;
use signex_drc::{DrcRuleChange, adopt_profile_drc, diff_drc_against_profile};
use signex_erc::project_rules::profile::{
    RuleChange, adopt_profile, diff_against_profile, has_drifted, profile_ref,
};
use signex_types::project::RuleProfileRef;

use super::super::super::state::rule_profile_ui::SaveProfileDialog;
use super::super::super::state::{PendingProfileUpdate, layout_differs};
use super::super::super::*;
use crate::rule_profiles::{self, ProfileMigration, ResolvedProfile, SaveOutcome};

type Loaded = Arc<Result<Option<ResolvedProfile>, String>>;

/// Run blocking `work` off the update thread and map its result to a message.
pub(crate) fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(Result<T, String>) -> Message + Send + 'static,
) -> Task<Message> {
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(work)
                .await
                .map_err(|e| format!("profile worker failed: {e}"))
        },
        done,
    )
}

impl Signex {
    /// The active project's profile provenance record, when it stores rules.
    fn active_profile_ref(&self) -> Option<(ProjectId, RuleProfileRef)> {
        active_profile_ref(self)
    }

    /// Whether the ERC dialog can offer "Update from profile": the project
    /// stores rules that record the profile they came from.
    pub(crate) fn active_project_has_profile(&self) -> bool {
        active_project_has_profile(self)
    }

    /// The rows the ERC dialog's "Profile" menu offers now (#2413), in menu
    /// order. Empty: the button is drawn disabled.
    pub fn erc_profile_actions(&self) -> Vec<ErcProfileAction> {
        profile_actions(ProfileMenuFacts {
            has_project: self.document_state.active_document_project().is_some(),
            stores_rules: self.active_project_stores_rules(),
            unreadable_rules: self.active_project_has_unreadable_rules(),
            has_profile: self.active_project_has_profile(),
        })
    }

    /// The "Profile" button was pressed: open the menu, or close it. A menu
    /// with no rows never opens.
    pub(crate) fn handle_erc_profile_menu_toggled(&mut self) -> Task<Message> {
        handle_erc_profile_menu_toggled(self)
    }
}

fn active_profile_ref(app: &Signex) -> Option<(ProjectId, RuleProfileRef)> {
    let project = app.document_state.active_document_project()?;
    let reference = project.data.rules.as_ref()?.profile.clone()?;
    Some((project.id, reference))
}

fn active_project_has_profile(app: &Signex) -> bool {
    app.active_profile_ref().is_some()
}

fn handle_erc_profile_menu_toggled(app: &mut Signex) -> Task<Message> {
    let open = !app.ui_state.erc_profile_menu_open && !app.erc_profile_actions().is_empty();
    app.ui_state.erc_profile_menu_open = open;
    Task::none()
}

/// What decides the "Profile" menu rows.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ProfileMenuFacts {
    pub has_project: bool,
    pub stores_rules: bool,
    /// The `.snxprj` keeps a rule set from a newer Signex.
    pub unreadable_rules: bool,
    /// The stored rules record the profile they came from.
    pub has_profile: bool,
}

/// The "Profile" menu rows for `facts`, the same conditions the footer
/// buttons had: Store only for a project without rules whose file holds no
/// newer set (storing would replace it on save); Save as for stored rules;
/// Update for stored rules that record their profile.
pub(crate) fn profile_actions(facts: ProfileMenuFacts) -> Vec<ErcProfileAction> {
    let mut rows = Vec::new();
    if facts.has_project && !facts.stores_rules && !facts.unreadable_rules {
        rows.push(ErcProfileAction::StoreInProject);
    }
    if facts.stores_rules {
        rows.push(ErcProfileAction::SaveAsProfile);
        if facts.has_profile {
            rows.push(ErcProfileAction::UpdateFromProfile);
        }
    }
    rows
}

impl Signex {
    /// Default name offered by "Save as profile".
    pub(crate) fn default_profile_name(&self) -> String {
        default_profile_name(self)
    }

    /// Which rule set an ERC run started now would use: the project's own
    /// (with its recorded profile name) or this machine's preferences. Runs
    /// take [`Self::rule_set_identity_of`] their project; tests read this.
    #[cfg(test)]
    pub(crate) fn current_rule_set_identity(&self) -> signex_output::ErcReportRuleSet {
        current_rule_set_identity(self)
    }

    /// Which rule set an ERC run of `project` uses: its own (with its
    /// recorded profile name) or this machine's preferences.
    pub(crate) fn rule_set_identity_of(
        &self,
        project: Option<&crate::app::state::LoadedProject>,
    ) -> signex_output::ErcReportRuleSet {
        rule_set_identity_of(self, project)
    }

    // ---- Save as profile -------------------------------------------------

    /// Open the Save-as dialog with the default name and version. Writes
    /// nothing.
    pub(crate) fn handle_profile_save_dialog_opened(&mut self) -> Task<Message> {
        handle_profile_save_dialog_opened(self)
    }

    pub(crate) fn handle_profile_save_name_changed(&mut self, name: String) -> Task<Message> {
        handle_profile_save_name_changed(self, name)
    }

    pub(crate) fn handle_profile_save_version_changed(&mut self, version: String) -> Task<Message> {
        handle_profile_save_version_changed(self, version)
    }

    /// Esc / Cancel: from the overwrite question back to the inputs, from the
    /// inputs out of the dialog. Nothing is written either way.
    pub(crate) fn handle_profile_save_cancelled(&mut self) -> Task<Message> {
        handle_profile_save_cancelled(self)
    }

    pub(crate) fn handle_profile_save_submitted(&mut self) -> Task<Message> {
        handle_profile_save_submitted(self)
    }

    pub(crate) fn handle_profile_save_overwrite_confirmed(&mut self) -> Task<Message> {
        handle_profile_save_overwrite_confirmed(self)
    }

    /// What Save as profile writes for `project` while it is the active one:
    /// its `erc` and `drc` rule sets; `None` when it stores no rules.
    pub(crate) fn profile_to_save(
        &self,
        project: ProjectId,
    ) -> Option<signex_types::project::RuleProfile> {
        profile_to_save(self, project)
    }

    /// Validate the dialog and write on a worker. `overwrite` is honoured only
    /// after the dialog has asked, so a stray message cannot replace a file.
    fn start_profile_save(&mut self, overwrite: bool) -> Task<Message> {
        start_profile_save(self, overwrite)
    }

    /// Show the outcome. A taken name opens the overwrite question; a failure
    /// stays in the dialog; a write closes it and records the written profile
    /// as the project's provenance in one undoable edit, so Update from
    /// profile and the drift note have something to compare against.
    pub(crate) fn handle_profile_saved(
        &mut self,
        project: ProjectId,
        result: &Result<SaveOutcome, String>,
    ) -> Task<Message> {
        handle_profile_saved(self, project, result)
    }

    // ---- Update from profile ----------------------------------------------

    fn load_profile_task(
        &self,
        reference: RuleProfileRef,
        done: impl FnOnce(Loaded) -> Message + Send + 'static,
    ) -> Task<Message> {
        load_profile_task(self, reference, done)
    }

    pub(crate) fn handle_profile_update_requested(&mut self) -> Task<Message> {
        handle_profile_update_requested(self)
    }

    pub(crate) fn handle_profile_loaded_for_update(
        &mut self,
        project: ProjectId,
        result: &Loaded,
    ) -> Task<Message> {
        handle_profile_loaded_for_update(self, project, result)
    }

    /// Drop the pending update when it was prepared for a project other than
    /// the active one (a project switch), so the panel never shows project
    /// A's diff while B is active.
    pub(crate) fn drop_pending_profile_update_for_other_project(&mut self) {
        drop_pending_profile_update_for_other_project(self)
    }

    /// Drop the pending update because the rules changed under it: its diff
    /// no longer describes what Apply would do. Tells the user, since the
    /// panel disappears.
    pub(crate) fn invalidate_pending_profile_update(&mut self) {
        invalidate_pending_profile_update(self)
    }

    pub(crate) fn handle_profile_update_cancelled(&mut self) -> Task<Message> {
        handle_profile_update_cancelled(self)
    }

    /// Apply the confirmed update as a single undo step. Any rules change,
    /// undo or project switch since the diff was shown has already dropped
    /// the pending update, so what is applied here is exactly what was shown.
    pub(crate) fn handle_profile_update_confirmed(&mut self) -> Task<Message> {
        handle_profile_update_confirmed(self)
    }

    /// The lines the confirmation panel lists.
    pub(crate) fn pending_profile_update_lines(&self) -> Option<(String, Vec<String>)> {
        pending_profile_update_lines(self)
    }

    // ---- Drift ------------------------------------------------------------

    /// Check, off the update thread, whether the profile the active project
    /// was seeded from has changed locally. Cheap no-op for a project that
    /// records no profile or was already told.
    pub(crate) fn check_profile_drift_task(&self) -> Task<Message> {
        check_profile_drift_task(self)
    }

    /// [`Self::check_profile_drift_task`] for a named project, not the one the
    /// active tab happens to belong to (a project opened from another's tab).
    pub(crate) fn check_profile_drift_task_for(&self, project: ProjectId) -> Task<Message> {
        check_profile_drift_task_for(self, project)
    }

    /// One info note when the local profile differs from what the project
    /// recorded. Never touches the project's rules.
    pub(crate) fn handle_profile_drift_checked(
        &mut self,
        project: ProjectId,
        result: &Loaded,
    ) -> Task<Message> {
        handle_profile_drift_checked(self, project, result)
    }

    // ---- First-run migration ------------------------------------------------

    /// Boot task: move the preferences' ERC rules into the user's default
    /// profile once.
    pub(crate) fn migrate_default_profile_task() -> Task<Message> {
        let Some(dir) = rule_profiles::profiles_dir() else {
            return Task::none();
        };
        blocking(
            move || {
                let severity = crate::fonts::read_erc_severity_overrides();
                let pin_matrix = crate::fonts::read_pin_matrix_overrides();
                let folded = crate::fonts::read_erc_rules_in_profile_from(
                    crate::fonts::load_prefs_json().as_ref(),
                );
                rule_profiles::migrate_prefs_to_default_profile(
                    &dir,
                    &rule_profiles::PrefsRules {
                        severity: &severity,
                        pin_matrix: &pin_matrix,
                        folded,
                    },
                    &crate::fonts::write_erc_rules_in_profile_marker,
                )
                .map_err(|e| {
                    format!(
                        "Could not merge the ERC preferences into the default rule profile: {e}"
                    )
                })
            },
            |joined| {
                Message::Erc(ErcMsg::DefaultProfileMigrated(Arc::new(
                    joined.and_then(|r| r),
                )))
            },
        )
    }

    /// Log the migration, then read the (possibly just created) `User Default`
    /// profile into the in-memory machine rules.
    ///
    /// A migration that was refused locks the machine's rules for the session:
    /// the old preferences would fold over an edit made now on a later launch.
    pub(crate) fn handle_default_profile_migrated(
        &mut self,
        result: &Result<ProfileMigration, String>,
    ) -> Task<Message> {
        handle_default_profile_migrated(self, result)
    }
}

fn default_profile_name(app: &Signex) -> String {
    let project = app
        .document_state
        .active_document_project()
        .map_or("Project", |p| p.data.name.as_str());
    format!("{project} rules")
}

#[cfg(test)]
fn current_rule_set_identity(app: &Signex) -> signex_output::ErcReportRuleSet {
    app.rule_set_identity_of(app.document_state.active_document_project())
}

fn rule_set_identity_of(
    app: &Signex,
    project: Option<&crate::app::state::LoadedProject>,
) -> signex_output::ErcReportRuleSet {
    signex_output::erc::run_facts::rule_set(
        project.and_then(|p| p.data.rules.as_ref()),
        &app.document_state.machine_rules.severity,
        &app.document_state.machine_rules.pin_matrix,
    )
}

fn handle_profile_save_dialog_opened(app: &mut Signex) -> Task<Message> {
    let Some((project, true)) = app
        .document_state
        .active_document_project()
        .map(|p| (p.id, p.data.rules.is_some()))
    else {
        crate::diagnostics::log_warning(
            "Save as profile: this project stores no ERC rules yet. Store them first.",
        );
        return Task::none();
    };
    app.ui_state.save_profile_dialog = Some(Box::new(SaveProfileDialog::new(
        project,
        app.default_profile_name(),
    )));
    Task::none()
}

fn handle_profile_save_name_changed(app: &mut Signex, name: String) -> Task<Message> {
    if let Some(dialog) = app
        .ui_state
        .save_profile_dialog
        .as_mut()
        .filter(|d| !d.busy)
    {
        dialog.name = name;
        dialog.error = None;
        dialog.confirm_overwrite = false;
    }
    Task::none()
}

fn handle_profile_save_version_changed(app: &mut Signex, version: String) -> Task<Message> {
    if let Some(dialog) = app
        .ui_state
        .save_profile_dialog
        .as_mut()
        .filter(|d| !d.busy)
    {
        dialog.version = version;
        dialog.error = None;
        dialog.confirm_overwrite = false;
    }
    Task::none()
}

fn handle_profile_save_cancelled(app: &mut Signex) -> Task<Message> {
    match app.ui_state.save_profile_dialog.as_mut() {
        Some(dialog) if dialog.confirm_overwrite => dialog.confirm_overwrite = false,
        _ => app.ui_state.save_profile_dialog = None,
    }
    Task::none()
}

fn handle_profile_save_submitted(app: &mut Signex) -> Task<Message> {
    app.start_profile_save(false)
}

fn handle_profile_save_overwrite_confirmed(app: &mut Signex) -> Task<Message> {
    app.start_profile_save(true)
}

fn profile_to_save(app: &Signex, project: ProjectId) -> Option<signex_types::project::RuleProfile> {
    app.document_state
        .active_document_project()
        .filter(|p| p.id == project)
        .and_then(|p| p.data.rules.as_ref())
        .map(rule_profiles::profile_of_project_rules)
}

fn start_profile_save(app: &mut Signex, overwrite: bool) -> Task<Message> {
    let Some(dialog) = app.ui_state.save_profile_dialog.as_mut() else {
        return Task::none();
    };
    if dialog.busy || (overwrite && !dialog.confirm_overwrite) {
        return Task::none();
    }
    let (name, version) = match rule_profiles::validate_profile_input(&dialog.name, &dialog.version)
    {
        Ok(valid) => valid,
        Err(why) => {
            dialog.error = Some(why);
            return Task::none();
        }
    };
    let project = dialog.project;
    let Some(dir) = rule_profiles::profiles_dir() else {
        dialog.error = Some("This platform has no config folder for rule profiles.".into());
        return Task::none();
    };
    let Some(profile) = app.profile_to_save(project) else {
        app.ui_state.save_profile_dialog = None;
        crate::diagnostics::log_warning(
            "Save as profile: the project it was opened for no longer stores ERC rules.",
        );
        return Task::none();
    };
    if let Some(dialog) = app.ui_state.save_profile_dialog.as_mut() {
        dialog.busy = true;
        dialog.error = None;
    }
    blocking(
        move || rule_profiles::save_profile_as(&dir, profile, &name, &version, overwrite),
        move |joined| {
            Message::Erc(ErcMsg::ProfileSaved {
                project,
                result: Arc::new(joined.and_then(|r| r)),
            })
        },
    )
}

fn handle_profile_saved(
    app: &mut Signex,
    project: ProjectId,
    result: &Result<SaveOutcome, String>,
) -> Task<Message> {
    if let Some(dialog) = app.ui_state.save_profile_dialog.as_mut() {
        dialog.busy = false;
    }
    let saved = match result {
        Ok(SaveOutcome::Saved(saved)) => saved,
        Ok(SaveOutcome::Exists) => {
            if let Some(dialog) = app.ui_state.save_profile_dialog.as_mut() {
                dialog.confirm_overwrite = true;
            }
            return Task::none();
        }
        Err(why) => {
            if let Some(dialog) = app.ui_state.save_profile_dialog.as_mut() {
                dialog.error = Some(why.clone());
            }
            crate::diagnostics::log_warning(why);
            return Task::none();
        }
    };
    app.ui_state.save_profile_dialog = None;
    crate::diagnostics::log_info(format!("Saved ERC rules as profile {}.", saved.summary));
    // An open Rule Profiles pane holds a listing from before this write
    // (an overwrite changed a profile it shows); read it again.
    let relist = if app.ui_state.profile_manager.loaded {
        Signex::list_profiles_task()
    } else {
        Task::none()
    };
    let Some(mut rules) = app
        .document_state
        .active_document_project()
        .filter(|p| p.id == project)
        .and_then(|p| p.data.rules.clone())
    else {
        crate::diagnostics::log_warning(
            "The profile was saved, but the project it came from is no longer the active \
                 one, so the project does not record it.",
        );
        return relist;
    };
    if rules.profile.as_ref() != Some(&saved.reference) {
        rules.profile = Some(saved.reference.clone());
        if app.replace_project_rules(Some(rules), true).is_err() {
            crate::diagnostics::log_warning(
                "The profile was saved, but the project file is held, so the project does \
                     not record it.",
            );
        }
    }
    relist
}

fn load_profile_task(
    _app: &Signex,
    reference: RuleProfileRef,
    done: impl FnOnce(Loaded) -> Message + Send + 'static,
) -> Task<Message> {
    let dir = rule_profiles::profiles_dir();
    blocking(
        move || rule_profiles::resolve_profile(dir.as_deref(), &reference),
        move |joined| done(Arc::new(joined.and_then(|r| r))),
    )
}

fn handle_profile_update_requested(app: &mut Signex) -> Task<Message> {
    let Some((project, reference)) = app.active_profile_ref() else {
        return Task::none();
    };
    app.load_profile_task(reference, move |result| {
        Message::Erc(ErcMsg::ProfileLoadedForUpdate { project, result })
    })
}

fn handle_profile_loaded_for_update(
    app: &mut Signex,
    project: ProjectId,
    result: &Loaded,
) -> Task<Message> {
    // The user may have switched projects while the file was read.
    let Some(current) = app.document_state.active_document_project() else {
        return Task::none();
    };
    let Some(rules) = current
        .data
        .rules
        .as_ref()
        .filter(|_| current.id == project)
    else {
        return Task::none();
    };
    let (profile, source) = match result.as_ref() {
        Ok(Some(found)) => found.clone(),
        Ok(None) => {
            crate::diagnostics::log_warning(
                "Update from profile: the profile this project was seeded from is not in \
                     this machine's profile library.",
            );
            return Task::none();
        }
        Err(why) => {
            crate::diagnostics::log_warning(format!("Update from profile: {why}"));
            return Task::none();
        }
    };
    let changes = diff_against_profile(&rules.erc, &profile.erc);
    let drc_changes = diff_drc_against_profile(&rules.drc, &profile.drc);
    // The layout rules are adopted with the rest (#3666).
    let layout_changed = layout_differs(rules.layout.as_ref(), profile.layout.as_ref());
    let recorded = rules.profile.as_ref().map(|r| r.sha256.as_str());
    if changes.is_empty()
        && drc_changes.is_empty()
        && !layout_changed
        && recorded == Some(profile.content_sha256().as_str())
    {
        crate::diagnostics::log_info(format!(
            "Project rules already match profile \"{}\".",
            profile.name
        ));
        return Task::none();
    }
    app.ui_state.pending_profile_update = Some(Box::new(PendingProfileUpdate {
        project,
        profile,
        source,
        changes,
        drc_changes,
        layout_changed,
    }));
    app.refresh_panel_ctx();
    Task::none()
}

fn drop_pending_profile_update_for_other_project(app: &mut Signex) {
    let active = app.document_state.active_document_project().map(|p| p.id);
    if app
        .ui_state
        .pending_profile_update
        .as_ref()
        .is_some_and(|pending| Some(pending.project) != active)
    {
        app.ui_state.pending_profile_update = None;
    }
    if app
        .ui_state
        .save_profile_dialog
        .as_ref()
        .is_some_and(|dialog| Some(dialog.project) != active)
    {
        app.ui_state.save_profile_dialog = None;
    }
}

fn invalidate_pending_profile_update(app: &mut Signex) {
    if let Some(pending) = app.ui_state.pending_profile_update.take() {
        crate::diagnostics::log_info(format!(
            "The comparison with profile \"{}\" was closed because the project's ERC \
                 rules changed. Choose Update from profile again to review the new differences.",
            pending.profile.name
        ));
    }
}

fn handle_profile_update_cancelled(app: &mut Signex) -> Task<Message> {
    app.ui_state.pending_profile_update = None;
    Task::none()
}

fn handle_profile_update_confirmed(app: &mut Signex) -> Task<Message> {
    let Some(pending) = app.ui_state.pending_profile_update.take() else {
        return Task::none();
    };
    let Some(mut rules) = app
        .document_state
        .active_document_project()
        .filter(|p| p.id == pending.project)
        .and_then(|p| p.data.rules.clone())
    else {
        crate::diagnostics::log_warning(format!(
            "Update from profile \"{}\" was not applied: the project it was prepared for \
                 is no longer the active one.",
            pending.profile.name
        ));
        return Task::none();
    };
    // Belt and braces: whatever changed the rules, Apply never writes a
    // result the user was not shown.
    let layout_moved = layout_differs(rules.layout.as_ref(), pending.profile.layout.as_ref());
    if diff_against_profile(&rules.erc, &pending.profile.erc) != pending.changes
        || diff_drc_against_profile(&rules.drc, &pending.profile.drc) != pending.drc_changes
        || layout_moved != pending.layout_changed
    {
        crate::diagnostics::log_warning(format!(
            "Update from profile \"{}\" was not applied: the project's rules changed after \
                 the differences were shown. Choose Update from profile again.",
            pending.profile.name
        ));
        return Task::none();
    }
    rules.erc = adopt_profile(&rules.erc, &pending.profile.erc);
    rules.drc = adopt_profile_drc(&rules.drc, &pending.profile.drc);
    // The profile's layout rules, so the project matches its hash and no
    // longer reads "(modified)" (#3666).
    rules.layout = pending.profile.layout.clone().filter(|l| !l.is_empty());
    // Apply refreshes the content hash; it does not reclassify where the
    // project's rules came from, so a recorded source (a hand-written
    // `"file"`, say) is kept. Only a record without one takes the
    // resolved profile's.
    let source = rules
        .profile
        .as_ref()
        .map(|r| r.source.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(pending.source);
    rules.profile = Some(profile_ref(&pending.profile, source));
    // A held project file keeps the panel open, so Apply can be pressed
    // again once it is let go (#3076).
    if app.replace_project_rules(Some(rules), true).is_err() {
        app.ui_state.pending_profile_update = Some(pending);
    }
    Task::none()
}

fn pending_profile_update_lines(app: &Signex) -> Option<(String, Vec<String>)> {
    let pending = app.ui_state.pending_profile_update.as_ref()?;
    let active = app.document_state.active_document_project().map(|p| p.id);
    if Some(pending.project) != active {
        return None;
    }
    let erc = pending.changes.iter().map(RuleChange::describe);
    let drc = pending.drc_changes.iter().map(DrcRuleChange::describe);
    let layout = pending.layout_changed.then(|| {
        let line = signex_i18n::t!(
            app.ui_state.i18n,
            signex_i18n::ids::DIALOG_ERC_PROFILE_LAYOUT
        );
        line.into_string()
    });
    let lines = erc.chain(drc).chain(layout).collect();
    Some((pending.profile.name.clone(), lines))
}

fn check_profile_drift_task(app: &Signex) -> Task<Message> {
    match app.document_state.active_document_project() {
        Some(project) => app.check_profile_drift_task_for(project.id),
        None => Task::none(),
    }
}

fn check_profile_drift_task_for(app: &Signex, project: ProjectId) -> Task<Message> {
    let Some(reference) = app
        .document_state
        .project_by_id(project)
        .and_then(|p| p.data.rules.as_ref())
        .and_then(|r| r.profile.clone())
    else {
        return Task::none();
    };
    if app.document_state.profile_drift_noted.contains(&project) {
        return Task::none();
    }
    app.load_profile_task(reference, move |result| {
        Message::Erc(ErcMsg::ProfileDriftChecked { project, result })
    })
}

fn handle_profile_drift_checked(
    app: &mut Signex,
    project: ProjectId,
    result: &Loaded,
) -> Task<Message> {
    let local = match result.as_ref() {
        Ok(Some((local, _))) => local,
        Ok(None) => return Task::none(),
        Err(why) => {
            crate::diagnostics::log_warning(format!(
                "Cannot check this project's rule profile for changes: {why}"
            ));
            return Task::none();
        }
    };
    let Some(reference) = app
        .document_state
        .project_by_id(project)
        .and_then(|p| p.data.rules.as_ref())
        .and_then(|r| r.profile.as_ref())
    else {
        return Task::none();
    };
    if !has_drifted(reference, local) || !app.document_state.profile_drift_noted.insert(project) {
        return Task::none();
    }
    crate::diagnostics::log_info(format!(
        "The rule profile \"{}\" has changed since this project's ERC rules were taken from \
             it. Open the ERC settings and choose Update from profile to review the differences; \
             the project's rules are unchanged.",
        local.name
    ));
    Task::none()
}

fn handle_default_profile_migrated(
    app: &mut Signex,
    result: &Result<ProfileMigration, String>,
) -> Task<Message> {
    match result {
        Ok(ProfileMigration::Migrated) => crate::diagnostics::log_info(format!(
            "Your ERC preferences were saved as the rule profile \"{}\".",
            rule_profiles::USER_DEFAULT_PROFILE_NAME
        )),
        Ok(ProfileMigration::Folded) => crate::diagnostics::log_info(format!(
            "Your newer ERC preferences were merged into the rule profile \"{}\", which is \
                 now where this machine's ERC rules are kept.",
            rule_profiles::USER_DEFAULT_PROFILE_NAME
        )),
        Ok(_) => {}
        Err(why) => {
            crate::diagnostics::log_warning(why);
            app.document_state.lock_machine_rules(why.clone());
        }
    }
    Signex::load_user_default_task()
}
