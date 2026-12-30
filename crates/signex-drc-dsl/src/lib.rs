//! The DRC rule language (#2307 step 2b): rule text from the rule layers
//! (a profile's `drc.dsl`, the project's `rules.drc.dsl`) parsed,
//! validated and compiled into `signex_drc::UserRule`s. The same family as
//! `signex-erc-dsl`. Reference: `docs/DRC_RULES.md`; design and
//! precedence: `docs/architecture/pcb-drc.md`, "Rule language".
//! `schematic_rules` builds the rules a schematic's Net Parameters
//! directives ask for (#1489) and merges them into rule text.

pub mod ast;
mod compile;
#[cfg(any(test, feature = "test-support"))]
pub mod fixture;
pub mod hermetic;
pub mod messages;
pub mod parser;
pub mod schematic_rules;
pub mod table;

use std::collections::BTreeSet;

use signex_drc::UserRule;
use signex_i18n_ids::Translatable;
use signex_types::project::DrcRuleSet;

use messages::{RuleLayer, Standing};

pub use ast::Span;
pub use compile::length_nm;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// The rule (or, for a syntax error, the whole text) is not applied.
    Error,
    /// The rule is valid but not applied, or applied with a caveat.
    Warning,
}

/// One finding about the rule text.
#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostic {
    pub level: Level,
    /// The rule's name; `None` for a syntax error.
    pub rule: Option<String>,
    /// Byte span in the text.
    pub span: Span,
    /// A catalog message (`messages`), or the parser's own words verbatim
    /// for a syntax error; the caller renders it (#3681).
    pub message: Translatable,
}

impl Diagnostic {
    /// 1-based line and column (in characters) of the span's start.
    pub fn line_col(&self, src: &str) -> (usize, usize) {
        let before = &src[..self.span.start.min(src.len())];
        let line = before.matches('\n').count() + 1;
        let col = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
        (line, col)
    }

    /// `line 2, column 5: rule 'hv': ...`, as a catalog message.
    pub fn render(&self, src: &str) -> Translatable {
        let (line, col) = self.line_col(src);
        messages::at(line, col, self.rule.as_deref(), self.message.clone())
    }
}

/// The rules of one text and what was said about it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Compiled {
    /// The rules applied, in written order.
    pub rules: Vec<UserRule>,
    pub diagnostics: Vec<Diagnostic>,
    /// Rules written but not applied: invalid, repeated, or naming
    /// something not measured yet.
    pub not_applied: usize,
    /// The text has a syntax error, so none of it is applied.
    pub unparsed: bool,
    /// Valid rules written `disabled` (#2398): kept, not applied, not
    /// counted in `not_applied`.
    pub disabled: usize,
}

/// Parse, validate and compile `src`. A syntax error applies no rule of
/// the text; an invalid rule (or a second valid rule of the same name) is
/// dropped alone; a rule naming something not measured yet is not applied.
pub fn compile(src: &str) -> Compiled {
    compile_with_standing(src).0
}

/// [`compile`], with where each diagnostic's rule stands, in the order of
/// `diagnostics` (a syntax error's rule: not applied).
fn compile_with_standing(src: &str) -> (Compiled, Vec<Standing>) {
    let asts = match parser::parse(src) {
        Ok(asts) => asts,
        Err(errors) => {
            let diagnostics = errors
                .into_iter()
                .map(|(span, message)| Diagnostic {
                    level: Level::Error,
                    rule: None,
                    span,
                    message: messages::syntax(message),
                })
                .collect();
            let compiled = Compiled {
                diagnostics,
                unparsed: true,
                ..Compiled::default()
            };
            let standing = vec![Standing::NotApplied; compiled.diagnostics.len()];
            return (compiled, standing);
        }
    };
    let mut out = Compiled::default();
    let mut standing = Vec::new();
    for judged in judge(&asts) {
        out.not_applied += usize::from(judged.not_applied);
        out.disabled += usize::from(judged.disabled);
        let stands = match (judged.applied, judged.disabled) {
            (true, _) => Standing::Applied,
            (false, true) => Standing::Disabled,
            (false, false) => Standing::NotApplied,
        };
        standing.extend(judged.said.iter().map(|_| stands));
        out.diagnostics.extend(judged.said);
        if judged.applied
            && let Some(rule) = judged.rule
        {
            out.rules.push(rule);
        }
    }
    (out, standing)
}

/// What one parsed rule came to, in written order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Judged {
    /// The compiled rule, also for a disabled one; `None` when invalid,
    /// repeated or not checked yet.
    pub(crate) rule: Option<UserRule>,
    /// Run DRC applies it.
    pub(crate) applied: bool,
    /// Written, meant to apply, and not applied.
    pub(crate) not_applied: bool,
    /// Written `disabled` and valid.
    pub(crate) disabled: bool,
    pub(crate) said: Vec<Diagnostic>,
}

/// Judge each rule: only a valid rule takes its name, so an invalid one
/// leaves it free; a second rule of a taken name is an error. A disabled
/// rule takes its name and is checked like any other, but never applied.
pub(crate) fn judge(asts: &[ast::RuleAst]) -> Vec<Judged> {
    let mut names = BTreeSet::new();
    let mut out = Vec::with_capacity(asts.len());
    for ast in asts {
        let name = ast.name.text.as_str();
        if names.contains(name) {
            out.push(Judged {
                rule: None,
                applied: false,
                not_applied: true,
                disabled: false,
                said: vec![Diagnostic {
                    level: Level::Error,
                    rule: Some(name.to_string()),
                    span: ast.name.span.clone(),
                    message: messages::name_taken(),
                }],
            });
            continue;
        }
        let judged = match compile::compile_rule(ast) {
            compile::Outcome::Rule(rule, said) => {
                names.insert(name);
                Judged {
                    rule: Some(rule),
                    applied: !ast.disabled,
                    not_applied: false,
                    disabled: ast.disabled,
                    said,
                }
            }
            compile::Outcome::NotChecked(said) => {
                names.insert(name);
                Judged {
                    rule: None,
                    applied: false,
                    not_applied: !ast.disabled,
                    disabled: ast.disabled,
                    said,
                }
            }
            compile::Outcome::Dropped(said) => Judged {
                rule: None,
                applied: false,
                not_applied: true,
                disabled: false,
                said,
            },
        };
        out.push(judged);
    }
    out
}

/// The rules of the rule layers and the Messages lines about them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LayeredRules {
    pub rules: Vec<UserRule>,
    /// Catalog lines (`messages::layer_line`); the caller renders them.
    pub messages: Vec<Translatable>,
    /// Rules not applied, over every layer.
    pub not_applied: usize,
    /// Layers whose text has a syntax error, so none of it is applied.
    pub unparsed: usize,
}

/// Compile the `dsl` text of `profile` then `project`. A project rule
/// replaces a profile rule of the same name (a later layer wins). Each
/// message names its layer and says what was not applied.
pub fn compile_layers(profile: Option<&DrcRuleSet>, project: Option<&DrcRuleSet>) -> LayeredRules {
    let mut out = LayeredRules::default();
    let layers = [(RuleLayer::Profile, profile), (RuleLayer::Project, project)];
    for (layer, set) in layers {
        out.messages.extend(
            set.into_iter()
                .flat_map(|s| set_limits_not_checked(layer, s)),
        );
        let Some(src) = set.and_then(|s| s.dsl.as_deref()) else {
            continue;
        };
        let (compiled, standing) = compile_with_standing(src);
        out.not_applied += compiled.not_applied;
        out.unparsed += usize::from(compiled.unparsed);
        let lines = (compiled.diagnostics.iter())
            .zip(standing)
            .map(|(d, stands)| messages::standing_line(layer, d, src, stands));
        out.messages.extend(lines);
        for rule in compiled.rules {
            out.rules.retain(|r| r.name != rule.name);
            out.rules.push(rule);
        }
    }
    out
}

/// One line per limit of `set`'s applied named rule sets that writes no
/// rule, set by set and key by key: a key no limit field knows (#4303), or
/// a known one of a board-wide kind, which a set never applies (#4305).
/// The check never reads such a limit. Then, for each use of a set on a
/// class pair, each scoped limit but the clearance, which a pair use does
/// not apply (#4310). A set applied nowhere asks nothing of the board and
/// says nothing. The file keeps the key (`NamedRuleSet::limits`) until the
/// set is changed.
fn set_limits_not_checked(layer: RuleLayer, set: &DrcRuleSet) -> Vec<Translatable> {
    let mut out: Vec<Translatable> = (set.sets.iter())
        .filter(|(_, named)| !named.uses.is_empty())
        .flat_map(|(name, named)| named.limits.keys().map(move |key| (name, key)))
        .filter_map(|(name, key)| match table::LimitField::from_id(key) {
            None => Some(messages::set_limit_not_checked(layer, name, key)),
            Some(field) if !field.kind().is_scoped() => {
                Some(messages::set_limit_board_wide(layer, name, key))
            }
            Some(_) => None,
        })
        .collect();
    for (name, named) in &set.sets {
        for set_use in &named.uses {
            out.extend(pair_use_notes(layer, name, named, &set_use.scope));
        }
    }
    out
}

/// For set `name`'s use on `scope` (a scope cell's text), when that scope
/// is a class pair: one line per scoped limit but the clearance, which a
/// pair use does not apply (#4310). Nothing for any other scope. The run
/// says it on every check, and `rules_set_apply` as soon as the set is
/// applied (#4329).
pub fn pair_use_notes(
    layer: RuleLayer,
    name: &str,
    set: &signex_types::project::NamedRuleSet,
    scope: &str,
) -> Vec<Translatable> {
    let Ok(signex_drc::NetScope::ClassPair(a, b)) = table::parse_scope(scope) else {
        return Vec::new();
    };
    (set.limits.keys())
        .filter(|key| {
            table::LimitField::from_id(key)
                .is_some_and(|f| f.kind().is_scoped() && f.kind() != table::RuleKind::Clearance)
        })
        .map(|key| messages::set_limit_not_between(layer, name, key, &a, &b))
        .collect()
}

#[cfg(test)]
mod base_rules_tests;
#[cfg(test)]
mod messages_tests;
#[cfg(test)]
mod rule_gap_tests;
#[cfg(test)]
mod tests;
