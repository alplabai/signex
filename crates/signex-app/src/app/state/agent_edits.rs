//! What an agent's edit list (#2178) keeps in the app while it runs and after:
//! the sheet it targets, the repaint it owes that sheet, and the label of each
//! undo step it made. See `docs/AGENT_EDITS.md`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_engine::{DocumentPatch, UndoGroupId};
use signex_i18n_ids::Translatable;

use super::reads::SheetReads;
use super::{DocumentState, ProjectId};
pub(crate) use crate::app::core::call_steps::CallSteps;
use crate::app::core::joined_sheet::JoinedSheet;
use crate::app::core::origin::Origin;

/// What the plan of an edit needs of its project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditNeeds {
    /// The project as its files and open sheets have it: not while a branch
    /// switch runs, nor behind one. No sheet is read.
    OneState,
    /// That, and every sheet of it.
    Sheets,
}

/// The sheets of a project read for the plan of an edit.
#[derive(Debug)]
pub(crate) struct EditSheets {
    pub(crate) project: ProjectId,
    /// The reads, or why there are none.
    pub(crate) sheets: Result<SheetReads, Translatable>,
}

#[derive(Debug, Default)]
pub struct AgentEdits {
    /// The sheet an edit list is running on. Set only for the length of one
    /// `apply_edits` call; a placement reads and writes this sheet's engine
    /// instead of the active one, and what it would refresh waits in `owed`.
    pub(crate) target: Option<PathBuf>,
    /// Every sheet the running list edits (more than one when its edits name
    /// other sheets of the project); empty outside a list.
    pub(crate) touched: Vec<PathBuf>,
    /// Sheets an edit brought into the running step without naming them
    /// (#2501: `sync_sheet_entries direction=to_sheet` writes the child).
    /// Each holds an open transaction until the step commits or rolls back.
    pub(crate) joined: Vec<JoinedSheet>,
    /// Whether an edit list (not one placement naming a `document`) is running.
    pub(crate) listing: bool,
    /// What the running edit's checks read off the UI thread, set while it
    /// runs on completion of those reads (#2199, `command::edit_reads`).
    pub(crate) reads: Option<std::sync::Arc<crate::app::command::EditReads>>,
    /// Set by a check that needed the project's closed sheets, not read yet:
    /// the command is run again once they are (`run_operands`).
    pub(crate) project_wanted: std::cell::Cell<bool>,
    /// Set by a plan that needs this project, or its sheets, closed ones too
    /// ([`DocumentState::edit_sheets`]): they are read and the command is run
    /// again.
    pub(crate) sheets_wanted: std::cell::Cell<Option<(ProjectId, EditNeeds)>>,
    /// Set by a check that would have joined sheets of two states of the
    /// project (#4445): `run_operands` waits or says why it is refused.
    pub(crate) is_unsettled: std::cell::Cell<bool>,
    /// What was read for it (nothing for `EditNeeds::OneState`), set while the
    /// command runs again.
    pub(crate) sheets: Option<EditSheets>,
    /// The reuse listing a command that names a snippet or template by name
    /// runs on, set while it runs again once the listing landed (#3756).
    pub(crate) reuse_listing: Option<std::sync::Arc<signex_types::reuse::ReuseListing>>,
    /// The last ticket handed to an edit waiting for its reads.
    pub(crate) tickets: u64,
    /// Edits and checks waiting for their reads or their run: a branch
    /// switch does not start while one is in flight (#3076).
    pub(crate) in_flight: usize,
    /// The outcome of each waiting edit that ran, by ticket, until the caller
    /// that is not the agent socket (a headless run) takes it.
    pub(crate) finished: HashMap<u64, signex_commands::CommandOutcome>,
    /// A headless command run again after its read (#3756, #3792) that
    /// waits once more: its first ticket, and the ticket it waits on.
    pub(crate) moved: HashMap<u64, u64>,
    /// What the edits so far changed on the target sheet, refreshed once at
    /// the end.
    pub(crate) owed: DocumentPatch,
    /// The Undo label of each undo step an agent made ("Command client: ...").
    pub(crate) labels: HashMap<UndoGroupId, String>,
    /// Who made each of those steps, for the steps an agent made.
    pub(crate) origins: HashMap<UndoGroupId, Origin>,
    /// The undo group the newest recorded step made; the journal reads it
    /// after a command to name the step.
    pub(crate) last_group: Option<UndoGroupId>,
    /// The edits of each `apply_edits` call, by its group (#4132).
    pub(crate) sub_steps: HashMap<UndoGroupId, CallSteps>,
    /// The name of the refusal the running request answered with, when it
    /// has one (#4132); the reply line carries it as `code`.
    pub(crate) refusal_code: Option<&'static str>,
    /// The pending ghost of each sheet an agent previewed edits on
    /// (`state/edit_preview.rs`); a sheet change or the drop of the sheet's
    /// engine drops its entry, a rename moves it.
    pub(crate) previews: HashMap<PathBuf, crate::app::core::edit_preview::EditPreview>,
}

impl AgentEdits {
    /// Remember an agent's undo step: its label and who made it.
    pub(crate) fn record_step(&mut self, group: UndoGroupId, label: String, origin: &Origin) {
        self.labels.insert(group, label);
        self.last_group = Some(group);
        if origin.is_agent() {
            self.origins.insert(group, origin.clone());
        }
    }

    /// Forget a step that was taken back.
    pub(crate) fn forget_step(&mut self, group: UndoGroupId) {
        self.labels.remove(&group);
        self.origins.remove(&group);
        self.sub_steps.remove(&group);
    }

    /// The label and origin of `group` as Messages says them, "Command
    /// client: x on y (command client, pid 12)"; `None` when it is not an
    /// agent's step.
    pub(crate) fn step_text(&self, group: UndoGroupId) -> Option<String> {
        let label = self.labels.get(&group)?;
        Some(match self.origins.get(&group).and_then(Origin::describe) {
            Some(origin) => format!("{label} ({origin})"),
            None => label.clone(),
        })
    }
}

impl DocumentState {
    /// Whether a check asked for the project's closed sheets since the last
    /// call, and forget that it did.
    pub(crate) fn take_project_wanted(&self) -> bool {
        self.agent_edits.project_wanted.take()
    }

    /// The project a plan asked for since the last call, with what it needs,
    /// forget that it did.
    pub(crate) fn take_sheets_wanted(&self) -> Option<(ProjectId, EditNeeds)> {
        self.agent_edits.sheets_wanted.take()
    }

    /// Give the plan of an edit the sheets read for it; `None` takes them
    /// away once it ran.
    pub(crate) fn give_edit_sheets(&mut self, sheets: Option<EditSheets>) {
        self.agent_edits.sheets = sheets;
    }

    /// Whether a check found the project in two states since the last call,
    /// and forget that it did.
    pub(crate) fn take_unsettled(&self) -> bool {
        self.agent_edits.is_unsettled.take()
    }

    /// Keep `steps`, the edits of the call that landed as `group` (#4132).
    pub(crate) fn keep_call_steps(
        &mut self,
        group: UndoGroupId,
        steps: Vec<signex_engine::SubStep>,
    ) {
        let call = CallSteps {
            steps,
            reverted: Vec::new(),
        };
        self.agent_edits.sub_steps.insert(group, call);
    }

    /// The document at `old` moved to `new`: the edits each call recorded on
    /// it follow, so a partial revert and the provenance query find them at
    /// the new path, and a sheet that later opens at `old` has none.
    pub(crate) fn rekey_call_steps(&mut self, old: &Path, new: &Path) {
        let calls = self.agent_edits.sub_steps.values_mut();
        for step in calls.flat_map(|call| call.steps.iter_mut()) {
            step.move_sheet(old, new);
        }
    }

    /// Mark the edits `listed` of `group` as taken back by `step` (#4132).
    pub(crate) fn mark_edits_reverted(
        &mut self,
        group: UndoGroupId,
        listed: &[usize],
        step: UndoGroupId,
    ) {
        if let Some(call) = self.agent_edits.sub_steps.get_mut(&group) {
            call.reverted
                .extend(listed.iter().map(|index| (*index, step)));
        }
    }

    /// The running request was refused with the name `code` (#4132).
    pub(crate) fn note_refusal_code(&mut self, code: &'static str) {
        self.agent_edits.refusal_code = Some(code);
    }

    /// A new request starts: no refusal name is held (#4132).
    pub(crate) fn clear_refusal_code(&mut self) {
        self.agent_edits.refusal_code = None;
    }

    /// The name of the refusal the last request answered with, if any.
    pub(crate) fn refusal_code(&self) -> Option<&'static str> {
        self.agent_edits.refusal_code
    }

    /// [`Self::refusal_code`], taken.
    pub(crate) fn take_refusal_code(&mut self) -> Option<&'static str> {
        self.agent_edits.refusal_code.take()
    }

    /// The sheet an edit acts on: the agent's target while its list runs,
    /// else the active sheet.
    pub(crate) fn edit_path(&self) -> Option<&Path> {
        self.agent_edits
            .target
            .as_deref()
            .or(self.active_path.as_deref())
    }

    /// The engine of [`Self::edit_path`].
    pub(crate) fn edit_engine(&self) -> Option<&signex_engine::Engine> {
        self.engines.get(self.edit_path()?)
    }

    /// The engine of [`Self::edit_path`], for a write.
    pub(crate) fn edit_engine_mut(&mut self) -> Option<&mut signex_engine::Engine> {
        let path = self.edit_path()?.to_path_buf();
        self.engines.get_mut(&path)
    }

    /// Whether an agent's edit list is running.
    pub(crate) fn agent_edit_running(&self) -> bool {
        self.agent_edits.target.is_some()
    }

    /// An answer that waits on work off the UI thread started (#4114): one
    /// more in flight, taken back by `agent_edit_landed`.
    pub(crate) fn agent_edit_started(&mut self) {
        self.agent_edits.in_flight += 1;
    }

    /// An agent edit's reads or a check's run landed (or was refused): one
    /// fewer in flight.
    pub(crate) fn agent_edit_landed(&mut self) {
        self.agent_edits.in_flight = self.agent_edits.in_flight.saturating_sub(1);
    }

    /// A new ticket for an agent request that waits (#2274: an approval).
    pub(crate) fn next_agent_ticket(&mut self) -> u64 {
        self.agent_edits.tickets += 1;
        self.agent_edits.tickets
    }

    /// The headless run waiting on `ticket` takes its outcome from `next`:
    /// the command, run again, waits on that ticket now (#3756).
    pub(crate) fn move_finished_edit(&mut self, ticket: u64, next: u64) {
        self.agent_edits.moved.insert(ticket, next);
    }

    /// The ticket the run waiting on `ticket` moved to, taken.
    pub(crate) fn take_moved_edit(&mut self, ticket: u64) -> Option<u64> {
        self.agent_edits.moved.remove(&ticket)
    }

    /// Put `listing` as the reuse listing a by-name command runs on (#3756),
    /// `None` to take it away; returns the one it replaced.
    pub(crate) fn swap_reuse_listing(
        &mut self,
        listing: Option<std::sync::Arc<signex_types::reuse::ReuseListing>>,
    ) -> Option<std::sync::Arc<signex_types::reuse::ReuseListing>> {
        std::mem::replace(&mut self.agent_edits.reuse_listing, listing)
    }
}
