//! Constraint sets in the app (#2398, #2530): create, redefine, apply and
//! remove a use (#4329), each one undo step that stores the set and the
//! rules it writes together. The edits are planned in
//! `state/commands/rule_sets.rs`, as the `rules_set_*` commands' are.
//! Behaviour: `docs/DRC_RULES.md`, "Constraint sets".

use signex_i18n::RenderTranslatable;
use signex_types::project::{DrcRuleSet, NamedRuleSet};

use super::rule_refusal;
use super::source::store_drc_rules;
use crate::app::Signex;
use crate::app::state::ProjectId;
use crate::app::state::commands::{RuleRefusal, rule_sets};

impl Signex {
    /// A new set `name` of `values` (`min_clearance=0.8mm, ...`), applied
    /// nowhere yet.
    pub(crate) fn create_rule_set(
        &mut self,
        id: ProjectId,
        name: &str,
        values: &str,
        severity: Option<&str>,
    ) -> Result<NamedRuleSet, String> {
        create_rule_set(self, id, name, values, severity)
    }

    /// Give set `name` new limits and severity: every rule it wrote follows.
    pub(crate) fn redefine_rule_set(
        &mut self,
        id: ProjectId,
        name: &str,
        values: &str,
        severity: Option<&str>,
    ) -> Result<NamedRuleSet, String> {
        redefine_rule_set(self, id, name, values, severity)
    }

    /// Apply set `name` to `scope` (`class == "HV"`): one rule per kind it
    /// limits, written anew when already applied there.
    pub(crate) fn apply_rule_set(
        &mut self,
        id: ProjectId,
        name: &str,
        scope: &str,
    ) -> Result<NamedRuleSet, String> {
        apply_rule_set(self, id, name, scope)
    }

    /// Remove set `name`'s use on `scope` and the rules it wrote there; the
    /// set and its other uses stay (#4329).
    pub(crate) fn unapply_rule_set(
        &mut self,
        id: ProjectId,
        name: &str,
        scope: &str,
    ) -> Result<NamedRuleSet, String> {
        unapply_rule_set(self, id, name, scope)
    }
}

/// Store the planned edit of a set, or say why it is refused.
fn store(
    app: &mut Signex,
    id: ProjectId,
    planned: Result<(DrcRuleSet, NamedRuleSet), RuleRefusal>,
) -> Result<NamedRuleSet, String> {
    let (drc, set) = planned.map_err(rule_refusal)?;
    store_drc_rules(app, id, drc)?;
    Ok(set)
}

fn create_rule_set(
    app: &mut Signex,
    id: ProjectId,
    name: &str,
    values: &str,
    severity: Option<&str>,
) -> Result<NamedRuleSet, String> {
    let planned = (app.document_state).rule_set_created(id, name, values, severity);
    store(app, id, planned)
}

fn redefine_rule_set(
    app: &mut Signex,
    id: ProjectId,
    name: &str,
    values: &str,
    severity: Option<&str>,
) -> Result<NamedRuleSet, String> {
    let waits = app.rules_text_unapplied(id);
    let planned = (app.document_state).rule_set_redefined(id, name, values, severity, waits);
    store(app, id, planned)
}

fn apply_rule_set(
    app: &mut Signex,
    id: ProjectId,
    name: &str,
    scope: &str,
) -> Result<NamedRuleSet, String> {
    let waits = app.rules_text_unapplied(id);
    let planned = (app.document_state).rule_set_applied(id, name, scope, waits);
    store(app, id, planned)
}

fn unapply_rule_set(
    app: &mut Signex,
    id: ProjectId,
    name: &str,
    scope: &str,
) -> Result<NamedRuleSet, String> {
    let waits = app.rules_text_unapplied(id);
    let planned = (app.document_state).rule_set_unapplied(id, name, scope, waits);
    store(app, id, planned)
}

/// [`rule_sets::pair_use_notes`] in en-US.
pub(crate) fn pair_use_notes(name: &str, set: &NamedRuleSet, scope: &str) -> Vec<String> {
    (rule_sets::pair_use_notes(name, set, scope).iter())
        .map(RenderTranslatable::render_en_us)
        .collect()
}
