//! The layout rule edits (#3666): `set_net_drawing_policy`,
//! `set_sheet_rule`, `add_sheet_keepout`, `remove_sheet_keepout` and
//! `resize_sheet_keepout`. Each
//! is one step of the project's rule history (the Rules tab's and the ERC
//! dialog's), stored as a Rules tab edit stores one: a project that stores
//! no rules has this machine's stored first, in the same step.

use serde_json::json;
use signex_i18n::{Translatable, ids};
use signex_types::project::{
    Keepout, LayoutEditProblem, LayoutRules, NetPolicy, PolicyTarget, SheetRuleScope, UnknownJson,
};

use super::names::KnownNames;
use super::{
    Ran, declined, dry_run, edit_answer, named_project, policies_json, refused_why,
    sheet_rules_json, text,
};
use crate::app::Signex;
use crate::app::command::{CommandArgs, OperandError};
use crate::app::state::ProjectId;
use crate::app::state::commands::modules::problem;

/// `applies` read as a sheet rule scope, or the refusal.
fn applies(args: &CommandArgs) -> Result<SheetRuleScope, Ran> {
    let typed = text(args, "applies");
    SheetRuleScope::parse(typed).ok_or_else(|| {
        declined(Translatable::new(ids::LAYOUT_EDIT_BAD_APPLIES).arg("value", typed.to_string()))
    })
}

/// The number operand `name` in mm, or the refusal; a comma has its own
/// (#2182).
fn number(args: &CommandArgs, name: &'static str) -> Result<f64, Ran> {
    let typed = text(args, name);
    if let Some(refused) = OperandError::comma_decimal(name, typed) {
        return Err(declined(refused.reason()));
    }
    typed.parse::<f64>().map_err(|_| {
        declined(
            Translatable::new(ids::LAYOUT_EDIT_BAD_NUMBER)
                .arg("operand", name)
                .arg("value", typed.to_string()),
        )
    })
}

/// Apply `edit` to the project's layout rules: one step of its rule
/// history unless `dry_run` or nothing changed. Answers whether it changed
/// and the rules as the edit leaves them. The GUI surfaces edit through it
/// too (`ui_edits`).
pub(super) fn commit_layout_rules(
    app: &mut Signex,
    id: ProjectId,
    dry_run: bool,
    edit: impl FnOnce(&mut LayoutRules) -> Result<(), LayoutEditProblem>,
) -> Result<(bool, LayoutRules), Ran> {
    let before = app
        .rules_writable(id)
        .map_err(refused_why)?
        .data
        .rules
        .clone();
    let stored = before.as_ref().and_then(|rules| rules.layout.clone());
    let mut layout = stored.clone().unwrap_or_default();
    edit(&mut layout).map_err(|why| declined(problem(why)))?;
    layout.check().map_err(|why| refused_why(why.to_string()))?;
    let after = (!layout.is_empty()).then(|| layout.clone());
    let changed = after != stored.filter(|rules| !rules.is_empty());
    if changed && !dry_run {
        let mut rules = before.unwrap_or_else(|| app.seeded_project_rules());
        rules.layout = after;
        app.replace_rules_of(id, Some(rules), true)
            .map_err(refused_why)?;
    }
    Ok((changed, layout))
}

/// `set_net_drawing_policy {document, target, policy, dry_run?}`.
pub(crate) fn set_net_drawing_policy(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = match named_project(app, args) {
        Ok(id) => id,
        Err(ran) => return ran,
    };
    let typed = text(args, "target");
    let Some(target) = PolicyTarget::parse(typed) else {
        let reason = Translatable::new(ids::LAYOUT_EDIT_BAD_TARGET).arg("value", typed.to_string());
        return declined(reason);
    };
    let typed = text(args, "policy");
    let Some(policy) = NetPolicy::from_word(typed) else {
        let reason = Translatable::new(ids::LAYOUT_EDIT_BAD_POLICY).arg("value", typed.to_string());
        return declined(reason);
    };
    let not_found = target_not_found(app, id, &target, policy);
    let dry_run = dry_run(args);
    match commit_layout_rules(app, id, dry_run, |rules| {
        rules.set_net_policy(&target, policy);
        Ok(())
    }) {
        Ok((changed, rules)) => edit_answer(
            changed,
            dry_run,
            json!({
                "net_policies": policies_json(&rules),
                "not_found_in_open_sheets": not_found,
            }),
        ),
        Err(ran) => ran,
    }
}

/// The net or class `target` names when the app holds no such name (the
/// open sheets, the project's classes, its last net index). It is set all
/// the same; taking out a row with `none` notes nothing.
fn target_not_found(
    app: &Signex,
    id: ProjectId,
    target: &PolicyTarget,
    policy: NetPolicy,
) -> Vec<String> {
    let has_row = app
        .document_state
        .project_by_id(id)
        .and_then(|project| project.data.rules.as_ref())
        .and_then(|rules| rules.layout.as_ref())
        .is_some_and(|layout| layout.has_policy_row(target));
    if policy == NetPolicy::None && has_row {
        return Vec::new();
    }
    let known = app.layout_known_names(id);
    match target {
        PolicyTarget::Default => Vec::new(),
        PolicyTarget::Class(name) => KnownNames::missing(&known.classes, [name]),
        PolicyTarget::Net(name) => KnownNames::missing(&known.nets, [name]),
    }
}

/// `set_sheet_rule {document, applies, min_spacing, dry_run?}`;
/// `min_spacing=none` clears it.
pub(crate) fn set_sheet_rule(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = match named_project(app, args) {
        Ok(id) => id,
        Err(ran) => return ran,
    };
    let scope = match applies(args) {
        Ok(scope) => scope,
        Err(ran) => return ran,
    };
    let spacing = match text(args, "min_spacing") {
        "none" => None,
        _ => match number(args, "min_spacing") {
            Ok(mm) => Some(mm),
            Err(ran) => return ran,
        },
    };
    sheet_edit(app, id, args, |rules| {
        rules.set_min_spacing(&scope, spacing)
    })
}

/// `add_sheet_keepout {document, applies, name, x, y, w, h, dry_run?}`.
pub(crate) fn add_sheet_keepout(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = match named_project(app, args) {
        Ok(id) => id,
        Err(ran) => return ran,
    };
    let scope = match applies(args) {
        Ok(scope) => scope,
        Err(ran) => return ran,
    };
    let [x, y, w, h] = match keepout_place(args) {
        Ok(place) => place,
        Err(ran) => return ran,
    };
    let keepout = Keepout {
        name: text(args, "name").to_string(),
        x,
        y,
        w,
        h,
        unknown: UnknownJson::default(),
    };
    sheet_edit(app, id, args, |rules| rules.add_keepout(&scope, keepout))
}

/// `remove_sheet_keepout {document, applies, name, dry_run?}`.
pub(crate) fn remove_sheet_keepout(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = match named_project(app, args) {
        Ok(id) => id,
        Err(ran) => return ran,
    };
    let scope = match applies(args) {
        Ok(scope) => scope,
        Err(ran) => return ran,
    };
    let name = text(args, "name");
    sheet_edit(app, id, args, |rules| rules.remove_keepout(&scope, name))
}

/// `resize_sheet_keepout {document, applies, name, x, y, w, h, dry_run?}`:
/// the keepout placed anew in its rule, the edit a keepout grip drop on the
/// canvas makes (`LayoutRules::set_keepout_place`), its name and its place
/// in the rule kept.
pub(crate) fn resize_sheet_keepout(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = match named_project(app, args) {
        Ok(id) => id,
        Err(ran) => return ran,
    };
    let scope = match applies(args) {
        Ok(scope) => scope,
        Err(ran) => return ran,
    };
    let place = match keepout_place(args) {
        Ok(place) => place,
        Err(ran) => return ran,
    };
    let name = text(args, "name");
    sheet_edit(app, id, args, |rules| {
        rules.set_keepout_place(&scope, name, place)
    })
}

/// The `x`, `y`, `w`, `h` operands in mm, or the refusal of the first bad
/// one.
fn keepout_place(args: &CommandArgs) -> Result<[f64; 4], Ran> {
    let mut place = [0.0; 4];
    for (value, name) in place.iter_mut().zip(["x", "y", "w", "h"]) {
        *value = number(args, name)?;
    }
    Ok(place)
}

/// Run a sheet rule edit and answer with the sheet rules it leaves.
fn sheet_edit(
    app: &mut Signex,
    id: ProjectId,
    args: &CommandArgs,
    edit: impl FnOnce(&mut LayoutRules) -> Result<(), LayoutEditProblem>,
) -> Ran {
    let dry_run = dry_run(args);
    match commit_layout_rules(app, id, dry_run, edit) {
        Ok((changed, rules)) => edit_answer(
            changed,
            dry_run,
            json!({ "sheet": sheet_rules_json(&rules) }),
        ),
        Err(ran) => ran,
    }
}
