//! One command of the command client as one undo step (#2704, ADR-0006
//! command inventory row 8). A command that moved into the core returns its
//! engine commands, and [`DocumentState::run_call_commands`] runs them as the
//! step. For the others the core begins and ends the step and the shell runs
//! the old handler in between: a temporary departure from question 9 of the
//! inventory that ends area by area, as each area's handlers move.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_engine::{Command, DocumentPatch, EngineError, StepOrigin};
use signex_i18n_ids::MessageId;
use signex_types::schematic::SelectedItem;

use super::edit_commands::{CommandsRun, OneCommand};
use super::step::{LandedStep, StepLanding, StepRefused};
use crate::app::core::call_context::CallContext;
use crate::app::core::event::CoreEvent;
use crate::app::core::mutation_outcome::MutationOutcome;
use crate::app::state::DocumentState;
use crate::app::state::commands::properties::placed_answer;

/// How a command on a named sheet starts.
#[derive(Debug)]
pub(crate) enum StepStart {
    /// Run the handler, then [`DocumentState::close_agent_step`].
    Open(OpenStep),
    /// Run the handler on its own: no step for this transport, or a sheet
    /// that is not loaded or read-only, which the handler says itself.
    Plain,
    /// Do not run it: the engine's reason.
    Refused(String),
}

/// A running step, from [`DocumentState::open_agent_step`].
#[derive(Debug)]
#[must_use = "close it, or the sheet stays in its transaction"]
pub(crate) struct OpenStep {
    path: PathBuf,
    /// The edit target to put back.
    previous: Option<PathBuf>,
}

/// How a step ended.
#[derive(Debug)]
#[must_use = "project the events"]
pub(crate) enum StepEnd {
    Landed(LandedStep),
    /// The handler did not run through, and everything is rolled back: its
    /// own answer stands.
    RolledBack,
    /// The handler ran, but nothing of it was applied.
    Refused(StepRefused),
}

impl DocumentState {
    /// Run the commands a core command planned for `call` on its sheet, the
    /// edit target, as one undo step of its own when `transport` makes one.
    /// The end of that step comes with the run, for its own events. No
    /// commands is a step that changed nothing, which still takes a group id.
    /// `failure` is as in [`OneCommand::Alone`]. A step that leaves the sheet
    /// without the object it `keeps` is taken back: its command has no answer.
    pub(crate) fn run_call_commands(
        &mut self,
        call: &CallContext,
        transport: StepOrigin,
        commands: Vec<Command>,
        failure: MessageId,
        keeps: Option<SelectedItem>,
    ) -> (CommandsRun, Option<StepEnd>) {
        // The step sets the target itself: under one it would owe its repaint
        // to an edit list, and there is none.
        let target = self.agent_edits.target.take();
        let ran = match self.open_agent_step(&call.target, transport) {
            StepStart::Open(step) => self.run_in_step(step, commands, failure, keeps),
            StepStart::Plain => {
                self.agent_edits.target = target;
                let one = OneCommand::Alone(failure);
                let run = self.run_edit_commands(&call.target, commands, one);
                return (run, None);
            }
            StepStart::Refused(why) => (refused_run(why, Vec::new()), None),
        };
        self.agent_edits.target = target;
        ran
    }

    /// Run `commands` in the open `step` and end it. A landing that is refused
    /// fails the run too.
    fn run_in_step(
        &mut self,
        step: OpenStep,
        commands: Vec<Command>,
        failure: MessageId,
        keeps: Option<SelectedItem>,
    ) -> (CommandsRun, Option<StepEnd>) {
        let mut run = self.run_edit_commands(&step.path, commands, OneCommand::Alone(failure));
        let gone = keeps
            .filter(|_| run.outcome != MutationOutcome::Failed)
            .zip(self.engines.get(&step.path))
            .and_then(|(item, engine)| placed_answer(engine.document(), item).err());
        if let Some(reason) = gone {
            run = refused_run(reason, run.events);
        }
        let end = self.close_agent_step(step, run.outcome != MutationOutcome::Failed);
        if let StepEnd::Refused(refused) = &end {
            run = refused_run(refused.reason.clone(), run.events);
        }
        (run, Some(end))
    }

    /// End what the person is typing on the sheet at `path`, as their own undo
    /// step, before a command that will be a step by `transport` is checked:
    /// opening the step does that, and used to come before the checks, so a
    /// refused command keeps the typed value too. The error is the engine's.
    pub(crate) fn end_typing_at(
        &mut self,
        path: &Path,
        transport: StepOrigin,
    ) -> Result<(), String> {
        if transport != StepOrigin::Socket {
            return Ok(());
        }
        let Some(engine) = self.engines.get_mut(path) else {
            return Ok(());
        };
        match engine.begin_transaction() {
            // Nothing ran in it: it leaves no entry and the same revision.
            Ok(()) => (engine.commit_transaction(None))
                .map(|_| ())
                .map_err(|error| error.to_string()),
            Err(EngineError::ReadOnly) => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }

    /// Open a step on the sheet at `path` and make it the edit target. Only a
    /// request on the command client's socket is one (`docs/AGENT_EDITS.md`,
    /// "Origin").
    pub(crate) fn open_agent_step(&mut self, path: &Path, transport: StepOrigin) -> StepStart {
        if transport != StepOrigin::Socket {
            return StepStart::Plain;
        }
        let Some(engine) = self.engines.get_mut(path) else {
            return StepStart::Plain;
        };
        match engine.begin_transaction() {
            Ok(()) => {}
            Err(EngineError::ReadOnly) => return StepStart::Plain,
            Err(error) => return StepStart::Refused(error.to_string()),
        }
        let edits = &mut self.agent_edits;
        edits.owed = DocumentPatch::NONE;
        StepStart::Open(OpenStep {
            path: path.to_path_buf(),
            previous: edits.target.replace(path.to_path_buf()),
        })
    }

    /// Put the edit target back and end `step`: land it when the handler
    /// `ran`, else roll it back.
    pub(crate) fn close_agent_step(&mut self, step: OpenStep, ran: bool) -> StepEnd {
        let owed = std::mem::take(&mut self.agent_edits.owed);
        self.agent_edits.target = step.previous;
        if !self.engines.contains_key(&step.path) {
            self.roll_back_sheets(&[]);
            return StepEnd::Refused(StepRefused {
                reason: "the sheet is not loaded".to_string(),
                events: Vec::new(),
                after_ready: false,
            });
        }
        let sheets = [step.path];
        if !ran {
            self.roll_back_sheets(&sheets);
            return StepEnd::RolledBack;
        }
        let landed = self.land_step(StepLanding {
            sheets: &sheets,
            // The refresh owed is the command's own sheet's; a joined one is
            // refreshed whole.
            owed: HashMap::from([(sheets[0].clone(), owed)]),
            says_notices: true,
        });
        match landed {
            Ok(landed) => StepEnd::Landed(landed),
            Err(refused) => StepEnd::Refused(StepRefused {
                reason: format!("{}. Nothing was applied", refused.reason),
                ..refused
            }),
        }
    }
}

/// A run that changed nothing, for `reason`.
fn refused_run(reason: String, events: Vec<CoreEvent>) -> CommandsRun {
    CommandsRun {
        outcome: MutationOutcome::Failed,
        refusal: Some(reason),
        notices: Vec::new(),
        events,
    }
}
