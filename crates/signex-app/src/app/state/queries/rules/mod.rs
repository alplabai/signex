//! The reads of the Rules manager (#2398): `rules_list`, `rules_get`,
//! `rules_effective`, `rules_explain`, `rules_conflicts` and
//! `rules_matrix_get`. The Rules tab reads through the same functions.
//! Shapes: `docs/DRC_RULES.md`, "Rules manager".

use std::path::Path;

use serde_json::{Value, json};
use signex_drc::LimitKind;
use signex_drc_dsl::table::matrix::{OBJECT_PAIRS, cells};
use signex_drc_dsl::table::{self, RuleKind};

use super::{
    CallContext, DocumentState, OperandValues, QueryAnswer, QueryData, QueryRefusal, flag, text,
};
use crate::app::core::operand_value::OperandValue;
use crate::app::state::ProjectId;
use crate::app::state::commands::board_layers::board_copper_layer;
use crate::app::state::commands::drc_rules::cell_json;
use crate::app::state::commands::rule_sets::set_json;

mod json;
mod matrix;
mod sources;

pub(crate) use json::{domain_of, layer_name, mm, row_json, severity_str};
pub(crate) use matrix::{MatrixDefaults, board_defaults, class_defaults, default_key};
pub(crate) use sources::RulesOrigin;

use json::{effective_json, flag_json};

const BOARD_NOT_OPEN: &str = "the project's board is not open";

/// The project `document` names, itself or by a document of it.
fn named_project(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> Result<ProjectId, String> {
    let Some(OperandValue::Document(target)) = operands.get("document") else {
        return Err("needs the operand `document`: the project or one of its documents".into());
    };
    let entry = docs.resolve_document_target(call, target)?;
    docs.project_of_entry(&entry)
        .map(|project| project.id)
        .map_err(|why| why.english())
}

/// `rules_list document= [kind=] [enabled=]`.
pub(super) fn rules_list(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let project = named_project(docs, call, operands)?;
    let (src, origin) = (docs.rules_text(project)).ok_or("the project is no longer open")?;
    let rows = table::table(src);
    let kind = text(operands, "kind").and_then(RuleKind::from_keyword);
    let enabled = flag(operands, "enabled");
    let layer = docs.rules_drc_layer(project);
    let mut answer = QueryData::from(json!({
        "stored_in": origin.as_str(),
        "board": docs.rules_board_path(project).map(|p| p.display().to_string()),
        "syntax_errors": vec![Value::Null; rows.syntax.len()],
        "rules": [],
        "sets": docs
            .drc_rules_of(project)
            .into_iter()
            .flat_map(|drc| &drc.sets)
            .map(|(name, set)| set_json(name, set))
            .collect::<Vec<_>>(),
    }));
    for (n, error) in rows.syntax.iter().enumerate() {
        let slot = format!("/syntax_errors/{n}");
        answer.texts.push((slot, error.render(src)));
    }
    let mut listed = Vec::new();
    let shown = (rows.rows.iter())
        .filter(|row| kind.is_none_or(|k| row.kind == Some(k)))
        .filter(|row| enabled.is_none_or(|on| row.enabled == on));
    for row in shown {
        let row = row_json(row, src, layer);
        let at = format!("/rules/{}", listed.len());
        let texts = row.texts.into_iter();
        answer
            .texts
            .extend(texts.map(|(slot, text)| (format!("{at}{slot}"), text)));
        listed.push(row.data);
    }
    answer.data["rules"] = Value::Array(listed);
    Ok(answer)
}

/// `rules_get document= id=`. With the board open, also the rule's flags,
/// how many objects it applies to and what the last DRC found for it.
pub(super) fn rules_get(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let project = named_project(docs, call, operands)?;
    let (src, _) = (docs.rules_text(project)).ok_or("the project is no longer open")?;
    let name = text(operands, "id").ok_or("needs the operand `id`")?;
    let rows = table::table(src);
    let row = rows
        .row(name)
        .ok_or_else(|| format!("no rule is called '{name}'"))?;
    let mut answer = row_json(row, src, docs.rules_drc_layer(project));
    let resolved = docs.rules_resolved(project).ok();
    if let (Some(rules), Some((path, board))) = (resolved, docs.rules_board(project)) {
        let flags: Vec<Value> = rules
            .rule_flags(board, docs.rules_net_classes(project))
            .iter()
            .filter(|f| f.rule == row.name)
            .map(flag_json)
            .collect();
        let value = &mut answer.data;
        value["flags"] = json!(flags);
        value["scope_objects"] = json!(rules.scope_items(board, &row.name).map(|i| i.len()));
        value["result"] = rule_result_json(docs, &path, &row.id());
    }
    Ok(answer)
}

/// What the last DRC of `board` found for rule `id`; `null` when the board
/// was never checked.
fn rule_result_json(docs: &DocumentState, board: &Path, id: &str) -> Value {
    let Some(done) = docs.pcb_drc.done_for(board) else {
        return Value::Null;
    };
    let revision = docs.pcb_revisions.get(board).copied().unwrap_or(0);
    let result = done.report.rule_results().remove(id).unwrap_or_default();
    json!({
        "violations": result.violations,
        "measured_mm": result.worst.map(|(m, _)| mm(m)),
        "required_mm": result.worst.map(|(_, r)| mm(r)),
        "margin_mm": result.margin_nm().map(mm),
        "stale": done.is_stale(revision, docs.net_classes_of_board(board)),
    })
}

/// `rules_effective document= net= [kind=] [layer=]`.
pub(super) fn rules_effective(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let project = named_project(docs, call, operands)?;
    let net_name = text(operands, "net").ok_or("needs the operand `net`")?;
    let kind_id = text(operands, "kind").unwrap_or("min_clearance");
    let kind = LimitKind::from_str_id(kind_id).ok_or_else(|| {
        let known: Vec<&str> = LimitKind::ALL.iter().map(|k| k.as_str()).collect();
        format!("`kind` is one of {}", known.join(", "))
    })?;
    // Why the board's rules cannot be read, when they cannot.
    let rules = docs.rules_resolved(project)?;
    let (_, board) = docs.rules_board(project).ok_or(BOARD_NOT_OPEN)?;
    let net = board
        .nets
        .iter()
        .find(|n| n.name == net_name)
        .ok_or_else(|| format!("the board has no net '{net_name}'"))?;
    // A layer the board has no copper of is refused naming its copper
    // layers (#4120).
    let layers = match text(operands, "layer") {
        Some(name) => {
            let layer = board_copper_layer(board, name).map_err(QueryRefusal::Named)?;
            1 << pcb_geom::layer_bit(layer)
        }
        None => u32::MAX,
    };
    let effective = rules.effective(kind, net.number, layers, [None, None]);
    Ok(effective_json(&effective, board, docs.rules_net_classes(project)).into())
}

/// `rules_explain document= violation=`.
pub(super) fn rules_explain(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let project = named_project(docs, call, operands)?;
    let index: usize = text(operands, "violation")
        .and_then(|t| t.trim().parse().ok())
        .ok_or("`violation` is the index of a finding of the last DRC run")?;
    let (path, board) = docs.rules_board(project).ok_or(BOARD_NOT_OPEN)?;
    let done = docs
        .pcb_drc
        .done_for(&path)
        .ok_or("the board has not been checked: run DRC first")?;
    let violation = done
        .report
        .violations
        .get(index)
        .ok_or_else(|| format!("the last run has no finding {index}"))?;
    let explanation = done
        .report
        .rules
        .explain(violation)
        .ok_or("an unconnected link or a keepout has no rule value to explain")?;
    let classes = docs.rules_net_classes(project);
    let sides: Vec<Value> = explanation
        .sides
        .iter()
        .map(|side| effective_json(side, board, classes))
        .collect();
    Ok(json!({
        "violation": index,
        "kind": explanation.kind.as_str(),
        "required_mm": mm(explanation.required_nm),
        "rule": violation.rule,
        "sides": sides,
    })
    .into())
}

/// `rules_conflicts document=`: every flag on the written rules.
pub(super) fn rules_conflicts(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let project = named_project(docs, call, operands)?;
    // Why the board's rules cannot be read, when they cannot.
    let rules = docs.rules_resolved(project)?;
    let (_, board) = docs.rules_board(project).ok_or(BOARD_NOT_OPEN)?;
    let flags: Vec<Value> = rules
        .rule_flags(board, docs.rules_net_classes(project))
        .iter()
        .map(flag_json)
        .collect();
    Ok(json!({ "flags": flags }).into())
}

/// `rules_matrix_get document=`: the classes, the written cells and every
/// cell's fallback.
pub(super) fn rules_matrix_get(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let project = named_project(docs, call, operands)?;
    let (src, _) = (docs.rules_text(project)).ok_or("the project is no longer open")?;
    let written: Vec<Value> = cells(&table::table(src)).iter().map(cell_json).collect();
    let defaults: Vec<Value> = docs
        .rules_matrix_defaults(project)
        .iter()
        .map(|((a, b, pair), nm)| {
            json!({
                "class_a": a,
                "class_b": b,
                "object_pair": pair.map(|at| OBJECT_PAIRS[at].join("-")),
                "value_mm": mm(*nm),
            })
        })
        .collect();
    let classes: Vec<&str> = (docs.rules_net_classes(project).iter())
        .map(|class| class.name.as_str())
        .collect();
    Ok(json!({
        "classes": classes,
        "cells": written,
        "defaults": defaults,
        "defaults_from_board": docs.rules_board(project).is_some(),
    })
    .into())
}
