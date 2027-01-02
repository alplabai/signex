//! The DRC rules of a project (#2398) as the core plans them: a rule added,
//! set, removed or switched, and a cell of the class matrix. A plan holds
//! the project's DRC rules as the edit leaves them; they are stored through
//! the rules' one commit (`commit_drc_section`), one undo step on the
//! project's rule history, as the Rules tab's edits are. The constraint
//! sets are in `rule_sets.rs`, the presets in `rule_presets.rs`.

use serde_json::{Value, json};
use signex_drc::WrittenRuleEdit;
use signex_drc_dsl::table::matrix::{self, CellChange, CellKey, MatrixCell};
use signex_drc_dsl::table::{self, EditError, RuleDraft, RuleField, RuleKind};
use signex_i18n_ids::Translatable;
use signex_types::project::DrcRuleSet;

use super::{CommandCall, CommandPlan, PlanRefusal, named};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::queries::{flag, text};
use crate::app::state::{DocumentState, ProjectId};

/// One edit of a project's DRC rules, one step of its rule history.
#[derive(Debug)]
pub(crate) struct DrcRulesPlan {
    pub(crate) project: ProjectId,
    /// The rules after the edit; `None` when it would change nothing.
    pub(crate) drc: Option<DrcRuleSet>,
    /// What a preset sets besides the rules, in the same step.
    pub(crate) fab: FabLimits,
    pub(crate) answer: RulesAnswer,
}

/// The two limits of a fab preset the project stores beside its DRC rules,
/// in mm; `None` leaves the one it has.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FabLimits {
    pub(crate) router_tool_diameter: Option<f64>,
    pub(crate) min_slot: Option<f64>,
}

/// What a command that edited the rules answers.
#[derive(Debug)]
pub(crate) enum RulesAnswer {
    Planned(Value),
    /// The row of the rule named, read from the rules as stored.
    Row(String),
    /// `answer` and `notes`, the lines said about what it wrote.
    Noted {
        answer: Value,
        notes: Vec<Translatable>,
    },
}

/// Why an edit of the DRC rules is refused.
#[derive(Debug, PartialEq)]
pub(crate) enum RuleRefusal {
    /// English without a catalog id yet (#2644).
    Text(String),
    /// The rule text refused the edit.
    Edit(EditError),
    /// A preset that may be a rule profile, while the library was never read.
    /// The router has it read, so that asking again is answered.
    ProfilesNotRead,
}

impl From<String> for RuleRefusal {
    fn from(reason: String) -> Self {
        Self::Text(reason)
    }
}

impl From<EditError> for RuleRefusal {
    fn from(error: EditError) -> Self {
        Self::Edit(error)
    }
}

impl From<RuleRefusal> for PlanRefusal {
    fn from(refusal: RuleRefusal) -> Self {
        Self::Rules(refusal)
    }
}

impl From<EditError> for PlanRefusal {
    fn from(error: EditError) -> Self {
        Self::Rules(error.into())
    }
}

/// The name in a rule id: `user::<name>` or the name itself.
pub(crate) fn rule_name(rule: &str) -> &str {
    rule.strip_prefix(table::RULE_ID_PREFIX).unwrap_or(rule)
}

/// The severity entry edit that follows setting `field` of rule `rule` (a
/// name or `user::<name>`) to `value`, for the tab's cells and `rules_set`.
pub(crate) fn field_follow<'a>(
    rule: &'a str,
    field: RuleField,
    value: &'a str,
) -> Option<WrittenRuleEdit<'a>> {
    let name = rule_name(rule);
    match field {
        RuleField::Severity => Some(WrittenRuleEdit::SeveritySet(name)),
        RuleField::Name => Some(WrittenRuleEdit::Renamed {
            from: name,
            to: value.trim(),
        }),
        RuleField::Enabled => table::parse_bool(value.trim())
            .filter(|on| *on)
            .map(|_| WrittenRuleEdit::SwitchedOn(name)),
        _ => None,
    }
}

/// Make `text` the rule text of `drc`, the severity entries following
/// `follows`.
pub(crate) fn set_rule_text(drc: &mut DrcRuleSet, text: String, follows: &[WrittenRuleEdit<'_>]) {
    drc.dsl = (!text.trim().is_empty()).then_some(text);
    for edit in follows {
        signex_drc::follow_written_rule_edit(drc, *edit);
    }
}

/// `drc` after [`set_rule_text`].
fn with_text(drc: &DrcRuleSet, text: String, follows: &[WrittenRuleEdit<'_>]) -> DrcRuleSet {
    let mut after = drc.clone();
    set_rule_text(&mut after, text, follows);
    after
}

fn src(drc: &DrcRuleSet) -> &str {
    drc.dsl.as_deref().unwrap_or_default()
}

fn planned(project: ProjectId, drc: DrcRuleSet, answer: RulesAnswer) -> CommandPlan {
    CommandPlan::DrcRules(DrcRulesPlan {
        project,
        drc: Some(drc),
        fab: FabLimits::default(),
        answer,
    })
}

/// One written cell of the class matrix as the answers give it.
pub(crate) fn cell_json(cell: &MatrixCell) -> Value {
    json!({
        "class_a": cell.key.a,
        "class_b": cell.key.b,
        "object_pair": cell.key.pair.as_ref().map(|[x, y]| format!("{x}-{y}")),
        "layer": cell.key.layer,
        "value": cell.value,
        "rule": cell.rule,
        "enabled": cell.enabled,
    })
}

/// The cell `rules_matrix_set` names: `class_a`, `class_b`, and an
/// optional `object_pair` and `layer`.
fn named_cell(operands: &OperandValues) -> Result<CellKey, RuleRefusal> {
    let (Some(a), Some(b)) = (text(operands, "class_a"), text(operands, "class_b")) else {
        return Err("needs the operands `class_a` and `class_b`"
            .to_string()
            .into());
    };
    let key = CellKey::new(a.trim(), b.trim())
        .with_pair(text(operands, "object_pair").unwrap_or_default())?;
    Ok(key.with_layer(text(operands, "layer").unwrap_or_default()))
}

impl DocumentState {
    /// `id`'s DRC rules: the project's, else this machine's (what Run DRC
    /// reads while the project stores none).
    pub(crate) fn drc_rules_of(&self, id: ProjectId) -> Option<&DrcRuleSet> {
        let project = self.project_by_id(id)?;
        Some(match &project.data.rules {
            Some(rules) => &rules.drc,
            None => &self.machine_rules.drc,
        })
    }

    /// [`Self::drc_rules_of`], or the refusal once the project is closed.
    pub(super) fn open_drc_rules(&self, id: ProjectId) -> Result<&DrcRuleSet, String> {
        self.drc_rules_of(id)
            .ok_or_else(|| "the project is no longer open".to_string())
    }

    /// The project a `rules_*` command names with `document`: the project
    /// itself, or any document of it.
    pub(super) fn rules_project(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<ProjectId, String> {
        if operands.get("document").is_none() {
            return Err("needs the operand `document`: the project or one of its documents".into());
        }
        self.project_of_entry(named(call)?)
            .map(|project| project.id)
            .map_err(|why| why.english())
    }

    /// `rules_add document= kind= values= [scope=] [layer=] [pair=]
    /// [severity=] [name=]`.
    pub(super) fn plan_rules_add(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = self.rules_project(call, operands)?;
        let drc = self.open_drc_rules(project)?;
        let Some(kind) = text(operands, "kind").and_then(RuleKind::from_keyword) else {
            let kinds: Vec<&str> = RuleKind::ALL.iter().map(|k| k.keyword()).collect();
            return Err(format!("`kind` is one of {}", kinds.join(", ")).into());
        };
        let mut draft = RuleDraft::new(kind, text(operands, "name").unwrap_or_default());
        let fields = [
            (RuleField::Scope, "scope"),
            (RuleField::Layer, "layer"),
            (RuleField::Pair, "pair"),
            (RuleField::Severity, "severity"),
        ];
        for (field, name) in fields {
            if let Some(value) = text(operands, name) {
                draft.set(field, value)?;
            }
        }
        draft.set_values(text(operands, "values").unwrap_or_default())?;
        let (edited, name) = table::add_rule(src(drc), &draft)?;
        // A stale entry for the name must not speak for the new rule.
        let after = with_text(drc, edited, &[WrittenRuleEdit::Dropped(&name)]);
        let answer = json!({ "id": format!("{}{name}", table::RULE_ID_PREFIX), "name": name });
        Ok(planned(project, after, RulesAnswer::Planned(answer)))
    }

    /// `rules_set document= id= field= [value=]`; no `value` clears the
    /// field.
    pub(super) fn plan_rules_set(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = self.rules_project(call, operands)?;
        let drc = self.open_drc_rules(project)?;
        let rule = text(operands, "id").ok_or_else(|| "needs the operand `id`".to_string())?;
        let Some(field) = text(operands, "field").and_then(RuleField::from_id) else {
            let known: Vec<&str> = RuleField::ALL.iter().map(|f| f.id()).collect();
            return Err(format!("`field` is one of {}", known.join(", ")).into());
        };
        let value = text(operands, "value").unwrap_or_default();
        let edited = table::set_field(src(drc), rule, field, value)?;
        let after = with_text(drc, edited, field_follow(rule, field, value).as_slice());
        let name = match field {
            RuleField::Name => value.trim(),
            _ => rule_name(rule),
        };
        Ok(planned(project, after, RulesAnswer::Row(name.to_string())))
    }

    /// `rules_remove document= id=`.
    pub(super) fn plan_rules_remove(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = self.rules_project(call, operands)?;
        let drc = self.open_drc_rules(project)?;
        let rule = text(operands, "id").ok_or_else(|| "needs the operand `id`".to_string())?;
        let edited = table::remove_rule(src(drc), rule)?;
        let after = with_text(drc, edited, &[WrittenRuleEdit::Dropped(rule_name(rule))]);
        let answer = RulesAnswer::Planned(json!({ "removed": rule }));
        Ok(planned(project, after, answer))
    }

    /// `rules_enable document= id= on=`.
    pub(super) fn plan_rules_enable(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = self.rules_project(call, operands)?;
        let drc = self.open_drc_rules(project)?;
        let (Some(rule), Some(on)) = (text(operands, "id"), flag(operands, "on")) else {
            return Err("needs the operands `id` and `on`".to_string().into());
        };
        let edited = table::enable_rule(src(drc), rule, on)?;
        // Switched on, an `off` severity entry would keep it off.
        let follow = on.then(|| WrittenRuleEdit::SwitchedOn(rule_name(rule)));
        let after = with_text(drc, edited, follow.as_slice());
        let answer = RulesAnswer::Planned(json!({ "id": rule, "enabled": on }));
        Ok(planned(project, after, answer))
    }

    /// The cell at `key` of `id`'s class matrix set to `value` (empty clears
    /// it): the rules after it, `None` when it changes nothing, and what it
    /// did. Both classes must be the project's.
    pub(crate) fn matrix_cell_set(
        &self,
        id: ProjectId,
        key: &CellKey,
        value: &str,
    ) -> Result<(Option<DrcRuleSet>, CellChange), RuleRefusal> {
        let classes = self
            .project_by_id(id)
            .map_or(&[][..], |p| p.data.net_classes.as_slice());
        for class in [&key.a, &key.b] {
            if !classes.iter().any(|c| &c.name == class) {
                return Err(format!("the project has no net class '{class}'").into());
            }
        }
        let drc = self.open_drc_rules(id)?;
        let (text, change) = matrix::set_cell(src(drc), key, value)?;
        // A stale severity entry must not speak for a new or removed rule.
        let after = match &change {
            CellChange::Added(name) | CellChange::Removed(name) => {
                Some(with_text(drc, text, &[WrittenRuleEdit::Dropped(name)]))
            }
            CellChange::Changed(_) => Some(with_text(drc, text, &[])),
            CellChange::Unchanged => None,
        };
        Ok((after, change))
    }

    /// `rules_matrix_set document= class_a= class_b= [object_pair=]
    /// [layer=] [value=]`; no `value` clears the cell back to its fallback.
    pub(super) fn plan_rules_matrix_set(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = self.rules_project(call, operands)?;
        let key = named_cell(operands)?;
        let value = text(operands, "value").unwrap_or_default();
        let (drc, change) = self.matrix_cell_set(project, &key, value)?;
        let held = match &drc {
            Some(after) => after,
            None => self.open_drc_rules(project)?,
        };
        let cell = matrix::cells(&table::table(src(held)))
            .into_iter()
            .find(|c| key.same_as(&c.key))
            .map(|c| cell_json(&c));
        let answer = json!({
            "change": change.as_str(),
            "rule": change.rule(),
            "cell": cell,
        });
        Ok(CommandPlan::DrcRules(DrcRulesPlan {
            project,
            drc,
            fab: FabLimits::default(),
            answer: RulesAnswer::Planned(answer),
        }))
    }
}
