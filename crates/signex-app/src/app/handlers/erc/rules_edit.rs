//! The write path of the project-scoped ERC rule set (#1085): seed it from
//! this machine's preferences on an explicit action, edit it through undoable
//! steps, and leave the `.snxprj` write to the existing explicit save (these
//! handlers only mutate memory and flip the project dirty).

use iced::Task;
use signex_types::project::{ErcRules, ProjectRules};

use crate::ignore::IgnoreResult;

use super::super::super::state::rules_history::{RuleState, RulesHistory};
use super::super::super::*;

type HistoryStep = fn(&mut RulesHistory, RuleState) -> Option<RuleState>;

impl Signex {
    /// Whether the project the ERC dialog edits stores its own rule set.
    pub(crate) fn active_project_stores_rules(&self) -> bool {
        active_project_stores_rules(self)
    }

    /// Whether the project's `.snxprj` keeps a `rules` section this build
    /// cannot read (#1180); storing a fresh set would overwrite it on save.
    pub(crate) fn active_project_has_unreadable_rules(&self) -> bool {
        active_project_has_unreadable_rules(self)
    }

    /// How many rules the ERC dialog shows at each severity, in the order
    /// Error, Warning, Info, Off: the project's stored rules, else the
    /// machine's. The dialog's severity chips (#2413).
    pub fn erc_dialog_severity_counts(&self) -> [(signex_erc::Severity, usize); 4] {
        erc_dialog_severity_counts(self)
    }

    /// "Store ERC rules in this project": snapshot the machine preferences
    /// into the project. A no-op when the project already has rules or there
    /// is no project.
    pub(crate) fn handle_store_erc_rules_in_project(&mut self) -> Task<Message> {
        handle_store_erc_rules_in_project(self)
    }

    /// Apply `edit` to the project's stored ERC rules as one undoable step.
    /// Returns false when the project stores no rules (the caller edits the
    /// preferences instead); true otherwise, even when the edit changed
    /// nothing or a held project file refused it (the line is in Messages).
    pub(crate) fn edit_project_erc_rules(&mut self, edit: impl FnOnce(&mut ErcRules)) -> bool {
        edit_project_erc_rules(self, edit)
    }

    /// After an undo or redo of the rule set: re-run ERC so the results and
    /// waivers shown match the rules again, when there are results to
    /// refresh.
    pub(crate) fn rerun_erc_after_rules_edit(&mut self, changed: bool) -> Task<Message> {
        rerun_erc_after_rules_edit(self, changed)
    }

    /// Step the active project's rule set back. False when there is nothing
    /// to undo.
    pub(crate) fn undo_project_rules(&mut self) -> bool {
        undo_project_rules(self)
    }

    /// Step the active project's rule set forward again.
    pub(crate) fn redo_project_rules(&mut self) -> bool {
        redo_project_rules(self)
    }

    fn step_project_rules(&mut self, undo: bool) -> bool {
        step_project_rules(self, undo)
    }

    /// Step `id`'s rule history (the ERC dialog's and the Rules tab's) back
    /// (`undo`) or forward. Whether a step moved.
    pub(crate) fn step_rules_of(&mut self, id: ProjectId, undo: bool) -> bool {
        step_rules_of(self, id, undo)
    }

    /// Move `id`'s next rule step (`undo`, else redo) on its own, with no
    /// lease asked: the caller asked it (a command's grouped step, #4078).
    pub(crate) fn move_rules_step(&mut self, id: ProjectId, undo: bool) -> bool {
        move_rules_step(self, id, undo)
    }

    /// What a rule-history step of `id` keeps: its rules and router tool.
    pub(crate) fn rule_state_of(&self, id: ProjectId) -> Option<RuleState> {
        rule_state_of(self, id)
    }

    /// [`Self::replace_rules_of`] the active document's project.
    pub(super) fn replace_project_rules(
        &mut self,
        rules: Option<ProjectRules>,
        record: bool,
    ) -> Result<(), String> {
        replace_project_rules(self, rules, record)
    }

    /// Swap `id`'s rule set, flip it dirty (the explicit save writes it)
    /// and, for a fresh edit, remember the prior state for undo. `Err` is
    /// the lease refusal line (already in Messages): nothing changed.
    pub(crate) fn replace_rules_of(
        &mut self,
        id: ProjectId,
        rules: Option<ProjectRules>,
        record: bool,
    ) -> Result<(), String> {
        replace_rules_of(self, id, rules, record)
    }

    /// [`Self::replace_rules_of`] with the router tool diameter too: a
    /// fab preset's rules and router tool are one step, and an undo or
    /// redo restores both.
    pub(crate) fn replace_rule_state_of(
        &mut self,
        id: ProjectId,
        state: RuleState,
        record: bool,
    ) -> Result<(), String> {
        // A step (`record` false) was asked by `step_rules_of` (#3076).
        let edit = crate::extension::EditKind::Edit;
        if record && let Some(line) = self.refuse_if_project_leased(id, edit) {
            return Err(line);
        }
        // Any change to the rules (edit, undo, redo, store) outdates a diff
        // computed against the old ones.
        self.invalidate_pending_profile_update();
        let Some(before) = self.rule_state_of(id) else {
            return Ok(());
        };
        let min_slot_of = |state: &RuleState| state.rules.as_ref().and_then(|r| r.min_slot());
        let fab_moved = before.router_tool_diameter != state.router_tool_diameter
            || min_slot_of(&before) != min_slot_of(&state);
        let layout_of = |state: &RuleState| state.rules.as_ref().and_then(|r| r.layout.clone());
        let layout_moved = layout_of(&before) != layout_of(&state);
        let ds = &mut self.document_state;
        if record {
            ds.note_project_clean_state(id);
            let general = ds.general_history.entry(id).or_default();
            // Typing after this step is a step after it, not an older run.
            general.close_run();
            let position = general.position();
            ds.rules_history
                .entry(id)
                .or_default()
                .record_at(before, position);
        }
        if let Some(loaded) = ds.project_by_id_mut(id) {
            loaded.data.rules = state.rules;
            loaded
                .data
                .set_router_tool_diameter(state.router_tool_diameter);
        }
        ds.sync_project_history_dirty(id, true);
        if fab_moved {
            self.sync_board_sketch_fab();
        }
        // The layout rules decide findings on every sheet (#3666): the next
        // live check takes each open sheet whole, as a template change does.
        if layout_moved {
            self.ui_state.live_erc.recheck_every_sheet();
        }
        self.refresh_panel_ctx();
        Ok(())
    }
}

fn active_project_stores_rules(app: &Signex) -> bool {
    app.document_state
        .active_document_project()
        .is_some_and(|p| p.data.rules.is_some())
}

fn active_project_has_unreadable_rules(app: &Signex) -> bool {
    app.document_state
        .active_document_project()
        .is_some_and(|p| p.data.has_unreadable_rules())
}

fn erc_dialog_severity_counts(app: &Signex) -> [(signex_erc::Severity, usize); 4] {
    let stored = app
        .document_state
        .active_document_project()
        .and_then(|p| p.data.rules.as_ref())
        .map(|rules| signex_erc::project_rules::resolve(&rules.erc).severity);
    signex_erc::project_rules::severity_counts(
        stored
            .as_ref()
            .unwrap_or(&app.document_state.machine_rules.severity),
    )
}

fn handle_store_erc_rules_in_project(app: &mut Signex) -> Task<Message> {
    if app.active_project_stores_rules() {
        return Task::none();
    }
    if app.active_project_has_unreadable_rules() {
        crate::diagnostics::log_warning(
            "Not storing ERC rules: this project holds a rule set from a newer Signex that \
                 storing would replace.",
        );
        return Task::none();
    }
    let rules = app.seeded_project_rules();
    app.replace_project_rules(Some(rules), true)
        .ignore("a held project file refused it; the lease line is already in Messages");
    Task::none()
}

fn edit_project_erc_rules(app: &mut Signex, edit: impl FnOnce(&mut ErcRules)) -> bool {
    let Some(mut rules) = app
        .document_state
        .active_document_project()
        .and_then(|p| p.data.rules.clone())
    else {
        return false;
    };
    let before = rules.clone();
    edit(&mut rules.erc);
    // An edit that changes nothing (the selected severity clicked again)
    // records no undo step and leaves the project clean.
    if rules != before {
        app.replace_project_rules(Some(rules), true)
            .ignore("a held project file refused it; the lease line is already in Messages");
    }
    true
}

fn rerun_erc_after_rules_edit(app: &mut Signex, changed: bool) -> Task<Message> {
    if changed && !app.document_state.erc.violations_by_path.is_empty() {
        app.handle_run_erc()
    } else {
        Task::none()
    }
}

fn undo_project_rules(app: &mut Signex) -> bool {
    app.step_project_rules(true)
}

fn redo_project_rules(app: &mut Signex) -> bool {
    app.step_project_rules(false)
}

fn step_project_rules(app: &mut Signex, undo: bool) -> bool {
    match app.document_state.active_document_project().map(|p| p.id) {
        Some(id) => app.step_rules_of(id, undo),
        None => false,
    }
}

fn step_rules_of(app: &mut Signex, id: ProjectId, undo: bool) -> bool {
    // #4078: a step of a command's group moves the whole group.
    if let Some(group) = app.grouped_rules_step(id, undo) {
        return app.step_board_undo_group(group, undo);
    }
    // The rules are the project file's: a lease on it holds them (#3076).
    let kind = crate::app::document_lease::step_kind(undo);
    if app.refuse_if_project_leased(id, kind).is_some() {
        return false;
    }
    app.move_rules_step(id, undo)
}

fn move_rules_step(app: &mut Signex, id: ProjectId, undo: bool) -> bool {
    let step: HistoryStep = if undo {
        RulesHistory::undo
    } else {
        RulesHistory::redo
    };
    let Some(current) = app.rule_state_of(id) else {
        return false;
    };
    let Some(restored) = app
        .document_state
        .rules_history
        .get_mut(&id)
        .and_then(|history| step(history, current))
    else {
        return false;
    };
    // A step (`record` false) is never refused there: it was asked above.
    app.replace_rule_state_of(id, restored, false).is_ok()
}

fn rule_state_of(app: &Signex, id: ProjectId) -> Option<RuleState> {
    let data = &app.document_state.project_by_id(id)?.data;
    Some(RuleState {
        rules: data.rules.clone(),
        router_tool_diameter: data.router_tool_diameter(),
    })
}

fn replace_project_rules(
    app: &mut Signex,
    rules: Option<ProjectRules>,
    record: bool,
) -> Result<(), String> {
    match app.document_state.active_document_project().map(|p| p.id) {
        Some(id) => app.replace_rules_of(id, rules, record),
        None => {
            app.invalidate_pending_profile_update();
            Ok(())
        }
    }
}

fn replace_rules_of(
    app: &mut Signex,
    id: ProjectId,
    rules: Option<ProjectRules>,
    record: bool,
) -> Result<(), String> {
    let Some(router_tool_diameter) = app
        .document_state
        .project_by_id(id)
        .map(|p| p.data.router_tool_diameter())
    else {
        return Ok(());
    };
    let state = RuleState {
        rules,
        router_tool_diameter,
    };
    app.replace_rule_state_of(id, state, record)
}
