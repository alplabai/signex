//! The JSON the `rules_*` commands answer with. Shapes are in
//! `docs/DRC_RULES.md`, "Rules manager".

use serde_json::{Map, Value, json};
use signex_drc::{Effective, FlaggedRule, RuleFlag, Source};
use signex_drc_dsl::table::catalog::{self, Domain};
use signex_drc_dsl::table::{RuleRow, scope_text};
use signex_drc_dsl::{Diagnostic, Level};
use signex_types::net_class::{NetClass, first_matching_class};
use signex_types::pcb::PcbBoard;
use signex_types::project::DrcRuleSet;
use signex_types::violation::Severity;

use crate::app::state::queries::QueryData;

/// `nm` as mm, without float noise.
pub(crate) fn mm(nm: i64) -> f64 {
    (pcb_geom::nm_to_mm(nm) * 1e6).round() / 1e6
}

pub(crate) const fn severity_str(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info => "info",
    }
}

/// The domain a rule shows in: its first limit's column group's, else
/// its kind's first limit's.
pub(crate) fn domain_of(row: &RuleRow) -> Option<Domain> {
    let field = row
        .limits
        .first()
        .map(|l| l.field)
        .or_else(|| row.kind.and_then(|k| k.fields().first().copied()))?;
    catalog::group_of(field).map(|g| g.domain)
}

/// `d` with an empty `message`, whose text is the caller's.
fn diagnostic_json(d: &Diagnostic, src: &str) -> Value {
    let (line, column) = d.line_col(src);
    let level = match d.level {
        Level::Error => "error",
        Level::Warning => "warning",
    };
    json!({
        "level": level,
        "message": null,
        "line": line,
        "column": column,
    })
}

/// One rule as `rules_list` and `rules_get` answer it. `layer` is the rule
/// layer whose severity entry for the rule outranks its own word.
pub(crate) fn row_json(row: &RuleRow, src: &str, layer: Option<&DrcRuleSet>) -> QueryData {
    let limits: Map<String, Value> = row
        .limits
        .iter()
        .map(|l| (l.field.id().to_string(), json!(l.value)))
        .collect();
    let entry = layer.and_then(|layer| signex_drc::written_rule_override(layer, &row.name));
    // What a finding of the rule gets: `off` while it is off in the text
    // or by an entry.
    let effective = match entry {
        _ if !row.enabled => "off",
        Some(None) => "off",
        Some(Some(severity)) => severity_str(severity),
        None => severity_str(row.severity),
    };
    let texts = (row.problems.iter().enumerate())
        .map(|(n, d)| (format!("/problems/{n}/message"), d.message.clone()))
        .collect();
    let data = json!({
        "id": row.id(),
        "name": row.name,
        "enabled": row.enabled,
        "applied": row.applied,
        "kind": row.kind.map(|k| k.keyword()),
        "domain": domain_of(row).map(|d| d.as_str()),
        "scope": scope_text(&row.scope),
        "layer": row.layer,
        "pair": row.pair.as_ref().map(|[a, b]| format!("{a}-{b}")),
        "limits": limits,
        "severity": severity_str(row.severity),
        "effective_severity": effective,
        "message": row.message,
        "text_only": row.text_only,
        "problems": row.problems.iter().map(|d| diagnostic_json(d, src)).collect::<Vec<_>>(),
        "text": row.text(src),
    });
    QueryData { data, texts }
}

/// One flag on a rule.
pub(crate) fn flag_json(flagged: &FlaggedRule) -> Value {
    let mut out = json!({ "rule": flagged.rule, "flag": flagged.flag.as_str() });
    let extra = match &flagged.flag {
        RuleFlag::Shadowed { by } => json!({ "by": by }),
        RuleFlag::Conflict { with } => json!({ "with": with }),
        RuleFlag::LowersClass {
            class,
            from_nm,
            to_nm,
        } => json!({ "class": class, "from_mm": mm(*from_nm), "to_mm": mm(*to_nm) }),
        RuleFlag::NoNets => json!({}),
        RuleFlag::BelowFabFloor {
            floor,
            limit,
            from_nm,
            to_nm,
        } => json!({
            "floor": floor,
            "limit": limit.as_str(),
            "from_mm": mm(*from_nm),
            "to_mm": mm(*to_nm),
        }),
    };
    if let (Some(out), Value::Object(extra)) = (out.as_object_mut(), extra) {
        out.extend(extra);
    }
    out
}

/// A net's governing value and the chain behind it.
pub(crate) fn effective_json(
    effective: &Effective,
    board: &PcbBoard,
    classes: &[NetClass],
) -> Value {
    let net_name = board
        .nets
        .iter()
        .find(|n| n.number == effective.net)
        .map(|n| n.name.clone())
        .unwrap_or_else(|| format!("#{}", effective.net));
    let source = match &effective.source {
        Source::Rule(name) => json!({ "kind": "rule", "rule": name }),
        Source::NetClass => json!({
            "kind": "net_class",
            "class": first_matching_class(classes, &net_name).map(|c| c.name.clone()),
        }),
        Source::BoardSetup => json!({ "kind": "board_setup" }),
        Source::Unlimited => json!({ "kind": "unlimited" }),
    };
    let chain: Vec<Value> = effective
        .chain
        .iter()
        .map(|c| {
            json!({
                "rule": c.name,
                "value_mm": mm(c.value_nm),
                "specificity": [c.specificity.0, c.specificity.1],
                "verdict": c.verdict.as_str(),
            })
        })
        .collect();
    json!({
        "net": net_name,
        "kind": effective.kind.as_str(),
        "layer": effective.layer.and_then(layer_name),
        "value_mm": effective.value_nm.map(mm),
        "source": source,
        "without_rules_mm": effective.implicit_nm.map(mm),
        "chain": chain,
    })
}

/// The copper layer at `bit`, as the board file names it.
pub(crate) fn layer_name(bit: u32) -> Option<String> {
    pcb_geom::copper_layers(1u32.checked_shl(bit)?)
        .first()
        .map(|&layer| {
            signex_types::format::pcb_layer_token(signex_types::pcb_layer::PcbLayer::from(layer))
        })
}
