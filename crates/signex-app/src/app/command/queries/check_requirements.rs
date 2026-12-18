//! `check_requirements document=<project, or one of its sheets or its board>
//! [id=<requirement>] [baseline=<run>]` (#2339, #3066): the project's
//! requirements list, or the one requirement `id` names, run as
//! deterministic checks, off the UI thread, answered with a
//! `signex_types::check` report and one verdict per requirement once the
//! run lands (`check_run`). The baseline is scoped to the project file (and
//! the id). Nothing reaches a panel, the ERC or DRC state or Messages. See
//! `docs/CLI.md`, "Requirement checks".

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{Translatable, ids};
use signex_types::project::RequirementProblem;

use super::check_run::CheckTarget;
use super::text_operand;
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::document_ids::DocumentKind;
use crate::app::handlers::REQUIREMENTS_CHECK;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

impl Signex {
    /// Start the check `args` asks for; refused at once when the operands
    /// name no open project.
    pub(super) fn check_requirements(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> (CommandOutcome, Task<Message>) {
        check_requirements(self, command, args)
    }
}

fn check_requirements(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
) -> (CommandOutcome, Task<Message>) {
    let Some(OperandValue::Document(named)) = args.operand("document") else {
        let reason = "`check_requirements` needs the operand `document`".to_string();
        return (CommandOutcome::disabled(reason), Task::none());
    };
    let entry = match app.resolve_document_target(named) {
        Ok(entry) => entry,
        Err(reason) => return (CommandOutcome::disabled(reason), Task::none()),
    };
    let path = match entry.kind {
        DocumentKind::Project => entry.path.clone(),
        _ => entry.project.as_ref().map(|project| project.path.clone()),
    };
    let project = path.and_then(|path| {
        app.document_state
            .projects
            .iter()
            .find(|project| project.path == path)
    });
    let Some(project) = project else {
        let reason = format!(
            "`check_requirements` checks a project, and {} is not part of an open one",
            entry.name
        );
        return (CommandOutcome::disabled(reason), Task::none());
    };
    let only = match text_operand(args, "id").map(str::trim) {
        None => None,
        Some(id) => match project.data.requirement_index(id) {
            Ok(_) => Some(id.to_string()),
            Err(problem) => {
                let reason = id_refusal(&problem, id);
                return (CommandOutcome::Disabled { reason }, Task::none());
            }
        },
    };
    let target = CheckTarget {
        check: REQUIREMENTS_CHECK,
        document: entry.path.unwrap_or_else(|| project.path.clone()),
        scope: run_scope(&project.path, only.as_deref()),
    };
    let job = app.requirements_check_job(project, only);
    app.start_check(command, args, target, job)
}

/// Why the `id` operand names no one requirement: two or more share it, or
/// none has it (the only answers `requirement_index` gives).
fn id_refusal(problem: &RequirementProblem, id: &str) -> Translatable {
    let message = match problem {
        RequirementProblem::AmbiguousId(_) => ids::REQUIREMENTS_CHECK_AMBIGUOUS_ID,
        _ => ids::REQUIREMENTS_CHECK_UNKNOWN_ID,
    };
    Translatable::new(message).arg("id", id.to_string())
}

/// What a run's baseline must have checked: the project file, or for a run
/// of one requirement the file and that id (`<file>#<id>`), so a run of the
/// whole list and a run of one never compare.
fn run_scope(project: &Path, only: Option<&str>) -> PathBuf {
    match only {
        None => project.to_path_buf(),
        Some(id) => PathBuf::from(format!("{}#{id}", project.display())),
    }
}
