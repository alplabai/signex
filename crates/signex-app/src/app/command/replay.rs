//! The sanctioned entries that run a command's operands from outside this
//! module (#2731): Command Log Replay and the headless front end. Each states
//! its origin, and `scripts/check_command_entry.sh` keeps every other caller
//! out. Replay's rules: `docs/COMMAND_LOG.md`.

use iced::Task;
use serde_json::{Map, Value};

use super::{CommandArgs, CommandOutcome, OperandError, RequestOutcome, run_operands};
use crate::app::agent::Origin;
use crate::app::core::ports::admission::RunRight;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

/// Why a logged row's operands did not run again.
pub(crate) enum ReplayRefusal {
    /// The recorded texts no longer parse, so nothing was asked for.
    Operands(OperandError),
    /// The request path refused the command.
    Request(RequestOutcome),
}

impl Signex {
    /// Replay a logged row's operands as the person's command, by the
    /// window's request path ([`Signex::run_window_replay`]), logged as a
    /// new row with `operands`. On `Err` nothing ran. The caller has already
    /// passed Replay's gate, which refuses a read-only query row (DECISIONS
    /// 2026-11-23).
    pub(crate) fn replay_operands(
        &mut self,
        command: &AppCommandId,
        operands: Map<String, Value>,
        texts: &[String],
    ) -> Result<Task<Message>, ReplayRefusal> {
        replay_operands(self, command, operands, texts)
    }

    /// The headless front end's operand run, under the agent origin its
    /// caller set, journaled like any agent edit.
    pub(crate) fn run_headless_operands(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
        right: RunRight,
    ) -> (CommandOutcome, Task<Message>) {
        run_headless_operands(self, command, args, right)
    }
}

fn replay_operands(
    app: &mut Signex,
    command: &AppCommandId,
    operands: Map<String, Value>,
    texts: &[String],
) -> Result<Task<Message>, ReplayRefusal> {
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let args = (app.parse_operands(command, &refs)).map_err(ReplayRefusal::Operands)?;
    app.run_window_replay(command, &args, |app, right| {
        let (_, task) = app.logged_command(command, operands, None, |app| {
            app.with_origin(Origin::Person, |app| {
                run_operands(app, right, command, &args)
            })
        });
        task
    })
    .map_err(ReplayRefusal::Request)
}

fn run_headless_operands(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    right: RunRight,
) -> (CommandOutcome, Task<Message>) {
    app.journaled(command, args, |app| run_operands(app, right, command, args))
}
