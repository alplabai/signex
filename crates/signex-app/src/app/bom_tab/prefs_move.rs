//! The one-time move of BOM Studio's settings out of `prefs.json` (#3715,
//! DECISIONS 2026-12-09). A build before #3715 kept the overages
//! (`bom_overage`) and the Build quantity (`bom_boards`) per project file
//! in the preferences. When a BOM Studio tab opens (or the BOM dialog, for
//! the Build quantity), each value is copied into the project where the
//! project holds none yet, as one General step, so the project shows
//! unsaved changes. The preferences entry is dropped only after a save
//! whose file holds the settings as the project does then; until then a
//! discard loses nothing and the next session moves it again.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use iced::Task;
use signex_engine::ProjectBomCommand;
use signex_i18n::{ids, t};
use signex_types::project::{
    BomSettingsRaw, DEFAULT_BOM_BUILD_QUANTITY, DEFAULT_BOM_OVERAGE, MAX_BOM_OVERAGE, ProjectData,
    bom_overage_line_key, parse_project_bytes,
};

use super::msg::BomStudioMsg;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::bom_overage::BomOverageState;

/// What an open moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BomPrefsMove {
    /// A BOM Studio tab: the overages and the Build quantity.
    All,
    /// The BOM dialog: the Build quantity.
    BuildQuantity,
}

/// The edits that copy the kept overages of `project` into `data` where it
/// has none: the project's own, then each line's; and whether every kept
/// value is now in the project (copied, or held there already). A line key
/// no line can have, a value out of range, or lines over alternates this
/// build cannot read are left out, and then the preferences entry must
/// stay: dropping it after a save would lose them.
fn overage_steps(
    data: &ProjectData,
    kept: &BomOverageState,
    project: &Path,
) -> (Vec<ProjectBomCommand>, bool) {
    let mut steps = Vec::new();
    let mut is_complete = true;
    let overage = kept.overage_for(project).basis_points();
    if !data.holds_bom_overage() && overage != DEFAULT_BOM_OVERAGE {
        if overage <= MAX_BOM_OVERAGE {
            steps.push(ProjectBomCommand::SetOverage(overage));
        } else {
            is_complete = false;
        }
    }
    let lines = kept.line_overages_for(project);
    // Lines are not edited over alternates this build cannot read.
    if data.has_unreadable_bom_alternates() {
        return (steps, is_complete && lines.is_empty());
    }
    let mut taken = BTreeSet::new();
    for (line, overage) in lines {
        let overage = overage.basis_points();
        let Ok(line) = bom_overage_line_key(&line) else {
            is_complete = false;
            continue;
        };
        if data.bom_line_overage(&line).is_some() || !taken.insert(line.clone()) {
            continue;
        }
        if overage > MAX_BOM_OVERAGE {
            is_complete = false;
            continue;
        }
        steps.push(ProjectBomCommand::SetLineOverage {
            line,
            overage: Some(overage),
        });
    }
    (steps, is_complete)
}

/// The settings a save must hold before the preferences are dropped.
fn saved_settings(data: &ProjectData) -> (BomSettingsRaw, BTreeMap<String, u32>) {
    (data.bom_settings_raw(), data.bom_line_overages())
}

impl Signex {
    /// Move what `prefs.json` keeps for project `id` into the project, once
    /// per loaded project: only where the project holds no value of its own.
    pub(crate) fn move_bom_prefs_into_project(&mut self, id: ProjectId, what: BomPrefsMove) {
        let Some(project) = self.document_state.project_by_id(id) else {
            return;
        };
        let key = crate::bom_boards::project_key(&project.path);
        let (overages, boards) = (
            &self.document_view.bom_overage,
            &self.document_view.bom_boards,
        );
        let overage_due = what == BomPrefsMove::All
            && !overages.moved.contains_key(&id)
            && overages.kept.contains_key(&key);
        let boards_due = !boards.moved.contains_key(&id) && boards.kept.contains_key(&key);
        let mut steps = Vec::new();
        let mut overages_complete = true;
        if overage_due {
            let (moved, is_complete) = overage_steps(&project.data, overages, &project.path);
            steps.extend(moved);
            overages_complete = is_complete;
        }
        let quantity = boards.boards_for(&project.path);
        if boards_due
            && !project.data.holds_bom_build_quantity()
            && quantity != DEFAULT_BOM_BUILD_QUANTITY
        {
            steps.push(ProjectBomCommand::SetBuildQuantity(quantity));
        }
        if !(overage_due || boards_due) || !self.apply_bom_prefs_move(id, steps) {
            return;
        }
        // Only an entry moved whole is dropped after the next save.
        if overage_due && overages_complete {
            self.document_view.bom_overage.moved.insert(id, key.clone());
        }
        if boards_due {
            self.document_view.bom_boards.moved.insert(id, key);
        }
    }

    /// Apply the move's edits as one step. `true` when the project now
    /// holds them (or there was nothing to copy); a lease or a refusal
    /// copies nothing, so the entries stay for a later open.
    fn apply_bom_prefs_move(&mut self, id: ProjectId, steps: Vec<ProjectBomCommand>) -> bool {
        let refused = ids::BOM_STUDIO_SETTING_REFUSED;
        steps.is_empty()
            || self.bom_project_edit(id, &ProjectBomCommand::Steps(steps), refused) == Some(true)
    }

    /// A save of project `id` wrote `saved`: when the file holds the BOM
    /// settings as the project does now, drop the entries moved from
    /// `prefs.json` and rewrite the keys off the UI thread. A save begun
    /// before the move, or a project edited since, waits for the next save.
    pub(crate) fn forget_moved_bom_prefs(&mut self, id: ProjectId, saved: &[u8]) -> Task<Message> {
        let view = &self.document_view;
        if !view.bom_overage.moved.contains_key(&id) && !view.bom_boards.moved.contains_key(&id) {
            return Task::none();
        }
        let Some(project) = self.document_state.project_by_id(id) else {
            return Task::none();
        };
        let holds_now = parse_project_bytes(&project.path, saved, |_| false)
            .is_ok_and(|written| saved_settings(&written) == saved_settings(&project.data));
        if !holds_now {
            return Task::none();
        }
        let done = |result: Result<(), String>| Message::from(BomStudioMsg::PrefsForgotten(result));
        let mut writes = Vec::new();
        let overages = &mut self.document_view.bom_overage;
        if let Some(value) = overages
            .moved
            .remove(&id)
            .and_then(|key| overages.forget(&key))
        {
            let sink = Arc::clone(&overages.store);
            writes.push(crate::io_ports::prefs::keep_merged(
                crate::bom_overage::PREFS_KEY,
                move || sink.write(&value),
                done,
            ));
        }
        let boards = &mut self.document_view.bom_boards;
        if let Some(value) = boards.moved.remove(&id).and_then(|key| boards.forget(&key)) {
            let sink = Arc::clone(&boards.store);
            writes.push(crate::io_ports::prefs::keep_merged(
                crate::bom_boards::PREFS_KEY,
                move || sink.write(&value),
                done,
            ));
        }
        Task::batch(writes)
    }

    /// The preferences rewrite finished; a failure is said in Messages.
    pub(super) fn bom_prefs_forgotten(&mut self, result: Result<(), String>) {
        if let Err(why) = result {
            let line = t!(self.ui_state.i18n, ids::BOM_STUDIO_PREFS_NOT_FORGOTTEN, "why" => why);
            crate::diagnostics::log_error_line(line.into_string());
            self.sync_diagnostics_panel_ctx();
        }
    }
}
