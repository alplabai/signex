//! What the rule language says about rule text (#3681): each compile
//! message is a catalog message whose values (a rule, a word, a limit, a
//! length) are arguments. The caller renders them with its own `I18n`: the
//! Rules tab, the `rules_*` commands, Run DRC's Messages, `check_drc` and
//! `signex-batch`. The en-US text is `signex-i18n`'s
//! `locales/en-US/drc_dsl.ftl`.

use signex_i18n_ids::{Translatable, UserText, ids};

use crate::{Diagnostic, Level};

/// The rule layer a text comes from, as a layer's line names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleLayer {
    /// A rule profile's `drc.dsl`.
    Profile,
    /// The project's `rules.drc.dsl`.
    Project,
}

impl RuleLayer {
    fn name(self) -> Translatable {
        Translatable::new(match self {
            RuleLayer::Profile => ids::DRC_DSL_LAYER_PROFILE,
            RuleLayer::Project => ids::DRC_DSL_LAYER_PROJECT,
        })
    }
}

/// `d` as a line of `layer`'s messages, saying what was not applied: the
/// whole text for a syntax error, the rule for any other error.
pub fn layer_line(layer: RuleLayer, d: &Diagnostic, src: &str) -> Translatable {
    let id = match (d.level, &d.rule) {
        (Level::Error, None) => ids::DRC_DSL_TEXT_NOT_APPLIED,
        (Level::Error, Some(_)) => ids::DRC_DSL_RULE_SKIPPED,
        (Level::Warning, _) => ids::DRC_DSL_WARNING,
    };
    Translatable::new(id)
        .arg("layer", layer.name())
        .arg("said", d.render(src))
}

/// Where the rule a diagnostic is about stands after the compile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Standing {
    /// Run DRC applies it.
    Applied,
    /// Written `disabled`: never applied, and nothing is owed for it.
    Disabled,
    /// Meant to apply and not applied: counted in `not_applied`.
    NotApplied,
}

/// [`layer_line`] for a diagnostic of a rule that stands at `standing`
/// (#4303 review): a warning that leaves nothing unchecked (a clearance
/// over 10 mm on an applied rule, any warning of a disabled rule) is a
/// caution, and the warning of a rule not applied is that rule's line, which
/// `not_applied` already counts.
pub(crate) fn standing_line(
    layer: RuleLayer,
    d: &Diagnostic,
    src: &str,
    standing: Standing,
) -> Translatable {
    let unit_question = d.message.id() == Some(ids::DRC_DSL_CLEARANCE_OVER_WARN);
    let id = match (d.level, standing) {
        (Level::Error, _) => return layer_line(layer, d, src),
        (Level::Warning, Standing::Disabled) => ids::DRC_DSL_CAUTION,
        (Level::Warning, Standing::Applied) if unit_question => ids::DRC_DSL_CAUTION,
        (Level::Warning, Standing::Applied) => ids::DRC_DSL_WARNING,
        (Level::Warning, Standing::NotApplied) => ids::DRC_DSL_WARNING_NOT_APPLIED,
    };
    Translatable::new(id)
        .arg("layer", layer.name())
        .arg("said", d.render(src))
}

/// A limit `limit` of `layer`'s named rule set `set` that no limit field
/// knows (#4303): it writes no rule, so nothing checks it.
pub fn set_limit_not_checked(layer: RuleLayer, set: &str, limit: &str) -> Translatable {
    Translatable::new(ids::DRC_DSL_SET_LIMIT_NOT_CHECKED)
        .arg("layer", layer.name())
        .arg("set", set)
        .arg("limit", limit)
}

/// A known limit `limit` of `layer`'s named rule set `set` whose rule kind
/// is board-wide (#4305): a set writes scoped rules only, so nothing
/// checks it.
pub fn set_limit_board_wide(layer: RuleLayer, set: &str, limit: &str) -> Translatable {
    Translatable::new(ids::DRC_DSL_SET_LIMIT_BOARD_WIDE)
        .arg("layer", layer.name())
        .arg("set", set)
        .arg("limit", limit)
}

/// A scoped limit `limit` of `layer`'s named rule set `set`, used between
/// the classes `a` and `b`, where only the clearance applies (#4310).
pub fn set_limit_not_between(
    layer: RuleLayer,
    set: &str,
    limit: &str,
    a: &str,
    b: &str,
) -> Translatable {
    Translatable::new(ids::DRC_DSL_SET_LIMIT_NOT_BETWEEN)
        .arg("layer", layer.name())
        .arg("set", set)
        .arg("limit", limit)
        .arg("class", a)
        .arg("other", b)
}

/// `message` at 1-based `line` and `column`, of rule `rule` when it has
/// one. The numbers are text, so they read as digits without grouping.
pub fn at(line: usize, column: usize, rule: Option<&str>, message: Translatable) -> Translatable {
    let located = match rule {
        Some(rule) => Translatable::new(ids::DRC_DSL_AT_RULE).arg("rule", rule),
        None => Translatable::new(ids::DRC_DSL_AT),
    };
    located
        .arg("line", line.to_string())
        .arg("column", column.to_string())
        .arg("message", message)
}

/// The parser's own words for a syntax error: not ours, kept as written.
pub fn syntax(text: String) -> Translatable {
    Translatable::verbatim(UserText::new(text))
}

/// Rule-language words as `a, b or c`; one word alone as it is.
pub fn or_list(words: &[&str]) -> Translatable {
    match words.split_last() {
        Some((last, [])) => Translatable::verbatim(UserText::new(*last)),
        Some((last, rest)) => Translatable::new(ids::DRC_DSL_OR_LIST)
            .arg("rest", rest.join(", "))
            .arg("last", *last),
        None => Translatable::verbatim(UserText::new("")),
    }
}

pub fn name_taken() -> Translatable {
    Translatable::new(ids::DRC_DSL_NAME_TAKEN)
}

/// `target` is not a rule target; `known` are the targets.
pub fn unknown_target(target: &str, known: &[&str]) -> Translatable {
    Translatable::new(ids::DRC_DSL_UNKNOWN_TARGET)
        .arg("target", target)
        .arg("known", or_list(known))
}

pub fn between_clearance_only() -> Translatable {
    Translatable::new(ids::DRC_DSL_BETWEEN_CLEARANCE_ONLY)
}

/// Clearance to `object` (`hole`, `edge`) has its own target.
pub fn object_not_checked(object: &str) -> Translatable {
    Translatable::new(ids::DRC_DSL_OBJECT_NOT_CHECKED).arg("object", object)
}

pub fn unknown_object(object: &str) -> Translatable {
    Translatable::new(ids::DRC_DSL_UNKNOWN_OBJECT).arg("object", object)
}

/// A `target` rule narrows only by the side its parts sit on.
pub fn side_only(target: &str) -> Translatable {
    Translatable::new(ids::DRC_DSL_SIDE_ONLY).arg("target", target)
}

/// A `target` rule narrows by nets only, never by a layer (#4388).
pub fn no_layer(target: &str) -> Translatable {
    Translatable::new(ids::DRC_DSL_NO_LAYER).arg("target", target)
}

pub fn board_wide(target: &str) -> Translatable {
    Translatable::new(ids::DRC_DSL_BOARD_WIDE).arg("target", target)
}

pub fn one_other_class() -> Translatable {
    Translatable::new(ids::DRC_DSL_ONE_OTHER_CLASS)
}

pub fn one_layer() -> Translatable {
    Translatable::new(ids::DRC_DSL_ONE_LAYER)
}

/// `subject` takes `==`, not `matches`.
pub fn is_not_matches(subject: &str) -> Translatable {
    Translatable::new(ids::DRC_DSL_IS_NOT_MATCHES).arg("subject", subject)
}

pub fn no_region() -> Translatable {
    Translatable::new(ids::DRC_DSL_NO_REGION)
}

pub fn unknown_condition(condition: &str) -> Translatable {
    Translatable::new(ids::DRC_DSL_UNKNOWN_CONDITION).arg("condition", condition)
}

pub fn one_net_scope() -> Translatable {
    Translatable::new(ids::DRC_DSL_ONE_NET_SCOPE)
}

pub fn other_class_clearance_only() -> Translatable {
    Translatable::new(ids::DRC_DSL_OTHER_CLASS_CLEARANCE_ONLY)
}

pub fn other_class_needs_class() -> Translatable {
    Translatable::new(ids::DRC_DSL_OTHER_CLASS_NEEDS_CLASS)
}

pub fn not_copper(layer: &str) -> Translatable {
    Translatable::new(ids::DRC_DSL_NOT_COPPER).arg("layer", layer)
}

pub fn minimum_only(field: &str) -> Translatable {
    Translatable::new(ids::DRC_DSL_MINIMUM_ONLY).arg("field", field)
}

pub fn maximum_only(field: &str) -> Translatable {
    Translatable::new(ids::DRC_DSL_MAXIMUM_ONLY).arg("field", field)
}

/// `field` is not one of `fields`, the ones the target takes.
pub fn unknown_field(field: &str, fields: &[&str]) -> Translatable {
    Translatable::new(ids::DRC_DSL_UNKNOWN_FIELD)
        .arg("field", field)
        .arg("fields", or_list(fields))
}

pub fn limited_twice(field: &str) -> Translatable {
    Translatable::new(ids::DRC_DSL_LIMITED_TWICE).arg("field", field)
}

/// A minimum `min` above the maximum `max`, both as written.
pub fn min_above_max(min: &str, max: &str) -> Translatable {
    Translatable::new(ids::DRC_DSL_MIN_ABOVE_MAX)
        .arg("min", min)
        .arg("max", max)
}

pub fn max_track_zero() -> Translatable {
    Translatable::new(ids::DRC_DSL_MAX_TRACK_ZERO)
}

pub fn max_hole_zero() -> Translatable {
    Translatable::new(ids::DRC_DSL_MAX_HOLE_ZERO)
}

pub fn zero_checks_nothing() -> Translatable {
    Translatable::new(ids::DRC_DSL_ZERO_CHECKS_NOTHING)
}

/// A clearance of `mm` over 100 mm, refused. The value is text, as the
/// compiler always wrote it.
pub fn clearance_over_max(mm: f64) -> Translatable {
    Translatable::new(ids::DRC_DSL_CLEARANCE_OVER_MAX).arg("value", mm.to_string())
}

/// A clearance of `mm` over 10 mm, kept with a warning.
pub fn clearance_over_warn(mm: f64) -> Translatable {
    Translatable::new(ids::DRC_DSL_CLEARANCE_OVER_WARN).arg("value", mm.to_string())
}

/// A bare `number` without a unit.
pub fn needs_unit(number: &str) -> Translatable {
    Translatable::new(ids::DRC_DSL_NEEDS_UNIT).arg("number", number)
}

pub fn unknown_unit(unit: &str) -> Translatable {
    Translatable::new(ids::DRC_DSL_UNKNOWN_UNIT).arg("unit", unit)
}

/// A length that does not convert, and why.
pub fn not_a_length(error: &str) -> Translatable {
    Translatable::new(ids::DRC_DSL_NOT_A_LENGTH).arg("error", error)
}
