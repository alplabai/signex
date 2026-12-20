//! Which undo group a command request landed in (#2959): the `undo_group` of
//! [`RequestOutcome::Ran`].
//!
//! No handler reports its group. The request path reads it from outside:
//!
//! 1. A command that mints its own group (`mint_undo_group`: board and
//!    project-wide edits, annotate, an agent's `apply_edits`, ...) bumps
//!    `DocumentState::next_undo_group`. A run that moved that counter landed
//!    in the newest id it minted, provided some history still holds it (a
//!    rolled-back run leaves none).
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
