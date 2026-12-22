//! Which undo group a command request landed in (#2959): the `undo_group` of
//! [`RequestOutcome::Ran`].
//!
//! No handler reports its group. The request path reads it from outside:
//!
//! 1. A command that mints its own group (`mint_undo_group`: board and
//!    project-wide edits, annotate, an agent's `apply_edits`, ...) bumps
//!    `DocumentState::next_undo_group`. A run that moved that counter landed
//!    in the newest id it minted, provided some history still holds it (a
//!    rolled-back run leaves none). On the headless and command-channel surfaces the
//!    plain steps it left beside that group join it (#4146).
//! 2. A command that lands a plain step (`delete_selection`, z-order,
//!    `color_net`, ...) leaves an edit with no group. On the headless and
//!    agent surfaces, the run then gives every step it recorded (found by the
//!    step mark, the way provenance finds them) a fresh `Command` group and
//!    records it, so Undo moves those steps as one, in the window too. The
//!    window surface keeps its plain steps: Ctrl+Z on the person's own edits
//!    is unchanged, and nothing there reads the outcome. The steps of the
//!    person's typed drafts an edit list lands first are not the run's, so
//!    they are left out (#3615).
//!
//! A group starts from sheet and board steps, or from the steps a run made
//! in a project's net-class and rules histories (#4078): those carry its
//! group, and Undo and `revert` move them with it. A run whose only effect
//! is a net-class pick, a project setting or a library row steps another
//! history and reports `None`. What the run left in place (`left_in_place`,
//! a board it opened) is kept with its group, so `revert` names it again.

use super::{RequestOutcome, RequestSurface};
use crate::app::Signex;

/// What a run is measured against: the step mark and the group counter at its
/// start, and the group its steps join when its client named one (#4166).
#[derive(Clone, Copy)]
pub(crate) struct RunWatch {
    mark: signex_engine::StepMark,
    minted: u64,
    join: Option<signex_engine::UndoGroupId>,
}

impl RunWatch {
    /// This watch, with the run's steps joining `join` (`join_group`,
    /// checked by `request/join_group.rs` before the run).
    pub(crate) fn joining(self, join: Option<signex_engine::UndoGroupId>) -> Self {
        Self { join, ..self }
    }
}

impl Signex {
    pub(crate) fn watch_run(&self) -> RunWatch {
        watch_run(self)
    }

    /// `outcome` with the undo group its run landed in, when it ran.
    pub(crate) fn with_landed_group(
        &mut self,
        outcome: RequestOutcome,
        watch: RunWatch,
        surface: RequestSurface,
    ) -> RequestOutcome {
        with_landed_group(self, outcome, watch, surface)
    }

    /// `watch` past the person's drafts an edit list landed in the run: those
    /// steps are the person's own, never the run's group (#3615).
    fn past_person_drafts(&mut self, watch: RunWatch) -> RunWatch {
        past_person_drafts(self, watch)
    }

    fn landed_group(
        &mut self,
        watch: RunWatch,
        surface: RequestSurface,
    ) -> Option<signex_engine::UndoGroupId> {
        landed_group(self, watch, surface)
    }

    /// Put the plain steps recorded after `mark` into one new group and
    /// record which sheets and boards hold it. `None` (no id spent) when the
    /// run recorded none.
    fn group_plain_steps(
        &mut self,
        mark: signex_engine::StepMark,
    ) -> Option<signex_engine::UndoGroupId> {
        group_plain_steps(self, mark)
    }
}

impl Signex {
    /// The Undo label of a step `command` makes for a command client, in
    /// en-US: it is also answered to the client.
    pub(crate) fn client_step_label(
        &self,
        command: &crate::keymap::AppCommandId,
        args: &crate::app::command::CommandArgs,
    ) -> String {
        client_step_label(self, command, args)
    }

    /// Record `group`, the group a command-channel run landed in, as a step
    /// of the client that ran it as `origin`, with `label` (#4075), so
    /// `revert` can take it back. A step already recorded (an `apply_edits`
    /// call, a one-step command) keeps its own label, and a run with a
    /// person's origin records nothing.
    pub(crate) fn record_client_step(
        &mut self,
        group: signex_engine::UndoGroupId,
        label: String,
        origin: &crate::app::agent::Origin,
    ) {
        record_client_step(self, group, label, origin)
    }

    /// A socket request that waited for its reads ran `outcome` (#4075):
    /// read the group its run made since `watch`, as for one that did not
    /// wait, and record it as the client's step under `label`.
    pub(crate) fn land_waited_client_run(
        &mut self,
        command: &crate::keymap::AppCommandId,
        outcome: crate::app::command::CommandOutcome,
        (watch, label): (RunWatch, String),
        origin: &crate::app::agent::Origin,
    ) -> RequestOutcome {
        land_waited_client_run(self, command, outcome, (watch, label), origin)
    }

    /// A socket request that waited for its reads ran and now waits again
    /// on `next` (#4166): for its DRC check, its edit landed, so its steps
    /// join the group it named or get one of their own, recorded as the
    /// client's step under `label`; for more reads, a joining run's steps go
    /// back until it runs. `Waiting` on `next`, or a refusal: of a join that
    /// could not fold, with nothing changed, or of a run whose steps a board
    /// could not take back, whose reason says the board may still hold the
    /// change.
    pub(crate) fn land_waited_deferral(
        &mut self,
        next: u64,
        (watch, label): (RunWatch, String),
        origin: &crate::app::agent::Origin,
    ) -> RequestOutcome {
        land_waited_deferral(self, next, (watch, label), origin)
    }
}

fn land_waited_deferral(
    app: &mut Signex,
    next: u64,
    (watch, label): (RunWatch, String),
    origin: &crate::app::agent::Origin,
) -> RequestOutcome {
    let surface = RequestSurface::Agent(super::AgentGatePassed::after_gate());
    let waiting = RequestOutcome::Waiting { ticket: next };
    let read = app.with_landed_group(waiting, watch, surface);
    if matches!(read, RequestOutcome::Waiting { .. })
        && let Some(group) = app.copper_check_group(next)
    {
        app.record_client_step(group, label, origin);
    }
    read
}

fn record_client_step(
    app: &mut Signex,
    group: signex_engine::UndoGroupId,
    label: String,
    origin: &crate::app::agent::Origin,
) {
    let edits = &app.document_state.agent_edits;
    if edits.labels.contains_key(&group) || !origin.is_agent() {
        return;
    }
    app.document_state.record_agent_step(group, label, origin);
}

fn land_waited_client_run(
    app: &mut Signex,
    command: &crate::keymap::AppCommandId,
    outcome: crate::app::command::CommandOutcome,
    (watch, label): (RunWatch, String),
    origin: &crate::app::agent::Origin,
) -> RequestOutcome {
    let surface = RequestSurface::Agent(super::AgentGatePassed::after_gate());
    let read = RequestOutcome::of(command.as_str(), outcome);
    let read = app.with_landed_group(read, watch, surface);
    if let Some(group) = read.undo_group() {
        app.record_client_step(group, label, origin);
    }
    super::join_group::with_join_answer(read, watch.join)
}

fn client_step_label(
    app: &Signex,
    command: &crate::keymap::AppCommandId,
    args: &crate::app::command::CommandArgs,
) -> String {
    use signex_i18n::ids;
    let command: (&str, signex_i18n::Arg) = ("command", command.as_str().into());
    let en_us = signex_i18n::I18n::off_screen();
    match crate::app::command::document_operands::named(app, args) {
        Ok(entry) => en_us.message_plain(
            ids::COMMAND_LOG_CLIENT_STEP,
            &[command, ("document", entry.name.into())],
        ),
        Err(_) => en_us.message_plain(ids::COMMAND_LOG_CLIENT_STEP_BARE, &[command]),
    }
}

fn watch_run(app: &Signex) -> RunWatch {
    RunWatch {
        mark: signex_engine::step_mark(),
        minted: app.document_state.next_undo_group,
        join: None,
    }
}

fn with_landed_group(
    app: &mut Signex,
    outcome: RequestOutcome,
    watch: RunWatch,
    surface: RequestSurface,
) -> RequestOutcome {
    let watch = app.past_person_drafts(watch);
    // #4166: a run joining its client's group, which minted none itself
    // (none of `JOINS_UNDO_GROUP` does; one that did keeps its own).
    let join = watch.join.filter(|_| {
        app.document_state.next_undo_group == watch.minted
            && !matches!(surface, RequestSurface::Gui { .. })
    });
    let landed = match join {
        Some(join) => super::joined_run::landed_joined(app, outcome, watch.mark, join),
        None => landed_plain(app, outcome, watch, surface),
    };
    if watch.join.is_some() {
        app.document_state.release_join_depths();
    }
    // #4078: what the answer says the run left in place, kept with its
    // group so `revert` names it again.
    if let RequestOutcome::Answered {
        data,
        undo_group: Some(group),
    } = &landed
    {
        app.document_state.note_left_in_place(*group, data);
    }
    landed
}

fn landed_plain(
    app: &mut Signex,
    outcome: RequestOutcome,
    watch: RunWatch,
    surface: RequestSurface,
) -> RequestOutcome {
    // A query records no step and mints no group, so it finds none.
    match outcome {
        RequestOutcome::Ran { undo_group: None } => RequestOutcome::Ran {
            undo_group: app.landed_group(watch, surface),
        },
        RequestOutcome::Answered {
            data,
            undo_group: None,
        } => RequestOutcome::Answered {
            data,
            undo_group: app.landed_group(watch, surface),
        },
        // A route or a drag landed and waits only for its answer's DRC check
        // (#4114): its steps are grouped now, as an answer at once groups them.
        // #4166: the group is kept for its answer and the client's step.
        RequestOutcome::Waiting { ticket } if app.owes_copper_check(ticket) => {
            if let Some(group) = app.landed_group(watch, surface) {
                app.note_copper_check_group(ticket, group);
            }
            RequestOutcome::Waiting { ticket }
        }
        other => other,
    }
}

fn past_person_drafts(app: &mut Signex, watch: RunWatch) -> RunWatch {
    let drafts = app.agent.drafts_landed.take();
    RunWatch {
        mark: drafts.map_or(watch.mark, |landed| landed.max(watch.mark)),
        ..watch
    }
}

fn landed_group(
    app: &mut Signex,
    watch: RunWatch,
    surface: RequestSurface,
) -> Option<signex_engine::UndoGroupId> {
    let docs = &app.document_state;
    if let Some(newest) = docs.next_undo_group.checked_sub(1)
        && docs.next_undo_group > watch.minted
    {
        let group = signex_engine::UndoGroupId::new(newest);
        let held = docs.engines.values().any(|e| e.has_undo_group(group))
            || docs.boards.values().any(|b| b.has_undo_group(group))
            || docs.project_history_holds(group);
        if held {
            // #4146: plain steps the same run left beside the group it
            // minted (a board step next to a sheet group) join that group,
            // so one Undo takes the whole run back. The window keeps them.
            if !matches!(surface, RequestSurface::Gui { .. }) {
                app.document_state.fold_steps_into(watch.mark, group);
            }
            return Some(group);
        }
    }
    if matches!(surface, RequestSurface::Gui { .. }) {
        return None;
    }
    app.group_plain_steps(watch.mark)
}

fn group_plain_steps(
    app: &mut Signex,
    mark: signex_engine::StepMark,
) -> Option<signex_engine::UndoGroupId> {
    app.document_state.group_steps_after(mark)
}
