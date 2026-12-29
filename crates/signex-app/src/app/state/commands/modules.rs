//! The module edits of a project (#3666) as the core plans them, and
//! `delete_module document= id= [dry_run=]`. The other module commands still
//! run in the shell (`project_tab/layout/modules.rs`), as the Modules panel
//! and the canvas menus do, on the same [`DocumentState::plan_modules`].

use serde_json::{Value, json};
use signex_engine::ProjectModulesCommand;
use signex_i18n_ids::{Translatable, ids};
use signex_types::project::{LayoutEditProblem, Module, MovedPart, ProjectLayout};

use super::{
    CommandCall, CommandPlan, PlanRefusal, ProjectAnswer, ProjectEdit, ProjectPlan, named,
};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::{DocumentState, ProjectId};

/// What a module edit answers besides the modules: the module it made or
/// edited (or deleted) and the parts it moved.
pub(crate) struct Edited {
    pub(crate) module: Option<String>,
    pub(crate) moved: Vec<MovedPart>,
}

impl Edited {
    pub(crate) fn module(id: &str) -> Self {
        Self {
            module: Some(id.to_string()),
            moved: Vec::new(),
        }
    }
}

/// A module edit worked out: whether it changes the modules, the modules
/// before and after, and what it edits.
pub(crate) struct ModulesEdit {
    pub(crate) changed: bool,
    before: ProjectLayout,
    after: ProjectLayout,
    pub(crate) edited: Edited,
}

impl ModulesEdit {
    /// The command that makes the edit; `None` on a dry run and when nothing
    /// would change.
    pub(crate) fn command(&self, dry_run: bool) -> Option<ProjectModulesCommand> {
        (self.changed && !dry_run).then(|| ProjectModulesCommand {
            layout: self.after.clone(),
        })
    }

    /// What a command that made the edit answers. `not_found` is the note of
    /// an edit that names parts, `None` otherwise.
    pub(crate) fn answer(&self, dry_run: bool, not_found: Option<Vec<String>>) -> Value {
        // A deleted module is answered as it was.
        let module = self.edited.module.as_deref().and_then(|module| {
            let module = (self.after.module(module)).or_else(|| self.before.module(module));
            module.map(module_json)
        });
        let mut fields = json!({
            "module": module.unwrap_or(Value::Null),
            "moved": self.edited.moved,
            "modules": modules_json(&self.after.modules),
        });
        if let (Some(not_found), Value::Object(map)) = (not_found, &mut fields) {
            map.insert("not_found_in_open_sheets".into(), json!(not_found));
        }
        edit_answer(self.changed, dry_run, fields)
    }
}

impl DocumentState {
    /// Work `edit` out on the modules of the project `id`; nothing changes
    /// yet. A module set the file holds but this build could not read is
    /// never replaced.
    pub(crate) fn plan_modules(
        &self,
        id: ProjectId,
        edit: impl FnOnce(&mut ProjectLayout) -> Result<Edited, LayoutEditProblem>,
    ) -> Result<ModulesEdit, Translatable> {
        let project =
            (self.project_by_id(id)).ok_or_else(|| refused_why("the project is no longer open"))?;
        if project.data.has_unreadable_layout() {
            return Err(Translatable::new(ids::LAYOUT_EDIT_MODULES_UNREAD));
        }
        let before = project.data.layout.clone().unwrap_or_default();
        let mut after = before.clone();
        let edited = edit(&mut after).map_err(problem)?;
        Ok(ModulesEdit {
            changed: after != before,
            before,
            after,
            edited,
        })
    }

    /// Answers the module as it was.
    pub(super) fn plan_delete_module(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let refused = |why: String| PlanRefusal::Named(refused_why(why));
        let entry = named(call).map_err(refused)?;
        let project = (self.project_of_entry(entry))
            .map_err(|why| refused(why.english()))?
            .id;
        let module = match operands.get("id") {
            Some(OperandValue::Text(id)) => id.trim(),
            _ => "",
        };
        let dry_run = matches!(operands.get("dry_run"), Some(OperandValue::Bool(true)));
        let edit = self
            .plan_modules(project, |layout| {
                layout.delete_module(module)?;
                Ok(Edited::module(module))
            })
            .map_err(PlanRefusal::Named)?;
        Ok(CommandPlan::Project(ProjectPlan {
            project,
            edit: edit.command(dry_run).map(ProjectEdit::Modules),
            answer: ProjectAnswer::Planned(edit.answer(dry_run, None)),
        }))
    }
}

/// What a layout edit answers: whether it changed the project (or would, on
/// a dry run) and `fields`, the block as the edit leaves it.
pub(crate) fn edit_answer(changed: bool, dry_run: bool, fields: Value) -> Value {
    let mut answer = json!({ "changed": changed, "dry_run": dry_run });
    if let (Value::Object(map), Value::Object(fields)) = (&mut answer, fields) {
        map.extend(fields);
    }
    answer
}

pub(crate) fn modules_json(modules: &[Module]) -> Value {
    Value::Array(modules.iter().map(module_json).collect())
}

fn module_json(module: &Module) -> Value {
    json!({
        "id": module.id,
        "title": module.title,
        "core": module.core,
        "members": module.members,
    })
}

/// A refusal whose reason comes in words from the path it stands in front of
/// (naming the project, a held file, a rule set from a newer build).
pub(crate) fn refused_why(why: impl Into<String>) -> Translatable {
    Translatable::new(ids::LAYOUT_EDIT_REFUSED).arg("why", why.into())
}

/// The catalog refusal of an edit the layout block refused.
pub(crate) fn problem(problem: LayoutEditProblem) -> Translatable {
    use LayoutEditProblem as P;
    match problem {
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
    }
}
