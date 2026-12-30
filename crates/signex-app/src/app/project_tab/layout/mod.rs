//! The schematic layout commands (#3666): the project's layout rules (net
//! drawing policies, sheet rules and their keepouts, `rules.layout`) and its
//! modules (`layout`), edited from the command line or an agent; the core
//! reads them (`state/queries/project_reads.rs`).
//! The project is named by `document` (the `.snxprj` or any of its
//! documents). A rule edit is one step of the project's rule history, as a
//! Rules tab edit; a module edit one step of its General history. Each marks
//! the `.snxprj` dirty and writes nothing until Save; `dry_run=true` answers
//! the same change and makes none. Nets, classes and parts are looked up in
//! memory only and never refused for not being found (`names`). Shapes:
//! `docs/CLI.md`, "Schematic layout rules and modules".

mod modules;
mod names;
mod rules;
mod ui_edits;

use iced::Task;
use serde_json::Value;
use signex_i18n::Translatable;

use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::state::ProjectId;
use crate::app::state::commands::modules as plan;
use crate::app::{Message, Signex};

pub(crate) use modules::{add_module_members, create_module};
pub(crate) use rules::set_net_drawing_policy;

type Ran = (CommandOutcome, Task<Message>);

fn declined(reason: Translatable) -> Ran {
    (CommandOutcome::Disabled { reason }, Task::none())
}

/// A refusal whose reason comes in words from the path it stands in front of
/// (naming the project, a held file, a rule set from a newer build).
fn refused_why(why: impl Into<String>) -> Ran {
    declined(plan::refused_why(why))
}

fn text<'a>(args: &'a CommandArgs, name: &str) -> &'a str {
    match args.operand(name) {
        Some(OperandValue::Text(text)) => text.trim(),
        _ => "",
    }
}

fn dry_run(args: &CommandArgs) -> bool {
    matches!(args.operand("dry_run"), Some(OperandValue::Bool(true)))
}

/// The project `document` names, or the refusal.
fn named_project(app: &mut Signex, args: &CommandArgs) -> Result<ProjectId, Ran> {
    app.rules_project_named(args).map_err(refused_why)
}

/// What an edit answers: whether it changed the project (or would, on a dry
/// run) and `fields`, the block as the edit leaves it.
fn edit_answer(changed: bool, dry_run: bool, fields: Value) -> Ran {
    let answer = plan::edit_answer(changed, dry_run, fields);
    (CommandOutcome::Answered(answer), Task::none())
}
