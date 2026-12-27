//! One command of the command client as one undo step (#2704, ADR-0006
//! command inventory row 8): the core begins and ends it, and the shell runs
//! the command's old handler in between. That is a temporary departure from
//! question 9 of the inventory and ends area by area, as each area's handlers
//! move into the core.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_engine::{DocumentPatch, EngineError, StepOrigin};

use super::step::{LandedStep, StepLanding, StepRefused};
use crate::app::core::origin::Origin;
use crate::app::state::DocumentState;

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

    /// Put the edit target back and end `step`: land it as `label` when the
    /// handler `ran`, else roll it back.
    pub(crate) fn close_agent_step(
        &mut self,
        step: OpenStep,
        ran: bool,
        label: String,
        origin: &Origin,
    ) -> StepEnd {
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
            label,
            origin,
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
