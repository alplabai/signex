//! The schematic layout commands (#3666): the project's layout rules (net
//! drawing policies, sheet rules and their keepouts, `rules.layout`) and its
//! modules (`layout`), read and edited from the command line or an agent.
//! The project is named by `document` (the `.snxprj` or any of its
//! documents). A rule edit is one step of the project's rule history, as a
//! Rules tab edit; a module edit one step of its General history. Each marks
//! the `.snxprj` dirty and writes nothing until Save; `dry_run=true` answers
//! the same change and makes none. Nets, classes and parts are looked up in
//! memory only and never refused for not being found (`names`). Shapes:
//! `docs/CLI.md`, "Schematic layout rules and modules".

mod modules;
mod names;
mod rules;
mod ui_edits;

use iced::Task;
use serde_json::{Value, json};
use signex_i18n::{Translatable, ids};
use signex_types::project::{LayoutEditProblem, LayoutRules, Module, ProjectData, SheetRule};

use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

pub(crate) use modules::{
    add_module_members, create_module, delete_module, remove_module_members, rename_module,
    set_module_core,
};
pub(crate) use rules::{
    add_sheet_keepout, remove_sheet_keepout, resize_sheet_keepout, set_net_drawing_policy,
    set_sheet_rule,
};

type Ran = (CommandOutcome, Task<Message>);

fn declined(reason: Translatable) -> Ran {
    (CommandOutcome::Disabled { reason }, Task::none())
}

/// A refusal whose reason comes in words from the path it stands in front of
/// (naming the project, a held file, a rule set from a newer build).
fn refused_why(why: impl Into<String>) -> Ran {
    declined(Translatable::new(ids::LAYOUT_EDIT_REFUSED).arg("why", why.into()))
}

/// The catalog refusal of an edit the layout block refused.
fn problem(problem: LayoutEditProblem) -> Ran {
    use LayoutEditProblem as P;
    let reason = match problem {
        P::NotFinite { operand, value } => Translatable::new(ids::LAYOUT_EDIT_NOT_FINITE)
            .arg("operand", operand)
            .arg("value", value.to_string()),
        P::NotPositive { operand, value } => Translatable::new(ids::LAYOUT_EDIT_NOT_POSITIVE)
            .arg("operand", operand)
            .arg("value", value.to_string()),
        P::KeepoutWithoutName => Translatable::new(ids::LAYOUT_EDIT_KEEPOUT_NO_NAME),
        P::DuplicateKeepout { scope, name } => Translatable::new(ids::LAYOUT_EDIT_KEEPOUT_TAKEN)
            .arg("applies", scope)
            .arg("name", name),
        P::MissingKeepout { scope, name } => Translatable::new(ids::LAYOUT_EDIT_KEEPOUT_MISSING)
            .arg("applies", scope)
            .arg("name", name),
        P::UnknownModule { id } => Translatable::new(ids::LAYOUT_EDIT_UNKNOWN_MODULE).arg("id", id),
        P::CoreNotMember { id, core } => Translatable::new(ids::LAYOUT_EDIT_CORE_NOT_MEMBER)
            .arg("core", core)
            .arg("id", id),
        P::NotMember { id, part } => Translatable::new(ids::LAYOUT_EDIT_NOT_MEMBER)
            .arg("part", part)
            .arg("id", id),
        P::NoTitle => Translatable::new(ids::LAYOUT_EDIT_NO_TITLE),
        P::NoMembers => Translatable::new(ids::LAYOUT_EDIT_NO_MEMBERS),
    };
    declined(reason)
}

fn text<'a>(args: &'a CommandArgs, name: &str) -> &'a str {
    match args.operand(name) {
        Some(OperandValue::Text(text)) => text.trim(),
        _ => "",
    }
}

fn dry_run(args: &CommandArgs) -> bool {
    matches!(args.operand("dry_run"), Some(OperandValue::Bool(true)))
}

/// The project `document` names, or the refusal.
fn named_project(app: &mut Signex, args: &CommandArgs) -> Result<ProjectId, Ran> {
    app.rules_project_named(args).map_err(refused_why)
}

/// What an edit answers: whether it changed the project (or would, on a dry
/// run) and `fields`, the block as the edit leaves it.
fn edit_answer(changed: bool, dry_run: bool, fields: Value) -> Ran {
    let mut answer = json!({ "changed": changed, "dry_run": dry_run });
    if let (Value::Object(map), Value::Object(fields)) = (&mut answer, fields) {
        map.extend(fields);
    }
    (CommandOutcome::Answered(answer), Task::none())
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

fn policies_json(rules: &LayoutRules) -> Value {
    let policies = &rules.net_policies;
    json!({
        "default": policies.default,
        "classes": policies.classes,
        "nets": policies.nets,
    })
}

fn sheet_rules_json(rules: &LayoutRules) -> Value {
    Value::Array(rules.sheet.iter().map(sheet_rule_json).collect())
}

fn module_json(module: &Module) -> Value {
    json!({
        "id": module.id,
        "title": module.title,
        "core": module.core,
        "members": module.members,
    })
}

fn modules_json(modules: &[Module]) -> Value {
    Value::Array(modules.iter().map(module_json).collect())
}

/// The project's layout rules and modules as stored, and which of the two
/// could not be read (kept as written, not applied).
fn layout_answer(data: &ProjectData) -> Value {
    let rules = data
        .rules
        .as_ref()
        .and_then(|rules| rules.layout.clone())
        .unwrap_or_default();
    let modules = data.layout.as_ref().map(|l| l.modules.as_slice());
    json!({
        "net_policies": policies_json(&rules),
        "sheet": sheet_rules_json(&rules),
        "modules": modules_json(modules.unwrap_or_default()),
        "unreadable": {
            "rules": data.has_unreadable_rules(),
            "modules": data.has_unreadable_layout(),
        },
    })
}

impl Signex {
    /// `get_schematic_layout_rules` and `list_modules`, `document` naming
    /// the project; the refusal is a catalog message.
    pub(crate) fn schematic_layout_query(
        &mut self,
        id: &str,
        args: &CommandArgs,
    ) -> Result<Value, Translatable> {
        schematic_layout_query(self, id, args)
    }
}

fn schematic_layout_query(
    app: &mut Signex,
    id: &str,
    args: &CommandArgs,
) -> Result<Value, Translatable> {
    let read_refused = |why: String| Translatable::new(ids::LAYOUT_READ_REFUSED).arg("why", why);
    let project = app.rules_project_named(args).map_err(read_refused)?;
    let data = &app
        .document_state
        .project_by_id(project)
        .ok_or_else(|| read_refused("the project is no longer open".to_string()))?
        .data;
    if id != "list_modules" {
        return Ok(layout_answer(data));
    }
    let modules = data.layout.as_ref().map(|l| l.modules.as_slice());
    Ok(json!({
        "modules": modules_json(modules.unwrap_or_default()),
        "unreadable": data.has_unreadable_layout(),
    }))
}
