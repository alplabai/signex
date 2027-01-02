//! The constraint sets of a project (#2398, #2530) as the core plans them:
//! a set made, given new limits, applied to a scope or taken off one
//! (#4329). Each is one edit of the project's DRC rules that holds the set
//! and the rules it writes together, for the `rules_set_*` commands and the
//! Rules tab's cards. The text edits are `signex_drc_dsl::table::sets`.
//! Behaviour: `docs/DRC_RULES.md`, "Constraint sets".

use std::collections::BTreeSet;

use serde_json::{Value, json};
use signex_commands::reply::{RuleSetReply, RuleSetRow, RuleSetUseRow, reply_data};
use signex_drc::WrittenRuleEdit;
use signex_drc_dsl::messages::RuleLayer;
use signex_drc_dsl::table::{self, EditError, RuleTable, sets};
use signex_i18n_ids::Translatable;
use signex_types::project::{DrcRuleSet, NamedRuleSet};

use super::drc_rules::FabLimits;
use super::{CommandCall, CommandPlan, DrcRulesPlan, PlanRefusal, RuleRefusal, RulesAnswer};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::queries::text;
use crate::app::state::typed_rules_text::set_or_preset_may_change;
use crate::app::state::{DocumentState, ProjectId};

/// One set as the answers give it, typed (`rules_set_unapply`, #4329).
fn set_row(name: &str, set: &NamedRuleSet) -> RuleSetRow {
    RuleSetRow {
        name: name.to_string(),
        limits: set.limits.clone(),
        severity: set.severity.clone().unwrap_or_else(|| "error".into()),
        uses: (set.uses.iter())
            .map(|u| RuleSetUseRow {
                scope: u.scope.clone(),
                rules: u.rules.clone(),
            })
            .collect(),
    }
}

/// One set as the answers give it.
pub(crate) fn set_json(name: &str, set: &NamedRuleSet) -> Value {
    json!(set_row(name, set))
}

/// The #4310 lines for set `name` applied to `scope`: the limits a class
/// pair use does not apply (#4329).
pub(crate) fn pair_use_notes(name: &str, set: &NamedRuleSet, scope: &str) -> Vec<Translatable> {
    signex_drc_dsl::pair_use_notes(RuleLayer::Project, name, set, scope)
}

/// The rule names a set wrote, over all its uses.
fn written(set: &NamedRuleSet) -> BTreeSet<String> {
    set.uses.iter().flat_map(|u| u.rules.clone()).collect()
}

/// `drc` with `text` as its rule text and `name` set to `set`. The severity
/// entries of rules the edit adds or removes are dropped, and so are those
/// of rules whose `then` word the set changed, so the set's severity governs
/// them.
fn with_set(
    drc: &DrcRuleSet,
    name: &str,
    before: Option<&NamedRuleSet>,
    set: NamedRuleSet,
    text: String,
) -> DrcRuleSet {
    let old = before.map(written).unwrap_or_default();
    let new = written(&set);
    let was = table::table(drc.dsl.as_deref().unwrap_or_default());
    let now = table::table(&text);
    let severity = |rows: &RuleTable, rule: &str| rows.row(rule).map(|row| row.severity);
    let mut after = drc.clone();
    for rule in old.intersection(&new) {
        if severity(&was, rule) != severity(&now, rule) {
            signex_drc::follow_written_rule_edit(&mut after, WrittenRuleEdit::SeveritySet(rule));
        }
    }
    for rule in old.symmetric_difference(&new) {
        signex_drc::follow_written_rule_edit(&mut after, WrittenRuleEdit::Dropped(rule));
    }
    after.dsl = (!text.trim().is_empty()).then_some(text);
    after.sets.insert(name.to_string(), set);
    after
}

/// The set called `name`, or the refusal.
fn held<'a>(drc: &'a DrcRuleSet, name: &str) -> Result<&'a NamedRuleSet, String> {
    (drc.sets.get(name)).ok_or_else(|| format!("no constraint set is called '{name}'"))
}

/// A text edit of one use of a set: `sets::apply_set` or
/// `sets::unapply_set`.
type UseEdit = fn(&str, &str, &NamedRuleSet, &str) -> Result<(String, NamedRuleSet), EditError>;

/// The DRC rules after an edit of a set, and the set as it leaves it.
type SetEdit = Result<(DrcRuleSet, NamedRuleSet), RuleRefusal>;

/// Two operands that must both be given.
fn both<'a>(
    operands: &'a OperandValues,
    first: &str,
    second: &str,
) -> Result<(&'a str, &'a str), String> {
    (text(operands, first).zip(text(operands, second)))
        .ok_or_else(|| format!("needs the operands `{first}` and `{second}`"))
}

fn planned(project: ProjectId, drc: DrcRuleSet, answer: RulesAnswer) -> CommandPlan {
    CommandPlan::DrcRules(DrcRulesPlan {
        project,
        drc: Some(drc),
        fab: FabLimits::default(),
        answer,
    })
}

impl DocumentState {
    /// A new set `name` of `values` (`min_clearance=0.8mm, ...`), applied
    /// nowhere yet.
    pub(crate) fn rule_set_created(
        &self,
        id: ProjectId,
        name: &str,
        values: &str,
        severity: Option<&str>,
    ) -> SetEdit {
        let name = name.trim();
        if !sets::is_set_name(name) {
            let why = "a set name is letters, digits and _, not starting with a digit";
            return Err(why.to_string().into());
        }
        let drc = self.open_drc_rules(id)?;
        if drc.sets.contains_key(name) {
            return Err(format!("a constraint set called '{name}' already exists").into());
        }
        let set = sets::new_set(values, severity)?;
        let text = drc.dsl.clone().unwrap_or_default();
        Ok((with_set(drc, name, None, set.clone(), text), set))
    }

    /// Set `name` with new limits and severity: every rule it wrote follows.
    /// Refused while typed rules text waits (`text_waits`), as the other
    /// edits of a set below are.
    pub(crate) fn rule_set_redefined(
        &self,
        id: ProjectId,
        name: &str,
        values: &str,
        severity: Option<&str>,
        text_waits: bool,
    ) -> SetEdit {
        set_or_preset_may_change(text_waits)?;
        let drc = self.open_drc_rules(id)?;
        let held = held(drc, name)?;
        let mut fresh = sets::new_set(values, severity)?;
        // No severity given keeps the set's own.
        if severity.is_none_or(|s| s.trim().is_empty()) {
            fresh.severity = held.severity.clone();
        }
        let src = drc.dsl.as_deref().unwrap_or_default();
        let (text, set) = sets::sync_set(src, name, &sets::redefined(held, fresh))?;
        Ok((with_set(drc, name, Some(held), set.clone(), text), set))
    }

    /// Set `name` applied to `scope` (`class == "HV"`): one rule per kind it
    /// limits, written anew when already applied there.
    pub(crate) fn rule_set_applied(
        &self,
        id: ProjectId,
        name: &str,
        scope: &str,
        text_waits: bool,
    ) -> SetEdit {
        set_or_preset_may_change(text_waits)?;
        self.rule_set_use(id, name, scope, sets::apply_set)
    }

    /// Set `name`'s use on `scope` and the rules it wrote there removed; the
    /// set and its other uses stay (#4329).
    pub(crate) fn rule_set_unapplied(
        &self,
        id: ProjectId,
        name: &str,
        scope: &str,
        text_waits: bool,
    ) -> SetEdit {
        set_or_preset_may_change(text_waits)?;
        self.rule_set_use(id, name, scope, sets::unapply_set)
    }

    /// Whether a preset worked out on the DRC rules `base` may be stored:
    /// typed rules text does not wait and `id`'s rules are still `base`.
    pub(crate) fn preset_may_apply(
        &self,
        id: ProjectId,
        base: &DrcRuleSet,
        text_waits: bool,
    ) -> Result<(), String> {
        set_or_preset_may_change(text_waits)?;
        if self.open_drc_rules(id)? != base {
            return Err("the rules changed since the preview; pick the preset again".into());
        }
        Ok(())
    }

    fn rule_set_use(&self, id: ProjectId, name: &str, scope: &str, edit: UseEdit) -> SetEdit {
        let drc = self.open_drc_rules(id)?;
        let held = held(drc, name)?;
        let src = drc.dsl.as_deref().unwrap_or_default();
        let (text, set) = edit(src, name, held, scope)?;
        Ok((with_set(drc, name, Some(held), set.clone(), text), set))
    }

    /// `rules_set_create document= name= values= [severity=]`.
    pub(super) fn plan_rules_set_create(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = self.rules_project(call, operands)?;
        let (name, values) = both(operands, "name", "values")?;
        let severity = text(operands, "severity");
        let (drc, set) = self.rule_set_created(project, name, values, severity)?;
        let answer = json!({ "set": set_json(name.trim(), &set) });
        Ok(planned(project, drc, RulesAnswer::Planned(answer)))
    }

    /// `rules_set_edit document= set= values= [severity=]`.
    pub(super) fn plan_rules_set_edit(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = self.rules_project(call, operands)?;
        let (name, values) = both(operands, "set", "values")?;
        let severity = text(operands, "severity");
        // No command is asked about typed rules text.
        let (drc, set) = self.rule_set_redefined(project, name, values, severity, false)?;
        let answer = json!({ "set": set_json(name, &set) });
        Ok(planned(project, drc, RulesAnswer::Planned(answer)))
    }

    /// `rules_set_apply document= set= scope=`.
    pub(super) fn plan_rules_set_apply(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = self.rules_project(call, operands)?;
        let (name, scope) = both(operands, "set", "scope")?;
        let (drc, set) = self.rule_set_applied(project, name, scope, false)?;
        let written = table::parse_scope(scope)
            .ok()
            .map(|s| table::scope_text(&s));
        let rules: Vec<String> = set
            .uses
            .iter()
            .find(|u| Some(&u.scope) == written.as_ref())
            .map(|u| u.rules.clone())
            .unwrap_or_default();
        let answer = RulesAnswer::Noted {
            answer: json!({ "set": set_json(name, &set), "rules": rules }),
            notes: pair_use_notes(name, &set, scope),
        };
        Ok(planned(project, drc, answer))
    }

    /// `rules_set_unapply document= set= scope=`.
    pub(super) fn plan_rules_set_unapply(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = self.rules_project(call, operands)?;
        let (name, scope) = both(operands, "set", "scope")?;
        let (drc, set) = self.rule_set_unapplied(project, name, scope, false)?;
        let answer = reply_data(&RuleSetReply {
            set: set_row(name, &set),
        })?;
        Ok(planned(project, drc, RulesAnswer::Planned(answer)))
    }
}
