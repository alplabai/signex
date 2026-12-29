//! The `rules_*` catalog commands (#2398): the agent and CLI surface of the
//! Rules tab. Each edit is planned in the core and stored here by the same
//! commit path as the tab's cells (one undo step on the project's rule
//! history); each read answers with JSON.
//! Shapes: `docs/DRC_RULES.md`, "Rules manager".

use iced::Task;
use serde_json::{Value, json};
use signex_drc::LimitKind;
use signex_drc_dsl::table::{self, RuleKind};
use signex_i18n::RenderTranslatable;

use super::json::{effective_json, flag_json, row_json};
use super::source::store_drc_rules;
use crate::app::command::board_layers::board_copper_layer;
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::state::ProjectId;
use crate::app::state::commands::rule_sets::set_json;
use crate::app::state::commands::{DrcRulesPlan, RulesAnswer};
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

pub(super) fn flag(args: &CommandArgs, name: &str) -> Option<bool> {
    match args.operand(name) {
        Some(OperandValue::Bool(on)) => Some(*on),
        _ => None,
    }
}

/// The project and its rule text, or why not.
pub(super) fn project_text(
    app: &mut Signex,
    args: &CommandArgs,
) -> Result<(ProjectId, String), String> {
    let id = app.rules_project_named(args)?;
    let (text, _) = app
        .rules_text_of(id)
        .ok_or_else(|| "the project is no longer open".to_string())?;
    Ok((id, text))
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
            let src = (app.rules_text_of(project))
                .map(|(text, _)| text)
                .unwrap_or_default();
            let layer = app.rules_drc_layer(project);
            let rows = table::table(&src);
            json!({ "rule": rows.row(&name).map(|row| row_json(row, &src, layer)) })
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

impl Signex {
    /// Answer the read-only `rules_*` query `id`.
    pub(crate) fn rules_query(&mut self, id: &str, args: &CommandArgs) -> Result<Value, String> {
        rules_query(self, id, args)
    }

    fn rules_list(&self, project: ProjectId, src: &str, args: &CommandArgs) -> Value {
        rules_list(self, project, src, args)
    }

    fn rules_get(
        &self,
        project: ProjectId,
        src: &str,
        args: &CommandArgs,
    ) -> Result<Value, String> {
        rules_get(self, project, src, args)
    }

    /// What the last DRC of `board` found for rule `id`; `null` when the
    /// board was never checked.
    fn rule_result_json(&self, board: &std::path::Path, id: &str) -> Value {
        rule_result_json(self, board, id)
    }

    fn rules_effective(&self, project: ProjectId, args: &CommandArgs) -> Result<Value, String> {
        rules_effective(self, project, args)
    }

    fn rules_explain(&self, project: ProjectId, args: &CommandArgs) -> Result<Value, String> {
        rules_explain(self, project, args)
    }

    fn rules_conflicts(&self, project: ProjectId) -> Result<Value, String> {
        rules_conflicts(self, project)
    }
}

fn rules_query(app: &mut Signex, id: &str, args: &CommandArgs) -> Result<Value, String> {
    let (project, src) = project_text(app, args)?;
    match id {
        "rules_list" => Ok(app.rules_list(project, &src, args)),
        "rules_get" => app.rules_get(project, &src, args),
        "rules_effective" => app.rules_effective(project, args),
        "rules_explain" => app.rules_explain(project, args),
        _ => app.rules_conflicts(project),
    }
}

fn rules_list(app: &Signex, project: ProjectId, src: &str, args: &CommandArgs) -> Value {
    let rows = table::table(src);
    let kind = text(args, "kind").and_then(RuleKind::from_keyword);
    let enabled = flag(args, "enabled");
    let layer = app.rules_drc_layer(project);
    let listed: Vec<Value> = rows
        .rows
        .iter()
        .filter(|r| kind.is_none_or(|k| r.kind == Some(k)))
        .filter(|r| enabled.is_none_or(|on| r.enabled == on))
        .map(|r| row_json(r, src, layer))
        .collect();
    let syntax: Vec<String> = (rows.syntax.iter())
        .map(|d| d.render(src).render_en_us())
        .collect();
    let origin = app
        .rules_text_of(project)
        .map(|(_, origin)| origin.as_str());
    let sets: Vec<Value> = app
        .rules_drc_of(project)
        .map(|drc| drc.sets)
        .unwrap_or_default()
        .iter()
        .map(|(name, set)| set_json(name, set))
        .collect();
    json!({
        "stored_in": origin,
        "board": app.rules_board_path(project).map(|p| p.display().to_string()),
        "syntax_errors": syntax,
        "rules": listed,
        "sets": sets,
    })
}

fn rules_get(
    app: &Signex,
    project: ProjectId,
    src: &str,
    args: &CommandArgs,
) -> Result<Value, String> {
    let name = text(args, "id").ok_or("needs the operand `id`")?;
    let rows = table::table(src);
    let row = rows
        .row(name)
        .ok_or_else(|| format!("no rule is called '{name}'"))?;
    let mut value = row_json(row, src, app.rules_drc_layer(project));
    let resolved = app.rules_resolved(project).ok();
    let board = app.rules_board(project);
    let classes = app
        .document_state
        .project_by_id(project)
        .map(|p| p.data.net_classes.clone())
        .unwrap_or_default();
    if let (Some(rules), Some((path, board))) = (resolved, board) {
        let flags: Vec<Value> = rules
            .rule_flags(board, &classes)
            .iter()
            .filter(|f| f.rule == row.name)
            .map(flag_json)
            .collect();
        value["flags"] = json!(flags);
        value["scope_objects"] = json!(rules.scope_items(board, &row.name).map(|i| i.len()));
        value["result"] = app.rule_result_json(&path, &row.id());
    }
    Ok(value)
}

fn rule_result_json(app: &Signex, board: &std::path::Path, id: &str) -> Value {
    let Some(done) = app.document_state.pcb_drc.done_for(board) else {
        return Value::Null;
    };
    let revision = app
        .document_state
        .pcb_revisions
        .get(board)
        .copied()
        .unwrap_or(0);
    let result = done.report.rule_results().remove(id).unwrap_or_default();
    json!({
        "violations": result.violations,
        "measured_mm": result.worst.map(|(m, _)| super::json::mm(m)),
        "required_mm": result.worst.map(|(_, r)| super::json::mm(r)),
        "margin_mm": result.margin_nm().map(super::json::mm),
        "stale": done.is_stale(revision, app.board_net_classes(board)),
    })
}

fn rules_effective(app: &Signex, project: ProjectId, args: &CommandArgs) -> Result<Value, String> {
    let net_name = text(args, "net").ok_or("needs the operand `net`")?;
    let kind_id = text(args, "kind").unwrap_or("min_clearance");
    let kind = LimitKind::from_str_id(kind_id).ok_or_else(|| {
        let known: Vec<&str> = LimitKind::ALL.iter().map(|k| k.as_str()).collect();
        format!("`kind` is one of {}", known.join(", "))
    })?;
    // Why the board's rules cannot be read, when they cannot.
    let rules = app.rules_resolved(project)?;
    let (_, board) = app
        .rules_board(project)
        .ok_or("the project's board is not open")?;
    let net = board
        .nets
        .iter()
        .find(|n| n.name == net_name)
        .ok_or_else(|| format!("the board has no net '{net_name}'"))?;
    // A layer the board has no copper of is refused naming its copper
    // layers (#4120).
    let layers = match text(args, "layer") {
        Some(name) => {
            let layer = board_copper_layer(board, name).map_err(|why| why.render_en_us())?;
            1 << pcb_geom::layer_bit(layer)
        }
        None => u32::MAX,
    };
    let effective = rules.effective(kind, net.number, layers, [None, None]);
    let classes = app
        .document_state
        .project_by_id(project)
        .map(|p| p.data.net_classes.clone())
        .unwrap_or_default();
    Ok(effective_json(&effective, board, &classes))
}

fn rules_explain(app: &Signex, project: ProjectId, args: &CommandArgs) -> Result<Value, String> {
    let index: usize = text(args, "violation")
        .and_then(|t| t.trim().parse().ok())
        .ok_or("`violation` is the index of a finding of the last DRC run")?;
    let (path, board) = app
        .rules_board(project)
        .ok_or("the project's board is not open")?;
    let done = app
        .document_state
        .pcb_drc
        .done_for(&path)
        .ok_or("the board has not been checked: run DRC first")?;
    let violation = done
        .report
        .violations
        .get(index)
        .ok_or_else(|| format!("the last run has no finding {index}"))?;
    let rules = &done.report.rules;
    let classes = app
        .document_state
        .project_by_id(project)
        .map(|p| p.data.net_classes.clone())
        .unwrap_or_default();
    let explanation = rules
        .explain(violation)
        .ok_or("an unconnected link or a keepout has no rule value to explain")?;
    let sides: Vec<Value> = explanation
        .sides
        .iter()
        .map(|side| effective_json(side, board, &classes))
        .collect();
    Ok(json!({
        "violation": index,
        "kind": explanation.kind.as_str(),
        "required_mm": super::json::mm(explanation.required_nm),
        "rule": violation.rule,
        "sides": sides,
    }))
}

fn rules_conflicts(app: &Signex, project: ProjectId) -> Result<Value, String> {
    // Why the board's rules cannot be read, when they cannot.
    let rules = app.rules_resolved(project)?;
    let (_, board) = app
        .rules_board(project)
        .ok_or("the project's board is not open")?;
    let classes = app
        .document_state
        .project_by_id(project)
        .map(|p| p.data.net_classes.clone())
        .unwrap_or_default();
    let flags: Vec<Value> = rules
        .rule_flags(board, &classes)
        .iter()
        .map(flag_json)
        .collect();
    Ok(json!({ "flags": flags }))
}
