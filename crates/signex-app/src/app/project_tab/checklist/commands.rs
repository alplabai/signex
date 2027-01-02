//! The Design Checklist catalog commands (#1291): the agent and CLI surface
//! of the tab. Each names the project by `document`. The core plans them
//! (`state/commands/checklist.rs`) but those on a file it has no port for and
//! the one that opens a link. Here the shell runs a plan: a start and a reset
//! by the tab's commit path (one General step), answered with the checklist
//! as `project_checklist` reads it, and the tab's checks, or one item's.
//! Shapes: `docs/DESIGN_CHECKLIST.md`, "Commands".

use iced::Task;
use serde_json::Value;
use signex_engine::ProjectChecklistCommand;
use signex_i18n::{MessageId, Translatable};
use signex_types::project::TemplateRef;

use super::LibraryUse;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::state::ProjectId;
use crate::app::state::commands::ChecklistPlan;
use crate::app::state::commands::checklist::{self, problem_refusal};
use crate::app::state::queries::project_reads::checklist_project_refusal;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

pub(super) type Ran = (CommandOutcome, Task<Message>);

pub(super) fn refused(reason: Translatable) -> Ran {
    (CommandOutcome::Disabled { reason }, Task::none())
}

/// The text operand `name`, or why it is missing; `what` says what it
/// takes.
pub(super) fn required<'a>(
    args: &'a CommandArgs,
    name: &'static str,
    what: MessageId,
) -> Result<&'a str, Translatable> {
    checklist::required(args.operand_values(), name, what)
}

/// The project `args` names, or why it names none.
pub(super) fn named_project(
    app: &mut Signex,
    args: &CommandArgs,
) -> Result<ProjectId, Translatable> {
    app.rules_project_named(args)
        .map_err(checklist_project_refusal)
}

/// What an edit of project `id` answers: its checklist, and whether the edit
/// `changed` it.
fn edited_checklist(app: &Signex, id: ProjectId, changed: bool) -> Value {
    (app.document_state).checklist_edit_answer(id, &app.checklist_user(), changed, false)
}

/// Apply `command` to project `id` and answer with the checklist and
/// whether it changed.
fn edit(app: &mut Signex, id: ProjectId, command: &ProjectChecklistCommand) -> Ran {
    match app.apply_project_checklist(id, command) {
        Ok(changed) => {
            let answer = edited_checklist(app, id, changed);
            (CommandOutcome::Answered(answer), Task::none())
        }
        Err(problem) => refused(problem_refusal(&problem)),
    }
}

/// [`edit`] from the tab's own path: a refusal is also the tab's problem
/// line. For an edit that lands after a file read, from the tab or a
/// command.
pub(super) fn edit_in_tab(
    app: &mut Signex,
    id: ProjectId,
    command: &ProjectChecklistCommand,
) -> CommandOutcome {
    match app.edit_checklist_from_tab(id, command) {
        Ok(changed) => CommandOutcome::Answered(edited_checklist(app, id, changed)),
        Err(problem) => CommandOutcome::Disabled {
            reason: problem_refusal(&problem),
        },
    }
}

/// `project_run_checklist`: Run checks in the project's tab, or the Run check
/// of item `only`. `project_checklist` answers with the results once the run
/// ended.
fn project_run_checklist(app: &mut Signex, id: ProjectId, only: Option<String>) -> Ran {
    (CommandOutcome::Ran, app.run_checklist_in_tab(id, only))
}

/// Run what the core planned for the checklist beside an edit of its items
/// (`state/commands/checklist.rs`). A built-in template's items are worded in
/// the app's language, as the tab's Start words them; a saved one is read
/// from the user's library first.
pub(crate) fn run_checklist_plan(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    plan: ChecklistPlan,
) -> Ran {
    match plan {
        ChecklistPlan::FromTemplate {
            project,
            template: TemplateRef::Builtin(template),
            reset,
        } => {
            let edited = if reset {
                app.reset_command(template)
            } else {
                app.start_command(template)
            };
            edit(app, project, &edited)
        }
        ChecklistPlan::FromTemplate {
            project,
            template: TemplateRef::Saved(name),
            reset,
        } => {
            let then = if reset {
                LibraryUse::Reset(name)
            } else {
                LibraryUse::Start(name)
            };
            super::templates::deferred_read(app, project, command, args, then)
        }
        ChecklistPlan::Run { project, item } => project_run_checklist(app, project, item),
        ChecklistPlan::ExportCsv {
            project,
            path,
            replace,
        } => super::transfer::export_csv(app, command, args, project, path, replace),
    }
}
