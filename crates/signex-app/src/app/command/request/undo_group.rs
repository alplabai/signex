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
//!    person's typed drafts a request lands first (an edit list, #3615, or a
//!    single command, #4218) are not the run's, so they are left out.
//!
//! Only sheet and board histories carry groups. A run whose only effect is a
//! net-class pick, a project setting or a library row steps another history
//! and reports `None`.

use super::{RequestOutcome, RequestSurface};
use crate::app::Signex;

/// What a run is measured against: the step mark and the group counter at its
/// start.
#[derive(Clone, Copy)]
pub(crate) struct RunWatch {
    mark: signex_engine::StepMark,
    minted: u64,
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

    /// `watch` past the person's drafts the request landed before its own
    /// work: those steps are the person's, never the run's group (#3615).
    fn past_person_drafts(&mut self, watch: RunWatch) -> RunWatch {
        past_person_drafts(self, watch)
    }

    /// Mark where the person's drafts a request just settled end: the
    /// request's undo group is looked for only after this. Every path that
    /// settles the person's drafts before a request's work calls it, the
    /// edit list (#3615) and a single command (#4218).
    pub(crate) fn mark_person_drafts_landed(&mut self) {
        mark_person_drafts_landed(self)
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

fn mark_person_drafts_landed(app: &mut Signex) {
    app.agent.drafts_landed = Some(signex_engine::step_mark());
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
    let read = RequestOutcome::of(app.commands.catalog(), command.as_str(), outcome);
    let read = app.with_landed_group(read, watch, surface);
    if let Some(group) = read.undo_group() {
        app.record_client_step(group, label, origin);
    }
    read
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
    }
}

fn with_landed_group(
    app: &mut Signex,
    outcome: RequestOutcome,
    watch: RunWatch,
    surface: RequestSurface,
) -> RequestOutcome {
    let watch = app.past_person_drafts(watch);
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
        RequestOutcome::Waiting { ticket } if app.owes_copper_check(ticket) => {
            let _grouped = app.landed_group(watch, surface);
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
            || docs.boards.values().any(|b| b.has_undo_group(group));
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
