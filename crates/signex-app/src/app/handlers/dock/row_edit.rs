//! One edit from a Properties row, a side panel, a canvas tool or a dialog
//! (#2326): the caller makes the engine commands, the core runs them as one
//! undo step.

use signex_engine::Command;

use crate::app::Signex;
use crate::app::command::{OwnStep, Planned, RunShown, run_click, run_on_target};

/// Run `commands`, shown as `shown`, and whether the sheet changed. A refusal
/// is in Messages when this returns; no command does and says nothing.
pub(crate) fn row_edit(app: &mut Signex, shown: RunShown, commands: Vec<Command>) -> bool {
    row_edit_reporting(app, shown, commands) == Ok(true)
}

/// [`row_edit`], for a caller that shows or answers the reason of a refusal
/// itself. Without commands nothing is asked and nothing changes.
pub(crate) fn row_edit_reporting(
    app: &mut Signex,
    shown: RunShown,
    commands: Vec<Command>,
) -> Result<bool, String> {
    if commands.is_empty() {
        return Ok(false);
    }
    let planned = Planned {
        commands,
        kept: (),
        step: None,
    };
    run_click(app, shown, planned).map(|landed| landed.changed)
}

/// [`row_edit`] of a list that is a batch even when it holds one command: a
/// locked object is skipped and named, and the undo step is the list's own.
pub(crate) fn row_batch(app: &mut Signex, shown: RunShown, commands: Vec<Command>) -> bool {
    row_batch_reporting(app, shown, commands) == Ok(true)
}

/// [`row_batch`], for a caller that shows or answers the reason of a refusal
/// itself. Without commands nothing is asked and nothing changes.
pub(crate) fn row_batch_reporting(
    app: &mut Signex,
    shown: RunShown,
    commands: Vec<Command>,
) -> Result<bool, String> {
    if commands.is_empty() {
        return Ok(false);
    }
    let planned = Planned {
        commands,
        kept: (),
        step: Some(OwnStep::Batch),
    };
    run_click(app, shown, planned).map(|landed| landed.changed)
}

/// Why the edit target takes no edit now, for a dialog, an editor or a
/// preview that opens before there is a command: no open schematic, a
/// read-only sheet or its lease.
pub(crate) fn refuse_early(app: &mut Signex) -> Option<String> {
    let nothing = Planned {
        commands: Vec::new(),
        kept: (),
        step: None,
    };
    run_on_target(app, RunShown::COMMAND, |_| Ok(nothing)).err()
}
