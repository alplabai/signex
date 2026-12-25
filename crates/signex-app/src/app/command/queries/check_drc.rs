//! `check_drc document=<board> [baseline=<run>]` (#2199, decisions
//! https://github.com/alplabai/signex/issues/2199#issuecomment-6817821301 and
//! https://github.com/alplabai/signex/issues/2199#issuecomment-6818011610):
//! DRC on demand. It checks the one board named with Run DRC's rules engine
//! and layers, in the board's own project (`DocumentState::board_project`,
//! as Run DRC, #2332), off the UI thread, and answers with a
//! `signex_types::check` report once the run lands (`check_run`). The baseline is scoped to the
//! board's document entry path (the tab's path when open, the project folder
//! joined with `pcb_file` when closed). Nothing reaches Messages. A check of
//! an open board lands as the board's last DRC run (#4093, amending #2199),
//! which the DRC panel, the status bar, `board_status` and
//! `layout_plan_status` read; a closed board's check keeps no run. See
//! `docs/CLI.md`, "Checks on demand".

use iced::Task;

use super::check_run::CheckTarget;
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::document_ids::DocumentKind;
use crate::app::handlers::DRC_CHECK;
use crate::app::state::DrcInput;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

impl Signex {
    /// Start the check `args` asks for; refused at once when the operands
    /// name no board.
    pub(super) fn check_drc(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> (CommandOutcome, Task<Message>) {
        check_drc(self, command, args)
    }
}

fn check_drc(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
) -> (CommandOutcome, Task<Message>) {
    let Some(OperandValue::Document(named)) = args.operand("document") else {
        let reason = "`check_drc` needs the operand `document`".to_string();
        return (CommandOutcome::disabled(reason), Task::none());
    };
    let entry = match app.resolve_document_target(named) {
        Ok(entry) => entry,
        Err(reason) => return (CommandOutcome::disabled(reason), Task::none()),
    };
    if entry.kind != DocumentKind::Pcb {
        let reason = format!(
            "`check_drc` checks a board, and {} is a {}",
            entry.name,
            entry.kind.as_str()
        );
        return (CommandOutcome::disabled(reason), Task::none());
    }
    let Some(board) = entry.path else {
        let reason = format!("{} has no file to check", entry.name);
        return (CommandOutcome::disabled(reason), Task::none());
    };
    let named = entry.project.as_ref().map(|named| named.path.clone());
    let project = app.document_state.board_project(&board, named.as_deref());
    let libraries = match app.drc_library_roots(args, project.map(|p| p.dir()), &board) {
        Ok(libraries) => libraries,
        Err(reason) => return (CommandOutcome::Disabled { reason }, Task::none()),
    };
    let classes = project
        .map(|p| p.data.net_classes.clone())
        .unwrap_or_default();
    let job = app.drc_check_run_job_with(&board, project, libraries);
    let open = app.document_state.pcb_board(&board).is_some();
    let drc = DrcInput {
        path: board.clone(),
        revision: app.board_revision(&board),
        net_classes: classes,
    };
    let target = CheckTarget {
        check: DRC_CHECK,
        document: board.clone(),
        scope: board,
    };
    // A check of an open board is its last DRC run too (#4093); a closed
    // board has no DRC state to keep it in.
    if open {
        return app.start_drc_check(command, args, target, drc, job);
    }
    app.start_check(command, args, target, move || {
        job().map(|(report, _)| report)
    })
}
