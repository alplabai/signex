//! The one-time move of BOM Studio's settings out of `prefs.json` (#3715,
//! DECISIONS 2026-12-09). A build before #3715 kept the overages
//! (`bom_overage`) and the Build quantity (`bom_boards`) per project file
//! in the preferences. When a BOM Studio tab opens (or the BOM dialog, for
//! the Build quantity), each value is copied into the project where the
//! project holds none yet, as one General step, so the project shows
//! unsaved changes. A read-only project takes no move.
//!
//! The entry is marked moved with what the project could not take (a
//! refused key, a value out of range or unreadable), and a save whose file
//! holds the settings as the project does cuts it down to that leftover. A
//! move undone by that save is not cut: the mark goes and the next open
//! moves again. Rules: `docs/BOM_STUDIO.md`, "Settings moved from the
//! preferences".

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use iced::Task;
use serde_json::{Map, Value};
use signex_engine::{GeneralStepRef, ProjectBomCommand};
use signex_i18n::{ids, t};
use signex_types::project::{
    BomSettingsRaw, DEFAULT_BOM_BUILD_QUANTITY, DEFAULT_BOM_OVERAGE, MAX_BOM_OVERAGE, ProjectData,
    bom_overage_line_key, parse_project_bytes,
};

use super::msg::BomStudioMsg;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::bom_boards::MovedEntry;
use crate::bom_overage::{LINES_FIELD, PROJECT_FIELD};

/// What an open moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BomPrefsMove {
    /// A BOM Studio tab: the overages and the Build quantity.
    All,
    /// The BOM dialog: the Build quantity.
    BuildQuantity,
}

/// What a move does with one preferences entry: the edits that copy what
/// the project lacks, and what the project cannot take, which stays.
struct Planned {
    steps: Vec<ProjectBomCommand>,
    leftover: Option<Value>,
}

/// A whole number of hundredths of a percent the project can keep.
fn takeable_overage(value: &Value) -> Option<u32> {
    let overage = u32::try_from(value.as_u64()?).ok()?;
    (overage <= MAX_BOM_OVERAGE).then_some(overage)
}

/// Plan the move of a `bom_overage` entry (the bare number, or
/// `{"project": .., "lines": {..}}`) into `data`. A value the project
/// already holds is taken (the project's wins); one it cannot take stays.
fn plan_overage(data: &ProjectData, entry: &Value) -> Planned {
    let (project, lines, mut rest) = match entry {
        Value::Object(fields) => {
            let mut rest = fields.clone();
            let project = rest.remove(PROJECT_FIELD);
            let lines = rest.remove(LINES_FIELD);
            (project, lines, rest)
        }
        bare => (Some(bare.clone()), None, Map::new()),
    };
    let mut steps = Vec::new();
    let mut project_left = None;
    if let Some(value) = project {
        match takeable_overage(&value) {
            Some(overage) if !data.holds_bom_overage() && overage != DEFAULT_BOM_OVERAGE => {
                steps.push(ProjectBomCommand::SetOverage(overage));
            }
            Some(_) => {}
            None => project_left = Some(value),
        }
    }
    let mut lines_left = Map::new();
    match lines {
        Some(Value::Object(lines)) => {
            // Lines are not edited over alternates this build cannot read.
            let readable = !data.has_unreadable_bom_alternates();
            let mut taken = BTreeSet::new();
            for (line, value) in lines {
                let key = bom_overage_line_key(&line).ok();
                let (Some(key), Some(overage), true) = (key, takeable_overage(&value), readable)
                else {
                    lines_left.insert(line, value);
                    continue;
                };
                if data.bom_line_overage(&key).is_none() && taken.insert(key.clone()) {
                    steps.push(ProjectBomCommand::SetLineOverage {
                        line: key,
                        overage: Some(overage),
                    });
                }
            }
        }
        Some(unreadable) => {
            rest.insert(LINES_FIELD.to_string(), unreadable);
        }
        None => {}
    }
    let leftover = if entry.is_object() {
        if let Some(value) = project_left {
            rest.insert(PROJECT_FIELD.to_string(), value);
        }
        if !lines_left.is_empty() {
            rest.insert(LINES_FIELD.to_string(), Value::Object(lines_left));
        }
        (!rest.is_empty()).then_some(Value::Object(rest))
    } else {
        project_left
    };
    Planned { steps, leftover }
}

/// Plan the move of a `bom_boards` entry, a whole number of boards.
fn plan_boards(data: &ProjectData, entry: &Value) -> Planned {
    let boards = entry
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|&n| n >= 1);
    let Some(boards) = boards else {
        return Planned {
            steps: Vec::new(),
            leftover: Some(entry.clone()),
        };
    };
    let copy = !data.holds_bom_build_quantity() && boards != DEFAULT_BOM_BUILD_QUANTITY;
    Planned {
        steps: copy
            .then_some(ProjectBomCommand::SetBuildQuantity(boards))
            .into_iter()
            .collect(),
        leftover: None,
    }
}

/// The settings a save must hold before the preferences are cut down.
fn saved_settings(data: &ProjectData) -> (BomSettingsRaw, BTreeMap<String, u32>) {
    (data.bom_settings_raw(), data.bom_line_overages())
}

impl Signex {
    /// Whether the move recorded in `entry` still holds for project `id`:
    /// nothing was copied, or its step is applied (not undone).
    fn bom_move_holds(&self, id: ProjectId, entry: &MovedEntry) -> bool {
        let Some(step) = entry.step else {
            return true;
        };
        let history = self.document_state.general_history.get(&id);
        history.is_some_and(|history| history.is_applied(step))
    }

    /// Whether the move of an entry of `id` is due: not marked, or marked
    /// by a move that was undone since.
    fn bom_move_due(&self, id: ProjectId, moved: Option<&MovedEntry>) -> bool {
        moved.is_none_or(|entry| !self.bom_move_holds(id, entry))
    }

    /// Move what `prefs.json` keeps for project `id` into the project: only
    /// where the project holds no value of its own, once per loaded project
    /// unless the move was undone. A read-only project takes nothing.
    pub(crate) fn move_bom_prefs_into_project(&mut self, id: ProjectId, what: BomPrefsMove) {
        if self.read_only_project_save(id).is_some() {
            return;
        }
        let Some(project) = self.document_state.project_by_id(id) else {
            return;
        };
        let key = crate::bom_boards::project_key(&project.path);
        let (overages, boards) = (
            &self.document_view.bom_overage,
            &self.document_view.bom_boards,
        );
        let overage_plan = overages
            .kept
            .get(&key)
            .filter(|_| what == BomPrefsMove::All)
            .filter(|_| self.bom_move_due(id, overages.moved.get(&id)))
            .map(|entry| plan_overage(&project.data, entry));
        let boards_plan = boards
            .kept
            .get(&key)
            .filter(|_| self.bom_move_due(id, boards.moved.get(&id)))
            .map(|entry| plan_boards(&project.data, entry));
        if overage_plan.is_none() && boards_plan.is_none() {
            return;
        }
        let steps: Vec<ProjectBomCommand> = [&overage_plan, &boards_plan]
            .into_iter()
            .flatten()
            .flat_map(|plan| plan.steps.iter().cloned())
            .collect();
        let Some(step) = self.apply_bom_prefs_move(id, steps) else {
            return;
        };
        let marked = |plan: Planned| MovedEntry {
            key: key.clone(),
            leftover: plan.leftover,
            step,
        };
        if let Some(plan) = overage_plan {
            let entry = marked(plan);
            self.document_view.bom_overage.moved.insert(id, entry);
        }
        if let Some(plan) = boards_plan {
            let entry = marked(plan);
            self.document_view.bom_boards.moved.insert(id, entry);
        }
    }

    /// Apply the move's edits as one step. `Some` with the step, or with
    /// `None` when there was nothing to copy; `None` when a lease or a
    /// refusal copied nothing, so the entries stay unmarked for a later
    /// open.
    fn apply_bom_prefs_move(
        &mut self,
        id: ProjectId,
        steps: Vec<ProjectBomCommand>,
    ) -> Option<Option<GeneralStepRef>> {
        if steps.is_empty() {
            return Some(None);
        }
        let from = signex_engine::step_mark();
        let refused = ids::BOM_STUDIO_SETTING_REFUSED;
        if self.bom_project_edit(id, &ProjectBomCommand::Steps(steps), refused) != Some(true) {
            return None;
        }
        let history = self.document_state.general_history.get(&id);
        Some(history.and_then(|history| history.step_since(from)))
    }

    /// A save of project `id` wrote `saved`. A move undone since is not
    /// cut: its mark goes, so the next open moves again. Else, when the
    /// file holds the BOM settings as the project does now, each moved
    /// entry is cut down to its leftover and the keys are rewritten off the
    /// UI thread. A save begun before the move, or a project edited since,
    /// waits for the next save.
    pub(crate) fn forget_moved_bom_prefs(&mut self, id: ProjectId, saved: &[u8]) -> Task<Message> {
        let view = &self.document_view;
        let undone =
            |entry: Option<&MovedEntry>| entry.is_some_and(|e| !self.bom_move_holds(id, e));
        let overage_undone = undone(view.bom_overage.moved.get(&id));
        let boards_undone = undone(view.bom_boards.moved.get(&id));
        if overage_undone {
            self.document_view.bom_overage.moved.remove(&id);
        }
        if boards_undone {
            self.document_view.bom_boards.moved.remove(&id);
        }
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
            .and_then(|entry| overages.keep_only(&entry.key, entry.leftover))
        {
            let sink = Arc::clone(&overages.store);
            writes.push(crate::io_ports::prefs::keep_merged(
                crate::bom_overage::PREFS_KEY,
                move || sink.write(&value),
                done,
            ));
        }
        let boards = &mut self.document_view.bom_boards;
        if let Some(value) = boards
            .moved
            .remove(&id)
            .and_then(|entry| boards.keep_only(&entry.key, entry.leftover))
        {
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
