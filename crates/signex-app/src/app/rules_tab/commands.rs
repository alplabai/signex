//! The `rules_*` catalog commands (#2398): the agent and CLI surface of the
//! Rules tab. Each edit is planned in the core and stored here by the same
//! commit path as the tab's cells (one undo step on the project's rule
//! history). The reads are the core's (`state/queries/rules/`).
//! Shapes: `docs/DRC_RULES.md`, "Rules manager".

use iced::Task;
use serde_json::{Value, json};
use signex_drc_dsl::table;
use signex_i18n::RenderTranslatable;

use super::source::store_drc_rules;
use crate::app::command::queries::in_words;
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::state::commands::{DrcRulesPlan, RulesAnswer};
use crate::app::state::queries::rules::row_json;
use crate::app::{Message, Signex};

pub(super) type Ran = (CommandOutcome, Task<Message>);

pub(super) fn refused(reason: impl Into<String>) -> Ran {
    (CommandOutcome::disabled(reason), Task::none())
}

pub(super) fn answered(value: Value) -> Ran {
    (CommandOutcome::Answered(value), Task::none())
}

pub(super) fn text<'a>(args: &'a CommandArgs, name: &str) -> Option<&'a str> {
    match args.operand(name) {
        Some(OperandValue::Text(text)) => Some(text.as_str()),
        _ => None,
    }
}

/// Store the rules a `rules_*` command planned (`state/commands/drc_rules.rs`,
/// `rule_sets.rs`) and answer it, or why they are not stored.
pub(crate) fn run_rules_plan(app: &mut Signex, plan: DrcRulesPlan) -> Result<Value, String> {
    let DrcRulesPlan {
        project,
        drc,
        answer,
    } = plan;
    if let Some(drc) = drc {
        store_drc_rules(app, project, drc)?;
    }
    Ok(match answer {
        RulesAnswer::Planned(answer) => answer,
        RulesAnswer::Row(name) => {
            let docs = &app.document_state;
            let src = docs.rules_text(project).map_or("", |(text, _)| text);
            let layer = docs.rules_drc_layer(project);
            let rows = table::table(src);
            json!({ "rule": rows.row(&name).map(|row| in_words(row_json(row, src, layer))) })
        }
        RulesAnswer::Noted { mut answer, notes } => {
            let notes: Vec<String> = (notes.iter())
                .map(RenderTranslatable::render_en_us)
                .collect();
            answer["notes"] = json!(notes);
            answer
        }
    })
}
