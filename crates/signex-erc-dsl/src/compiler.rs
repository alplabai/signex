//! Rule compiler: `RuleAst` -> `CompiledRule` with pre-compiled regex patterns.

use std::sync::Arc;

use regex::Regex;
use signex_erc::engine::EvalFn;
use signex_erc::{
    AnalysisScope, Applicability, Diagnostic, ErcContext, LocationSpace, NetFinding,
    RuleDefinition, RuleId, RuleKind, RuleTarget, Severity,
};
use signex_types::schematic::{PinDirection, Point, SelectedItem, SelectedKind};

use crate::ast::*;
use crate::error::DslError;

/// A compiled helper call. For regex-capable helpers, regexes are compiled once.
#[derive(Debug, Clone)]
pub struct CompiledHelper {
    name: String,
    regex_arg: Option<Regex>,
    pin_kind_arg: Option<PinDirection>,
    /// `class_is`'s class, normalised once.
    class_arg: Option<String>,
}

/// Expression after compilation/preprocessing.
#[derive(Debug, Clone)]
pub enum CompiledExpr {
    And(Box<CompiledExpr>, Box<CompiledExpr>),
    Or(Box<CompiledExpr>, Box<CompiledExpr>),
    Not(Box<CompiledExpr>),
    HelperCall(CompiledHelper),
    FieldCmp {
        field: FieldExprAst,
        op: CmpOp,
        value: LiteralAst,
        /// `value` normalised once, for the string comparisons.
        normalized: String,
    },
    /// `pin.kind == / != <kind>`, with the kind resolved at compile time.
    PinKindCmp {
        op: CmpOp,
        kind: PinDirection,
    },
    FieldMatches {
        field: FieldExprAst,
        pattern: String,
        regex: Regex,
    },
}

/// A fully compiled DSL rule.
#[derive(Clone)]
pub struct CompiledRule {
    pub definition: RuleDefinition,
    pub message: String,
    pub expr: CompiledExpr,
    pub eval: EvalFn,
}

impl CompiledRule {
    /// Clones the evaluator closure for use with `engine::run_all_with_dsl`.
    pub fn eval_fn(&self) -> EvalFn {
        self.eval.clone()
    }
}

/// Compile all rules. Continues compiling independent rules and returns all
/// compile-time errors (e.g. invalid regexes) together.
pub fn compile(rules: &[RuleAst]) -> Result<Vec<CompiledRule>, Vec<DslError>> {
    let mut out = Vec::with_capacity(rules.len());
    let mut errors = Vec::new();

    for rule in rules {
        let unsupported = crate::validator::unsupported_features(rule);
        if !unsupported.is_empty() {
            errors.extend(unsupported);
            continue;
        }
        match compile_rule(rule) {
            Ok(compiled) => out.push(compiled),
            Err(err) => errors.push(err),
        }
    }

    if errors.is_empty() {
        Ok(out)
    } else {
        Err(errors)
    }
}

/// Convert compiled rules into engine evaluator closures.
pub fn to_eval_fns(rules: &[CompiledRule]) -> Vec<EvalFn> {
    rules.iter().map(CompiledRule::eval_fn).collect()
}

fn compile_rule(rule: &RuleAst) -> Result<CompiledRule, DslError> {
    let expr = compile_expr(&rule.id, &rule.when)?;
    let definition = RuleDefinition {
        id: RuleId::user(&rule.id),
        name: rule.id.clone(),
        description: rule.message.clone(),
        target: map_target(rule.target),
        scope: map_scope(rule.scope),
        applicability: map_applicability(&rule.applicability),
        default_severity: map_severity(rule.severity),
    };

    let compiled_message = rule.message.clone();
    let compiled_expr = expr.clone();
    let severity = map_severity(rule.severity);
    let rule_id = definition.id.clone();
    let rule_kind = fallback_kind(rule.target);
    let target = rule.target;

    let eval: EvalFn = Arc::new(move |ctx: &ErcContext| {
        evaluate_rule(
            ctx,
            target,
            &compiled_expr,
            &compiled_message,
            severity,
            &rule_id,
            rule_kind,
        )
    });

    Ok(CompiledRule {
        definition,
        message: rule.message.clone(),
        expr,
        eval,
    })
}

fn compile_expr(rule_id: &str, expr: &ExprAst) -> Result<CompiledExpr, DslError> {
    match expr {
        ExprAst::And(a, b) => Ok(CompiledExpr::And(
            Box::new(compile_expr(rule_id, a)?),
            Box::new(compile_expr(rule_id, b)?),
        )),
        ExprAst::Or(a, b) => Ok(CompiledExpr::Or(
            Box::new(compile_expr(rule_id, a)?),
            Box::new(compile_expr(rule_id, b)?),
        )),
        ExprAst::Not(e) => Ok(CompiledExpr::Not(Box::new(compile_expr(rule_id, e)?))),
        ExprAst::HelperCall { name, args } => {
            let regex_arg = if name == "name_matches" {
                let pattern = args
                    .first()
                    .map(LiteralAst::as_str_value)
                    .unwrap_or_default();
                Some(
                    Regex::new(pattern).map_err(|source| DslError::InvalidRegex {
                        rule: rule_id.to_string(),
                        pattern: pattern.to_string(),
                        source,
                    })?,
                )
            } else {
                None
            };
            let pin_kind_arg = match (name.as_str(), args.first()) {
                ("has_pin_kind", Some(kind)) => Some(resolve_pin_kind(rule_id, kind)?),
                _ => None,
            };
            let class_arg = match (name.as_str(), args.first()) {
                ("class_is", Some(class)) => Some(normalize(class.as_str_value())),
                _ => None,
            };
            Ok(CompiledExpr::HelperCall(CompiledHelper {
                name: name.clone(),
                regex_arg,
                pin_kind_arg,
                class_arg,
            }))
        }
        ExprAst::FieldCmp { field, op, value } if is_pin_kind_field(field) => {
            Ok(CompiledExpr::PinKindCmp {
                op: *op,
                kind: resolve_pin_kind(rule_id, value)?,
            })
        }
        ExprAst::FieldCmp { field, op, value } => Ok(CompiledExpr::FieldCmp {
            field: field.clone(),
            op: *op,
            value: value.clone(),
            normalized: normalize(value.as_str_value()),
        }),
        ExprAst::FieldMatches { field, pattern } => {
            let regex = Regex::new(pattern).map_err(|source| DslError::InvalidRegex {
                rule: rule_id.to_string(),
                pattern: pattern.clone(),
                source,
            })?;
            Ok(CompiledExpr::FieldMatches {
                field: field.clone(),
                pattern: pattern.clone(),
                regex,
            })
        }
    }
}

enum Subject<'a> {
    Net(&'a signex_erc::context::ErcNet),
    Pin(&'a signex_erc::context::ErcPin),
    Component(&'a signex_erc::context::ErcSymbol),
    Sheet(&'a signex_erc::context::ErcChildSheet),
}

fn evaluate_rule(
    ctx: &ErcContext,
    target: TargetKind,
    expr: &CompiledExpr,
    message: &str,
    severity: Severity,
    rule_id: &RuleId,
    rule_kind: RuleKind,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    // Every finding of the rule: its own id and severity, at `location`.
    let base = |location: Point| Diagnostic {
        rule_id: rule_id.clone(),
        severity,
        ..Diagnostic::new(rule_kind, message, location)
    };

    match target {
        TargetKind::Net => {
            for net in &ctx.nets {
                if eval_expr(expr, Subject::Net(net)) {
                    // The finding carries the net; it is anchored at the
                    // net's representative pin, not at a fake origin.
                    out.push(
                        base(Point::new(0.0, 0.0))
                            .in_space(LocationSpace::Unplaced)
                            .for_net(NetFinding::from_net(net)),
                    );
                }
            }
        }
        TargetKind::Pin => {
            for symbol in &ctx.symbols {
                for pin in &symbol.pins {
                    if eval_expr(expr, Subject::Pin(pin)) {
                        out.push(
                            base(pin.world_pos)
                                .with_primary(SelectedItem::new(symbol.uuid, SelectedKind::Symbol))
                                .at_pin_number(pin.anchor()),
                        );
                    }
                }
            }
        }
        TargetKind::Component => {
            for symbol in &ctx.symbols {
                if eval_expr(expr, Subject::Component(symbol)) {
                    out.push(
                        base(symbol.position)
                            .with_primary(SelectedItem::new(symbol.uuid, SelectedKind::Symbol)),
                    );
                }
            }
        }
        TargetKind::Sheet => {
            for sheet in &ctx.child_sheets {
                if eval_expr(expr, Subject::Sheet(sheet)) {
                    out.push(
                        base(sheet.position)
                            .with_primary(SelectedItem::new(sheet.uuid, SelectedKind::ChildSheet)),
                    );
                }
            }
        }
    }

    out
}

fn eval_expr(expr: &CompiledExpr, subject: Subject<'_>) -> bool {
    match expr {
        CompiledExpr::And(a, b) => eval_expr(a, subject_ref(&subject)) && eval_expr(b, subject),
        CompiledExpr::Or(a, b) => eval_expr(a, subject_ref(&subject)) || eval_expr(b, subject),
        CompiledExpr::Not(e) => !eval_expr(e, subject),
        CompiledExpr::HelperCall(helper) => eval_helper(helper, subject),
        CompiledExpr::FieldCmp {
            field,
            op,
            value,
            normalized,
        } => eval_field_cmp(field, *op, value, normalized, subject),
        CompiledExpr::PinKindCmp { op, kind } => match subject {
            Subject::Pin(pin) => match op {
                CmpOp::Eq => pin.electrical_type == *kind,
                CmpOp::Ne => pin.electrical_type != *kind,
            },
            _ => false,
        },
        CompiledExpr::FieldMatches { field, regex, .. } => {
            eval_field_matches(field, regex, subject)
        }
    }
}

fn subject_ref<'a>(subject: &'a Subject<'a>) -> Subject<'a> {
    match subject {
        Subject::Net(n) => Subject::Net(n),
        Subject::Pin(p) => Subject::Pin(p),
        Subject::Component(c) => Subject::Component(c),
        Subject::Sheet(s) => Subject::Sheet(s),
    }
}

fn eval_helper(helper: &CompiledHelper, subject: Subject<'_>) -> bool {
    match (&*helper.name, subject) {
        ("has_driver", Subject::Net(net)) => net.has_driver,
        ("has_pullup", Subject::Net(net)) => net.has_pullup,
        ("has_pin_kind", Subject::Net(net)) => helper
            .pin_kind_arg
            .is_some_and(|kind| net.pin_types.contains(&kind)),
        ("name_matches", Subject::Net(net)) => {
            if let Some(regex) = &helper.regex_arg {
                net_name_matches(regex, &net.name)
            } else {
                false
            }
        }
        ("class_is", Subject::Net(net)) => helper
            .class_arg
            .as_ref()
            .is_some_and(|class| *class == normalize(&net.class)),
        ("is_driven", Subject::Pin(pin)) => is_driving_pin(pin.electrical_type),
        _ => false,
    }
}

enum Value {
    Str(String),
    /// Several strings; a comparison or match holds if ANY of them does
    /// (`!=` holds when NONE equals).
    Strs(Vec<String>),
    Bool(bool),
}

fn eval_field_cmp(
    field: &FieldExprAst,
    op: CmpOp,
    value: &LiteralAst,
    normalized: &str,
    subject: Subject<'_>,
) -> bool {
    let Some(lhs) = resolve_field(field, subject) else {
        return false;
    };

    match (lhs, value) {
        (Value::Bool(a), LiteralAst::Bool(b)) => match op {
            CmpOp::Eq => a == *b,
            CmpOp::Ne => a != *b,
        },
        (Value::Str(a), _) => match op {
            CmpOp::Eq => normalize(&a) == normalized,
            CmpOp::Ne => normalize(&a) != normalized,
        },
        (Value::Strs(all), _) => {
            let any_eq = all.iter().any(|a| normalize(a) == normalized);
            match op {
                CmpOp::Eq => any_eq,
                CmpOp::Ne => !any_eq,
            }
        }
        (Value::Bool(a), _) => {
            let b = normalized == "true";
            match op {
                CmpOp::Eq => a == b,
                CmpOp::Ne => a != b,
            }
        }
    }
}

fn eval_field_matches(field: &FieldExprAst, regex: &Regex, subject: Subject<'_>) -> bool {
    let Some(lhs) = resolve_field(field, subject) else {
        return false;
    };
    let is_net_name = matches!(field, FieldExprAst::Access { object, field }
        if object == "net" && (field == "name" || field == "names"));
    let hit = |s: &str| {
        if is_net_name {
            net_name_matches(regex, s)
        } else {
            regex.is_match(s)
        }
    };
    match lhs {
        Value::Str(s) => hit(&s),
        Value::Strs(all) => all.iter().any(|s| hit(s)),
        Value::Bool(_) => false,
    }
}

fn resolve_field(field: &FieldExprAst, subject: Subject<'_>) -> Option<Value> {
    match (field, subject) {
        (FieldExprAst::Access { object, field }, Subject::Net(net)) if object == "net" => {
            match field.as_str() {
                "name" => Some(Value::Str(net.name.clone())),
                "names" => Some(Value::Strs(net.names.clone())),
                "class" => Some(Value::Str(net.class.clone())),
                _ => None,
            }
        }
        (FieldExprAst::Access { object, field }, Subject::Pin(pin)) if object == "pin" => {
            match field.as_str() {
                "kind" => Some(Value::Str(pin_type_name(pin.electrical_type).to_string())),
                "required" => Some(Value::Bool(pin.required)),
                "connected" => Some(Value::Bool(pin.connected)),
                _ => None,
            }
        }
        (FieldExprAst::Access { object, field }, Subject::Component(symbol))
            if object == "component" =>
        {
            match field.as_str() {
                "ref_des" => Some(Value::Str(symbol.reference.clone())),
                "value" => Some(Value::Str(symbol.value.clone())),
                _ => None,
            }
        }
        (
            FieldExprAst::MethodCall {
                object,
                method,
                args,
            },
            Subject::Component(symbol),
        ) if object == "component" && method == "attr" => {
            let key = args.first()?.as_str_value();
            Some(Value::Str(
                symbol.attrs.get(key).cloned().unwrap_or_default(),
            ))
        }
        (FieldExprAst::MethodCall { object, method, .. }, Subject::Sheet(_))
            if object == "sheet" && method == "tagged" =>
        {
            // Unreachable through `compile()`, which rejects `sheet.tagged()`
            // until tag information is projected into `ErcContext` (#835).
            Some(Value::Bool(false))
        }
        _ => None,
    }
}

fn map_target(target: TargetKind) -> RuleTarget {
    match target {
        TargetKind::Net => RuleTarget::Net,
        TargetKind::Pin => RuleTarget::Pin,
        TargetKind::Component => RuleTarget::Component,
        TargetKind::Sheet => RuleTarget::Sheet,
    }
}

fn map_scope(scope: ScopeKind) -> AnalysisScope {
    match scope {
        ScopeKind::Local => AnalysisScope::Local,
        ScopeKind::Sheet => AnalysisScope::Sheet,
        ScopeKind::Hierarchical => AnalysisScope::Hierarchical,
        ScopeKind::Global => AnalysisScope::Global,
    }
}

fn map_applicability(app: &ApplicabilityAst) -> Applicability {
    match app {
        ApplicabilityAst::All => Applicability::All,
        ApplicabilityAst::TaggedSheets(v) => Applicability::TaggedSheets(v.clone()),
        ApplicabilityAst::NamedSheets(v) => Applicability::ExactSheets(v.clone()),
    }
}

fn map_severity(severity: SeverityKind) -> Severity {
    match severity {
        SeverityKind::Error => Severity::Error,
        SeverityKind::Warning => Severity::Warning,
        SeverityKind::Info => Severity::Info,
    }
}

/// Placeholder `RuleKind` for `Diagnostic::rule_kind`, which is not optional.
/// It is NOT the rule's identity — `Diagnostic::rule_id` (`user::<name>`) is,
/// and it reaches `Violation::rule_id`. Nothing reads the kind of a DSL
/// diagnostic: labels, overrides and quick fixes all resolve through
/// `RuleId::builtin_kind`, which is `None` for these.
fn fallback_kind(target: TargetKind) -> RuleKind {
    match target {
        TargetKind::Net => RuleKind::NetLabelConflict,
        TargetKind::Pin => RuleKind::UnusedPin,
        TargetKind::Component => RuleKind::DuplicateRefDesignator,
        TargetKind::Sheet => RuleKind::BadHierSheetPin,
    }
}

fn is_driving_pin(t: PinDirection) -> bool {
    matches!(
        t,
        PinDirection::Output
            | PinDirection::PowerOutput
            | PinDirection::ThreeStatable
            | PinDirection::OpenDrainLow
            | PinDirection::OpenDrainHigh
    )
}

/// Whether `field` is `pin.kind`, whose literals name a pin kind.
pub(crate) fn is_pin_kind_field(field: &FieldExprAst) -> bool {
    matches!(field, FieldExprAst::Access { object, field } if object == "pin" && field == "kind")
}

/// The pin kind `literal` names, accepting every spelling `parse_pin_type` does.
pub(crate) fn resolve_pin_kind(
    rule_id: &str,
    literal: &LiteralAst,
) -> Result<PinDirection, DslError> {
    parse_pin_type(literal.as_str_value()).ok_or_else(|| DslError::UnknownPinKind {
        rule: rule_id.to_string(),
        value: literal.as_str_value().to_string(),
    })
}

fn parse_pin_type(s: &str) -> Option<PinDirection> {
    match normalize(s).as_str() {
        "input" => Some(PinDirection::Input),
        "output" => Some(PinDirection::Output),
        "bidirectional" => Some(PinDirection::Bidirectional),
        "tristate" | "threestatable" => Some(PinDirection::ThreeStatable),
        "passive" => Some(PinDirection::Passive),
        "free" | "unspecified" | "unclassified" => Some(PinDirection::Unclassified),
        "powerin" | "powerinput" => Some(PinDirection::PowerInput),
        "powerout" | "poweroutput" => Some(PinDirection::PowerOutput),
        "opencollector" | "opendrainlow" => Some(PinDirection::OpenDrainLow),
        "openemitter" | "opendrainhigh" => Some(PinDirection::OpenDrainHigh),
        "notconnected" | "donotconnect" => Some(PinDirection::DoNotConnect),
        "groundreference" | "ground" => Some(PinDirection::GroundReference),
        "differential" => Some(PinDirection::Differential),
        "clock" => Some(PinDirection::Clock),
        _ => None,
    }
}

fn pin_type_name(t: PinDirection) -> &'static str {
    match t {
        PinDirection::Input => "Input",
        PinDirection::Output => "Output",
        PinDirection::Bidirectional => "Bidirectional",
        PinDirection::ThreeStatable => "ThreeStatable",
        PinDirection::Passive => "Passive",
        PinDirection::PowerInput => "PowerInput",
        PinDirection::PowerOutput => "PowerOutput",
        PinDirection::GroundReference => "GroundReference",
        PinDirection::OpenDrainLow => "OpenDrainLow",
        PinDirection::OpenDrainHigh => "OpenDrainHigh",
        PinDirection::Differential => "Differential",
        PinDirection::Clock => "Clock",
        PinDirection::DoNotConnect => "DoNotConnect",
        PinDirection::Unclassified => "Unclassified",
    }
}

/// Whether `regex` matches a net name as written or its join key (#3682),
/// as a net class pattern does: `matches "^VCC$"` holds on `" VCC "` and a
/// saved `matches "^ VCC"` keeps matching it. `==` already ignores spaces.
fn net_name_matches(regex: &Regex, name: &str) -> bool {
    regex.is_match(name) || regex.is_match(signex_types::schematic::join_key_or_self(name))
}

fn normalize(s: &str) -> String {
    s.chars()
        .filter(|c| *c != '_' && *c != '-' && !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{parse_pin_type, pin_type_name};
    use signex_types::schematic::PinDirection;

    /// Every name `pin.kind` compared against before #676 must still parse
    /// back to its own kind, so no existing rule changes meaning. The list is
    /// every `PinDirection`: a new variant breaks `pin_type_name`'s exhaustive
    /// match first, and must be added here too.
    #[test]
    fn every_pin_kind_name_parses_back_to_itself() {
        for kind in [
            PinDirection::Input,
            PinDirection::Output,
            PinDirection::Bidirectional,
            PinDirection::ThreeStatable,
            PinDirection::Passive,
            PinDirection::PowerInput,
            PinDirection::PowerOutput,
            PinDirection::GroundReference,
            PinDirection::OpenDrainLow,
            PinDirection::OpenDrainHigh,
            PinDirection::Differential,
            PinDirection::Clock,
            PinDirection::DoNotConnect,
            PinDirection::Unclassified,
        ] {
            assert_eq!(parse_pin_type(pin_type_name(kind)), Some(kind));
        }
    }
}
