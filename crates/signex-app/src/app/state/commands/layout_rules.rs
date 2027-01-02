//! The layout rule edits of a project (#3666) as the core plans them:
//! `set_net_drawing_policy`, `set_sheet_rule`, `add_sheet_keepout`,
//! `remove_sheet_keepout` and `resize_sheet_keepout`. Each is one step of the
//! project's rule history (the Rules tab's and the ERC dialog's), stored as a
//! Rules tab edit stores one: a project that stores no rules has this
//! machine's stored first, in the same step. The ERC dialog's Layout page and
//! the canvas grips edit on the same [`DocumentState::plan_layout_rules`].

use serde_json::{Value, json};
use signex_i18n_ids::{MessageId, Translatable, ids};
use signex_types::measure::is_comma_decimal;
use signex_types::project::{
    Keepout, LayoutEditProblem, LayoutRules, NetPolicy, PolicyTarget, ProjectRules, SheetRule,
    SheetRuleScope, UnknownJson,
};

use super::known_names::not_found;
use super::modules::{edit_answer, is_dry_run, named_project, problem, refused_why, typed};
use super::{CommandCall, CommandPlan, LayoutRulesPlan, PlanRefusal};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::queries::project_reads::policies_json;
use crate::app::state::{DocumentState, LoadedProject, ProjectId};

/// A layout rule edit worked out: whether it changes the rules, and the
/// layout rules as it leaves them.
pub(crate) struct LayoutRulesEdit {
    pub(crate) changed: bool,
    pub(crate) layout: LayoutRules,
    /// The project's whole rule set to store; `None` on a dry run and when
    /// nothing would change.
    pub(crate) store: Option<ProjectRules>,
}

impl DocumentState {
    /// The project `id` when its stored rules can take a write, else why not.
    /// A caller with a second step to land asks first, so it can refuse with
    /// nothing applied.
    pub(crate) fn rules_writable(&self, id: ProjectId) -> Result<&LoadedProject, String> {
        let project = self
            .project_by_id(id)
            .ok_or_else(|| "the project is no longer open".to_string())?;
        if project.data.has_unreadable_rules() {
            return Err(
                "this project holds a rule set from a newer Signex, which storing \
                 rules would replace"
                    .to_string(),
            );
        }
        Ok(project)
    }

    /// The rule set "Store ERC rules in this project" would write: this
    /// machine's preferences and `User Default` DRC section, with the shipped
    /// profile named as provenance only when that rule set (ERC and DRC) is
    /// exactly that profile.
    pub(crate) fn seeded_project_rules(&self) -> ProjectRules {
        use signex_erc::project_rules::{profile, seed_from_overrides};
        let machine = &self.machine_rules;
        let erc = seed_from_overrides(&machine.severity, &machine.pin_matrix);
        let shipped = profile::builtin_profile();
        let seeded = signex_types::project::rule_set_sha256(&erc, &machine.drc);
        let named = (seeded == shipped.content_sha256())
            .then(|| profile::profile_ref(&shipped, profile::SOURCE_BUILTIN));
        // The machine's DRC rules travel too: storing rules switches DRC to
        // the project layer, which must hold what DRC used until now.
        ProjectRules {
            erc,
            profile: named,
            drc: machine.drc.clone(),
            ..ProjectRules::default()
        }
    }

    /// Work `edit` out on the layout rules of the project `id`; nothing
    /// changes yet.
    pub(crate) fn plan_layout_rules(
        &self,
        id: ProjectId,
        dry_run: bool,
        edit: impl FnOnce(&mut LayoutRules) -> Result<(), LayoutEditProblem>,
    ) -> Result<LayoutRulesEdit, Translatable> {
        let before = &self.rules_writable(id).map_err(refused_why)?.data.rules;
        let stored = before.as_ref().and_then(|rules| rules.layout.clone());
        let mut layout = stored.clone().unwrap_or_default();
        edit(&mut layout).map_err(problem)?;
        layout.check().map_err(|why| refused_why(why.to_string()))?;
        let after = (!layout.is_empty()).then(|| layout.clone());
        let changed = after != stored.filter(|rules| !rules.is_empty());
        let store = (changed && !dry_run).then(|| ProjectRules {
            layout: after,
            ..before
                .clone()
                .unwrap_or_else(|| self.seeded_project_rules())
        });
        Ok(LayoutRulesEdit {
            changed,
            layout,
            store,
        })
    }

    /// `set_net_drawing_policy document= target= policy= [dry_run=]`. A net or
    /// a class that is not found is set all the same, and the answer notes it.
    pub(super) fn plan_set_net_drawing_policy(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = named_project(self, call)?;
        let bad = |id: MessageId, typed: &str| {
            PlanRefusal::Named(Translatable::new(id).arg("value", typed.to_string()))
        };
        let target = typed(operands, "target");
        let target =
            PolicyTarget::parse(target).ok_or_else(|| bad(ids::LAYOUT_EDIT_BAD_TARGET, target))?;
        let policy = typed(operands, "policy");
        let policy =
            NetPolicy::from_word(policy).ok_or_else(|| bad(ids::LAYOUT_EDIT_BAD_POLICY, policy))?;
        let missing = self.policy_target_not_found(project, call, &target, policy);
        let set = |rules: &mut LayoutRules| {
            rules.set_net_policy(&target, policy);
            Ok(())
        };
        self.plan_rules_edit(project, operands, set, |rules| {
            json!({
                "net_policies": policies_json(rules),
                "not_found_in_open_sheets": missing,
            })
        })
    }

    /// The net or class `target` names when it is in no open sheet, class of
    /// the project or last net index. Taking out a row with `none` notes
    /// nothing.
    fn policy_target_not_found(
        &self,
        project: ProjectId,
        call: &CommandCall,
        target: &PolicyTarget,
        policy: NetPolicy,
    ) -> Vec<String> {
        let has_row = (self.project_by_id(project))
            .and_then(|project| project.data.rules.as_ref())
            .and_then(|rules| rules.layout.as_ref())
            .is_some_and(|layout| layout.has_policy_row(target));
        if policy == NetPolicy::None && has_row {
            return Vec::new();
        }
        let open = self.open_names(project);
        match target {
            PolicyTarget::Default => Vec::new(),
            PolicyTarget::Class(name) => not_found([name], &[&open.classes]),
            PolicyTarget::Net(name) => not_found([name], &[&open.nets, &call.indexed_names.nets]),
        }
    }

    /// `set_sheet_rule document= applies= min_spacing= [dry_run=]`;
    /// `min_spacing=none` clears it.
    pub(super) fn plan_set_sheet_rule(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = named_project(self, call)?;
        let scope = applies(operands)?;
        let spacing = match typed(operands, "min_spacing") {
            "none" => None,
            _ => Some(number(operands, "min_spacing")?),
        };
        self.plan_sheet_edit(project, operands, |rules| {
            rules.set_min_spacing(&scope, spacing)
        })
    }

    /// `add_sheet_keepout document= applies= name= x= y= w= h= [dry_run=]`.
    pub(super) fn plan_add_sheet_keepout(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = named_project(self, call)?;
        let scope = applies(operands)?;
        let [x, y, w, h] = keepout_place(operands)?;
        let keepout = Keepout {
            name: typed(operands, "name").to_string(),
            x,
            y,
            w,
            h,
            unknown: UnknownJson::default(),
        };
        self.plan_sheet_edit(project, operands, |rules| {
            rules.add_keepout(&scope, keepout)
        })
    }

    /// `remove_sheet_keepout document= applies= name= [dry_run=]`.
    pub(super) fn plan_remove_sheet_keepout(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = named_project(self, call)?;
        let scope = applies(operands)?;
        let name = typed(operands, "name");
        self.plan_sheet_edit(project, operands, |rules| {
            rules.remove_keepout(&scope, name)
        })
    }

    /// `resize_sheet_keepout document= applies= name= x= y= w= h= [dry_run=]`:
    /// the keepout placed anew in its rule, the edit a keepout grip drop on
    /// the canvas makes (`LayoutRules::set_keepout_place`), its name and its
    /// place in the rule kept.
    pub(super) fn plan_resize_sheet_keepout(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = named_project(self, call)?;
        let scope = applies(operands)?;
        let place = keepout_place(operands)?;
        let name = typed(operands, "name");
        self.plan_sheet_edit(project, operands, |rules| {
            rules.set_keepout_place(&scope, name, place)
        })
    }

    /// The plan of a sheet rule edit; it answers the sheet rules it leaves.
    fn plan_sheet_edit(
        &self,
        project: ProjectId,
        operands: &OperandValues,
        edit: impl FnOnce(&mut LayoutRules) -> Result<(), LayoutEditProblem>,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_rules_edit(
            project,
            operands,
            edit,
            |rules| json!({ "sheet": sheet_rules_json(rules) }),
        )
    }

    /// The plan of `edit`; it answers `fields` of the rules it leaves.
    fn plan_rules_edit(
        &self,
        project: ProjectId,
        operands: &OperandValues,
        edit: impl FnOnce(&mut LayoutRules) -> Result<(), LayoutEditProblem>,
        fields: impl FnOnce(&LayoutRules) -> Value,
    ) -> Result<CommandPlan, PlanRefusal> {
        let dry_run = is_dry_run(operands);
        let done = self
            .plan_layout_rules(project, dry_run, edit)
            .map_err(PlanRefusal::Named)?;
        let fields = fields(&done.layout);
        Ok(CommandPlan::LayoutRules(LayoutRulesPlan {
            project,
            rules: done.store.map(Box::new),
            answer: edit_answer(done.changed, dry_run, fields),
        }))
    }
}

pub(crate) fn sheet_rules_json(rules: &LayoutRules) -> Value {
    Value::Array(rules.sheet.iter().map(sheet_rule_json).collect())
}

fn sheet_rule_json(rule: &SheetRule) -> Value {
    let keepouts: Vec<Value> = rule
        .keepouts
        .iter()
        .map(|k| json!({ "name": k.name, "x": k.x, "y": k.y, "w": k.w, "h": k.h }))
        .collect();
    json!({
        "applies": rule.applies.operand_text(),
        "min_spacing_mm": rule.min_spacing_mm,
        "keepouts": keepouts,
    })
}

/// `applies` read as a sheet rule scope, or the refusal.
fn applies(operands: &OperandValues) -> Result<SheetRuleScope, PlanRefusal> {
    let typed = typed(operands, "applies");
    SheetRuleScope::parse(typed).ok_or_else(|| {
        PlanRefusal::Named(
            Translatable::new(ids::LAYOUT_EDIT_BAD_APPLIES).arg("value", typed.to_string()),
        )
    })
}

/// The number operand `name` in mm, or the refusal; a comma has its own
/// (#2182).
fn number(operands: &OperandValues, name: &'static str) -> Result<f64, PlanRefusal> {
    let typed = typed(operands, name);
    if is_comma_decimal(typed) {
        let reason = Translatable::new(ids::COMMAND_OPERAND_COMMA_DECIMAL)
            .arg("operand", name)
            .arg("got", typed.to_string());
        return Err(PlanRefusal::Named(reason));
    }
    typed.parse::<f64>().map_err(|_| {
        PlanRefusal::Named(
            Translatable::new(ids::LAYOUT_EDIT_BAD_NUMBER)
                .arg("operand", name)
                .arg("value", typed.to_string()),
        )
    })
}

/// The `x`, `y`, `w`, `h` operands in mm, or the refusal of the first bad
/// one.
fn keepout_place(operands: &OperandValues) -> Result<[f64; 4], PlanRefusal> {
    let mut place = [0.0; 4];
    for (value, name) in place.iter_mut().zip(["x", "y", "w", "h"]) {
        *value = number(operands, name)?;
    }
    Ok(place)
}
