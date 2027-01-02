//! The `rules_*` catalog commands (#2398): the agent and CLI surface of the
//! Rules tab. Each edit is planned in the core and stored here by the same
//! commit path as the tab's cells (one undo step on the project's rule
//! history). The reads are the core's (`state/queries/rules/`).
//! Shapes: `docs/DRC_RULES.md`, "Rules manager".

use iced::Task;
use serde_json::{Value, json};
use signex_drc_dsl::table;
use signex_i18n::RenderTranslatable;

use super::rule_refusal;
use crate::app::Signex;
use crate::app::command::queries::in_words;
use crate::app::command::{CommandOutcome, Ran};
use crate::app::state::commands::{DrcRulesPlan, RuleRefusal, RulesAnswer};
use crate::app::state::queries::rules::row_json;

/// Refuse with the words of `refusal`. A rule profile asked for before the
/// library was read has it read now; the answer is to ask again.
pub(crate) fn rules_refused(refusal: RuleRefusal) -> Ran {
    let task = match refusal {
        RuleRefusal::ProfilesNotRead => Signex::list_profiles_task(),
        RuleRefusal::Text(_) | RuleRefusal::Edit(_) => Task::none(),
    };
    (CommandOutcome::disabled(rule_refusal(refusal)), task)
}

/// Store the rules a `rules_*` command planned (`state/commands/drc_rules.rs`,
/// `rule_sets.rs`, `rule_presets.rs`) and answer it, or why they are not
/// stored.
pub(crate) fn run_rules_plan(app: &mut Signex, plan: DrcRulesPlan) -> Result<Value, String> {
    let DrcRulesPlan {
        project,
        drc,
        fab,
        answer,
    } = plan;
    if let Some(drc) = drc {
        let (router, min_slot) = (fab.router_tool_diameter, fab.min_slot);
        app.commit_fab_section(project, |held| *held = drc, router, min_slot)?;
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
