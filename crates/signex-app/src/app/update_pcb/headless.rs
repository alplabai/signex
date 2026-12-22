//! The end of a run of `update_pcb_from_schematic` from operands (#2470).
//! Once its list is ready, a dry run is answered with it and an apply is
//! executed and answered with what was done; a run that failed on the way
//! (the board did not open, the read failed, Execute was refused) is
//! answered why. The caller is the socket request or the headless run that
//! waits on the ticket (`agent::deferred`).

use std::path::{Path, PathBuf};

use iced::Task;
use signex_engine::pcb::eco::EcoChangeList;
use signex_i18n::{Translatable, ids};

use super::answer::{AnswerFor, UpdatePcbAnswer};
use super::command::did_not_run;
use super::state::{UpdatePcbCore, UpdatePcbJob, UpdatePcbRun, file_name};

use crate::app::agent::WaitingCommand;
use crate::app::command::CommandOutcome;
use crate::app::core::undo_groups::LeftInPlace;
use crate::app::{Message, Signex};

fn refusal(reason: Translatable) -> CommandOutcome {
    CommandOutcome::Disabled { reason }
}

/// Which state a step acts on: the run from operands (`agent`) or the
/// person's dialog (`ui_state`). Both can be open at once (#3688): the
/// dialog never refuses a run (ADR-0006: no UI state decides a core
/// command), so every step names the one it serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum UpdatePcbSlot {
    Run,
    Dialog,
}

/// A design read to start: the slot it serves, and the list it replaces
/// (a Refresh keeps that list's ticks).
pub(super) struct UpdatePcbRead {
    pub(super) slot: UpdatePcbSlot,
    pub(super) list: Option<EcoChangeList>,
}

/// The core of `slot`, to change. It borrows the two slots only, so the
/// caller still reads the rest of `ui_state` (the language) while it holds
/// the core.
pub(super) fn slot_core_mut<'a>(
    slot: UpdatePcbSlot,
    run: &'a mut Option<Box<UpdatePcbRun>>,
    dialog: &'a mut Option<Box<super::UpdatePcbState>>,
) -> Option<&'a mut UpdatePcbCore> {
    match slot {
        UpdatePcbSlot::Run => run.as_deref_mut().map(|run| &mut run.core),
        UpdatePcbSlot::Dialog => dialog.as_deref_mut().map(|dialog| &mut dialog.core),
    }
}

impl Signex {
    /// The list of `slot` is ready: a run from operands is answered; a
    /// dialog state that executes on its own (a headless apply) executes.
    pub(super) fn finish_update_pcb_list(&mut self, slot: UpdatePcbSlot) -> Task<Message> {
        finish_update_pcb_list(self, slot)
    }

    /// The pass after every update: a run from operands that failed on the
    /// way is answered why.
    pub(crate) fn answer_failed_update_pcb_run(&mut self) -> Task<Message> {
        answer_failed_update_pcb_run(self)
    }

    /// A run that failed before its command returned: its state goes and the
    /// command answers the reason itself.
    pub(super) fn take_failed_update_pcb_run(&mut self) -> Option<String> {
        take_failed_update_pcb_run(self)
    }

    fn failed_update_pcb_run(&self) -> Option<(WaitingCommand, String)> {
        failed_update_pcb_run(self)
    }

    /// The call of the run from operands waiting, if any: it is held with
    /// the agent's deferred work, apart from the dialog (#2987, #3032).
    fn update_pcb_run(&self) -> Option<UpdatePcbJob> {
        update_pcb_run(self)
    }

    /// Whether a run from operands is waiting.
    pub(super) fn is_update_pcb_run(&self) -> bool {
        is_update_pcb_run(self)
    }

    /// Whether `slot`'s Execute is the person's (#4175): the dialog's, or a
    /// run they replayed from the Command Log. A command client's is not.
    pub(super) fn update_pcb_is_persons(&self, slot: UpdatePcbSlot) -> bool {
        update_pcb_is_persons(self, slot)
    }

    fn drop_update_pcb_run(&mut self) {
        drop_update_pcb_run(self)
    }

    /// The state of `slot`, whose list the next steps of that slot act on.
    pub(super) fn update_pcb_core(&self, slot: UpdatePcbSlot) -> Option<&UpdatePcbCore> {
        update_pcb_core(self, slot)
    }

    /// [`Self::update_pcb_core`], to change.
    pub(super) fn update_pcb_core_mut(
        &mut self,
        slot: UpdatePcbSlot,
    ) -> Option<&mut UpdatePcbCore> {
        slot_core_mut(
            slot,
            &mut self.agent.update_pcb_run,
            &mut self.ui_state.update_pcb,
        )
    }

    /// The slot whose read is job `job`; `None` for a read no state waits
    /// on any more. Job numbers are unique across both slots.
    pub(super) fn update_pcb_slot_of(&self, job: u64) -> Option<UpdatePcbSlot> {
        update_pcb_slot_of(self, job)
    }

    /// Execute ends what it served: the run's state or the dialog's.
    pub(super) fn end_update_pcb_for(&mut self, slot: UpdatePcbSlot) {
        end_update_pcb_for(self, slot)
    }

    /// What the run acts on, for a turned-away journal line: the board, else
    /// the project file.
    fn update_pcb_run_target(&self) -> PathBuf {
        update_pcb_run_target(self)
    }

    /// The answer to the ready list: the list itself for a dry run, else
    /// Execute runs it (one labelled undo step) and the list says what it
    /// did. The state goes either way.
    fn answer_update_pcb_list(&mut self, dry_run: bool) -> (CommandOutcome, Task<Message>) {
        answer_update_pcb_list(self, dry_run)
    }

    fn update_pcb_answer(
        &self,
        list: &EcoChangeList,
        (project, board): (&Path, &Path),
        dry_run: bool,
        execute_blocked: Option<String>,
        written: (Vec<String>, Vec<LeftInPlace>),
    ) -> CommandOutcome {
        update_pcb_answer(
            self,
            list,
            (project, board),
            dry_run,
            execute_blocked,
            written,
        )
    }
}

fn finish_update_pcb_list(app: &mut Signex, slot: UpdatePcbSlot) -> Task<Message> {
    if slot == UpdatePcbSlot::Dialog {
        return app.execute_update_pcb(UpdatePcbSlot::Dialog);
    }
    let Some(UpdatePcbJob {
        waiting, dry_run, ..
    }) = app.update_pcb_run()
    else {
        return Task::none();
    };
    let target = app.update_pcb_run_target();
    let mut follow = Task::none();
    let answered = app.finish_waiting_command(waiting, &target, |app| {
        let (outcome, task) = app.answer_update_pcb_list(dry_run);
        follow = task;
        outcome
    });
    // Turned away at the gate (connections off meanwhile): the run ends.
    app.drop_update_pcb_run();
    Task::batch([answered, follow])
}

fn answer_failed_update_pcb_run(app: &mut Signex) -> Task<Message> {
    let Some((waiting, why)) = app.failed_update_pcb_run() else {
        return Task::none();
    };
    let target = app.update_pcb_run_target();
    app.drop_update_pcb_run();
    app.finish_completed_command(waiting, &target, |_| refusal(did_not_run(why)))
}

fn take_failed_update_pcb_run(app: &mut Signex) -> Option<String> {
    let (_, why) = app.failed_update_pcb_run()?;
    app.drop_update_pcb_run();
    Some(why)
}

fn failed_update_pcb_run(app: &Signex) -> Option<(WaitingCommand, String)> {
    let run = app.agent.update_pcb_run.as_deref()?;
    Some((run.call.waiting.clone(), run.core.failure()?.to_string()))
}

fn update_pcb_run(app: &Signex) -> Option<UpdatePcbJob> {
    app.agent
        .update_pcb_run
        .as_deref()
        .map(|run| run.call.clone())
}

fn is_update_pcb_run(app: &Signex) -> bool {
    app.agent.update_pcb_run.is_some()
}

fn update_pcb_is_persons(app: &Signex, slot: UpdatePcbSlot) -> bool {
    match slot {
        UpdatePcbSlot::Dialog => true,
        UpdatePcbSlot::Run => (app.agent.update_pcb_run.as_deref())
            .is_some_and(|run| !run.call.waiting.origin.is_agent()),
    }
}

fn drop_update_pcb_run(app: &mut Signex) {
    app.agent.update_pcb_run = None;
}

fn update_pcb_core(app: &Signex, slot: UpdatePcbSlot) -> Option<&UpdatePcbCore> {
    match slot {
        UpdatePcbSlot::Run => app.agent.update_pcb_run.as_deref().map(|run| &run.core),
        UpdatePcbSlot::Dialog => (app.ui_state.update_pcb.as_deref()).map(|d| &d.core),
    }
}

fn update_pcb_slot_of(app: &Signex, job: u64) -> Option<UpdatePcbSlot> {
    [UpdatePcbSlot::Run, UpdatePcbSlot::Dialog]
        .into_iter()
        .find(|slot| {
            app.update_pcb_core(*slot)
                .is_some_and(|core| core.job == job)
        })
}

fn end_update_pcb_for(app: &mut Signex, slot: UpdatePcbSlot) {
    match slot {
        UpdatePcbSlot::Run => app.drop_update_pcb_run(),
        UpdatePcbSlot::Dialog => app.ui_state.update_pcb = None,
    }
}

fn update_pcb_run_target(app: &Signex) -> PathBuf {
    let Some(state) = app.update_pcb_core(UpdatePcbSlot::Run) else {
        return PathBuf::new();
    };
    let project = app.document_state.project_by_id(state.project);
    state
        .board
        .clone()
        .or_else(|| project.map(|p| p.path.clone()))
        .unwrap_or_default()
}

fn answer_update_pcb_list(app: &mut Signex, dry_run: bool) -> (CommandOutcome, Task<Message>) {
    let Some(state) = app.update_pcb_core(UpdatePcbSlot::Run) else {
        return (refusal(ids::UPDATE_PCB_NOT_IN_PROJECT.into()), Task::none());
    };
    let project = app
        .document_state
        .project_by_id(state.project)
        .map(|p| p.path.clone())
        .unwrap_or_default();
    let (Some(list), Some(board)) = (state.ready_list().cloned(), state.board.clone()) else {
        app.drop_update_pcb_run();
        return (refusal(ids::UPDATE_PCB_NO_BOARD.into()), Task::none());
    };
    // Exit criterion 3: the classes, read before an apply puts them.
    let mut net_classes = app.update_pcb_class_names(state);
    let snapshot = state.snapshot.clone();
    if dry_run {
        let en_us = signex_i18n::I18n::en_us();
        // Why the apply would be refused, in Execute's order (#4180).
        let blocked = app
            .update_pcb_execute_block_in(UpdatePcbSlot::Run, &en_us)
            .or_else(|| app.update_pcb_draft_refusal(UpdatePcbSlot::Run));
        app.drop_update_pcb_run();
        let written = (net_classes, Vec::new());
        let outcome = app.update_pcb_answer(&list, (&project, &board), true, blocked, written);
        return (outcome, Task::none());
    }
    // #4078: a board the run opened behind the person's tab stays open
    // when its group is reverted (the net classes and rules go back).
    let opened = (app.agent.update_pcb_run.as_deref()).is_some_and(|run| run.opened_board);
    let task = app.execute_update_pcb(UpdatePcbSlot::Run);
    // A class step that failed after the board step is a Messages
    // warning, as for the rules; the answer leaves out what it did not
    // put.
    if let Some(edit) = (snapshot.as_deref()).and_then(|s| app.update_pcb_class_edit(&board, s)) {
        let missed = super::classes_from_schematic::classes_in(&edit);
        net_classes.retain(|class| !missed.contains(class));
    }
    let left_in_place: Vec<LeftInPlace> = (opened.then(|| LeftInPlace::document_opened(&board)))
        .into_iter()
        .collect();
    let written = (net_classes, left_in_place);
    let outcome = match app.agent.update_pcb_run.take().map(|run| run.core) {
        None => app.update_pcb_answer(&list, (&project, &board), false, None, written),
        Some(left) => match left.failure() {
            Some(why) => refusal(did_not_run(why)),
            None => refusal(
                Translatable::new(ids::UPDATE_PCB_BOARD_MISSING).arg("board", file_name(&board)),
            ),
        },
    };
    (outcome, task)
}

fn update_pcb_answer(
    app: &Signex,
    list: &EcoChangeList,
    (project, board): (&Path, &Path),
    dry_run: bool,
    execute_blocked: Option<String>,
    (net_classes, left_in_place): (Vec<String>, Vec<LeftInPlace>),
) -> CommandOutcome {
    let board_revision = app
        .document_state
        .board_engine(board)
        .map_or(list.revision, |engine| engine.revision());
    let at = AnswerFor {
        dry_run,
        project,
        board,
        board_revision,
        execute_blocked,
        net_classes,
        left_in_place,
    };
    match serde_json::to_value(UpdatePcbAnswer::of(list, at)) {
        Ok(value) => CommandOutcome::Answered(value),
        Err(error) => refusal(did_not_run(error.to_string())),
    }
}
