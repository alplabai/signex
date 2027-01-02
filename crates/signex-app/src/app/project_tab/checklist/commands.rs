//! The Design Checklist catalog commands (#1291): the agent and CLI surface
//! of the tab. Each names the project by `document`. A start and a reset run
//! the tab's commit path (one General step) and answer with the checklist as
//! `project_checklist` reads it; `project_run_checklist` runs the tab's
//! checks, or one item's. The commands that edit the items are planned by the
//! core (`state/commands/checklist.rs`), which answers `project_checklist`
//! too. Shapes: `docs/DESIGN_CHECKLIST.md`, "Commands".

use iced::Task;
use serde_json::Value;
use signex_engine::ProjectChecklistCommand;
use signex_i18n::{MessageId, Translatable, ids};
use signex_types::project::{ChecklistProblem, TemplateRef};

use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::state::ProjectId;
use crate::app::state::commands::checklist::{self, problem_refusal};
use crate::app::state::queries::project_reads::checklist_project_refusal;
use crate::app::{Message, Signex};

pub(super) type Ran = (CommandOutcome, Task<Message>);

pub(super) fn refused(reason: Translatable) -> Ran {
    (CommandOutcome::Disabled { reason }, Task::none())
}

pub(super) fn text<'a>(args: &'a CommandArgs, name: &str) -> Option<&'a str> {
    match args.operand(name) {
        Some(OperandValue::Text(text)) => Some(text.as_str()),
        _ => None,
    }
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
pub(super) fn edit(app: &mut Signex, id: ProjectId, command: &ProjectChecklistCommand) -> Ran {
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

/// `project_start_checklist {document, template}`: a built-in template's
/// items are worded in the app's language, as the tab's Start words them;
/// `user:<name>` starts from the user's saved template of that name.
pub(crate) fn project_start_checklist(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = match named_project(app, args) {
        Ok(id) => id,
        Err(reason) => return refused(reason),
    };
    let key = match required(args, "template", ids::CHECKLIST_OPERAND_TEMPLATE) {
        Ok(key) => key.trim(),
        Err(reason) => return refused(reason),
    };
    match TemplateRef::parse(key) {
        Some(TemplateRef::Builtin(template)) => {
            let command = app.start_command(template);
            edit(app, id, &command)
        }
        Some(TemplateRef::Saved(name)) => super::templates::start_from_saved(app, id, args, name),
        None => refused(problem_refusal(&ChecklistProblem::UnknownTemplate(
            key.to_string(),
        ))),
    }
}

/// `project_run_checklist {document, item?}`: Run checks in the project's
/// tab, or the Run check of item `item`. `project_checklist` answers with the
/// results once the run ended.
pub(crate) fn project_run_checklist(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = match named_project(app, args) {
        Ok(id) => id,
        Err(reason) => return refused(reason),
    };
    let only = text(args, "item").map(|item| item.trim().to_string());
    if let Some(item) = &only {
        let known = app
            .document_state
            .project_by_id(id)
            .and_then(|project| project.data.design_checklist().ok().flatten())
            .is_some_and(|checklist| checklist.item(item).is_some());
        if !known {
            return refused(problem_refusal(&ChecklistProblem::UnknownItem(
                item.clone(),
            )));
        }
    }
    (CommandOutcome::Ran, app.run_checklist(id, only.as_deref()))
}
