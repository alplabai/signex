//! `check_erc document=<sheet> [baseline=<run>]` (#2199, decision
//! https://github.com/alplabai/signex/issues/2199#issuecomment-6798772157):
//! ERC on demand. It checks the project of the named sheet (a loose sheet on
//! its own) as Run ERC does, off the UI thread, and answers with a
//! `signex_types::check` report once the run lands (`check_run`). Nothing
//! reaches the ERC panel, the ERC state or Messages; `run_erc document=<sheet>`
//! (#4008) is the run that lands there, as Run ERC's does.
//! See `docs/CLI.md`, "Checks on demand".

use std::path::PathBuf;

use iced::Task;

use super::check_run::CheckTarget;
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::document_ids::DocumentKind;
use crate::app::handlers::erc::ERC_CHECK;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

impl Signex {
    /// Start the check `args` asks for; refused at once when the operands
    /// name nothing it can check.
    pub(super) fn check_erc(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> (CommandOutcome, Task<Message>) {
        check_erc(self, command, args)
    }

    /// The sheet `args` names and what checking it covers: its project's
    /// file, or the sheet itself when it is in no open project. `check_erc`
    /// and `run_erc document=..` (#4008) name their sheet alike; a refusal
    /// names the command `id`.
    pub(crate) fn erc_sheet_target(
        &self,
        id: &str,
        args: &CommandArgs,
    ) -> Result<(PathBuf, PathBuf), String> {
        erc_sheet_target(self, id, args)
    }
}

fn check_erc(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
) -> (CommandOutcome, Task<Message>) {
    let (sheet, scope) = match app.erc_sheet_target(command.as_str(), args) {
        Ok(target) => target,
        Err(reason) => return (CommandOutcome::disabled(reason), Task::none()),
    };
    let project = app
        .document_state
        .projects
        .iter()
        .find(|project| project.path == scope);
    let job = app.erc_check_job(&sheet, project);
    let target = CheckTarget {
        check: ERC_CHECK,
        document: sheet,
        scope,
    };
    app.start_check(command, args, target, move || Ok(job()))
}

fn erc_sheet_target(
    app: &Signex,
    id: &str,
    args: &CommandArgs,
) -> Result<(PathBuf, PathBuf), String> {
    let Some(OperandValue::Document(target)) = args.operand("document") else {
        return Err(format!("`{id}` needs the operand `document`"));
    };
    let entry = app.resolve_document_target(target)?;
    if entry.kind != DocumentKind::Schematic {
        return Err(format!(
            "`{id}` checks a sheet, and {} is a {}",
            entry.name,
            entry.kind.as_str()
        ));
    }
    let Some(sheet) = entry.path else {
        return Err(format!("{} has no file to check", entry.name));
    };
    let project = entry.project.as_ref().and_then(|named| {
        app.document_state
            .projects
            .iter()
            .find(|project| project.path == named.path)
    });
    let scope = project.map_or_else(|| sheet.clone(), |project| project.path.clone());
    Ok((sheet, scope))
}
