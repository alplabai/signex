//! The module edits of a project (#3666) as the core plans them:
//! `create_module`, `add_module_members`, `rename_module`,
//! `set_module_core`, `remove_module_members` and `delete_module`. The
//! Modules panel and the canvas menus edit on the same
//! [`DocumentState::plan_modules`]. A part belongs to one module: adding it
//! elsewhere moves it, and the answer lists each part that moved and the
//! module it left.

use serde_json::{Value, json};
use signex_engine::ProjectModulesCommand;
use signex_i18n_ids::{Translatable, ids};
use signex_types::project::{LayoutEditProblem, Module, MovedPart, ProjectLayout, member_list};

use super::known_names::not_found;
use super::{
    CommandCall, CommandPlan, PlanRefusal, ProjectAnswer, ProjectEdit, ProjectPlan, named,
};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::queries::{flag, text};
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
    fn answer(&self, dry_run: bool, not_found: Option<Vec<String>>) -> Value {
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

    /// The plan of this edit of `project`, with the note [`Self::answer`]
    /// takes.
    fn plan(
        &self,
        project: ProjectId,
        dry_run: bool,
        not_found: Option<Vec<String>>,
    ) -> CommandPlan {
        CommandPlan::Project(ProjectPlan {
            project,
            edit: self.command(dry_run).map(ProjectEdit::Modules),
            answer: ProjectAnswer::Planned(self.answer(dry_run, not_found)),
        })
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

    /// `create_module document= title= members= [core=] [dry_run=]`.
    pub(super) fn plan_create_module(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let core = Some(typed(operands, "core")).filter(|core| !core.is_empty() && *core != "none");
        self.plan_added_parts(call, operands, |layout, members| {
            let (module, moved) = layout.create_module(typed(operands, "title"), members, core)?;
            Ok(Edited {
                module: Some(module),
                moved,
            })
        })
    }

    /// `add_module_members document= id= members= [dry_run=]`: a part in
    /// another module moves here.
    pub(super) fn plan_add_module_members(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let module = typed(operands, "id");
        self.plan_added_parts(call, operands, |layout, members| {
            let moved = layout.add_module_members(module, members)?;
            Ok(Edited {
                module: Some(module.to_string()),
                moved,
            })
        })
    }

    /// The plan of `edit`, which puts the parts the operand `members` names
    /// into a module. A part that is not found is taken all the same, and the
    /// answer notes it.
    fn plan_added_parts(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
        edit: impl FnOnce(&mut ProjectLayout, &[String]) -> Result<Edited, LayoutEditProblem>,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = named_project(self, call)?;
        let members = member_list(typed(operands, "members"));
        let edit = self
            .plan_modules(project, |layout| edit(layout, &members))
            .map_err(PlanRefusal::Named)?;
        let open = self.open_names(project);
        let missing = not_found(&members, &[&open.parts, &call.indexed_names.parts]);
        Ok(edit.plan(project, is_dry_run(operands), Some(missing)))
    }

    /// `delete_module document= id= [dry_run=]`: answers the module as it was.
    pub(super) fn plan_delete_module(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_module_edit(call, operands, |layout, module| {
            layout.delete_module(module)?;
            Ok(())
        })
    }

    /// `rename_module document= id= title= [dry_run=]`: the id stays.
    pub(super) fn plan_rename_module(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_module_edit(call, operands, |layout, module| {
            layout.rename_module(module, typed(operands, "title"))
        })
    }

    /// `set_module_core document= id= core= [dry_run=]`; `core=none` clears
    /// it.
    pub(super) fn plan_set_module_core(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let core = Some(typed(operands, "core")).filter(|core| !core.is_empty() && *core != "none");
        self.plan_module_edit(call, operands, |layout, module| {
            layout.set_module_core(module, core)
        })
    }

    /// `remove_module_members document= id= members= [dry_run=]`.
    pub(super) fn plan_remove_module_members(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let members = member_list(typed(operands, "members"));
        self.plan_module_edit(call, operands, |layout, module| {
            layout.remove_module_members(module, &members)
        })
    }

    /// The plan of `edit`, made on the module the operand `id` names.
    fn plan_module_edit(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
        edit: impl FnOnce(&mut ProjectLayout, &str) -> Result<(), LayoutEditProblem>,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = named_project(self, call)?;
        let module = typed(operands, "id");
        let dry_run = is_dry_run(operands);
        let edit = self
            .plan_modules(project, |layout| {
                edit(layout, module)?;
                Ok(Edited::module(module))
            })
            .map_err(PlanRefusal::Named)?;
        Ok(edit.plan(project, dry_run, None))
    }
}

/// The project the call's document names, or the refusal.
pub(super) fn named_project(
    docs: &DocumentState,
    call: &CommandCall,
) -> Result<ProjectId, PlanRefusal> {
    let refused = |why: String| PlanRefusal::Named(refused_why(why));
    let entry = named(call).map_err(refused)?;
    (docs.project_of_entry(entry))
        .map(|project| project.id)
        .map_err(|why| refused(why.english()))
}

/// The text operand `name` without the spaces around it; empty when it was
/// not given.
pub(super) fn typed<'a>(operands: &'a OperandValues, name: &str) -> &'a str {
    text(operands, name).unwrap_or_default().trim()
}

pub(super) fn is_dry_run(operands: &OperandValues) -> bool {
    flag(operands, "dry_run") == Some(true)
}

/// What a layout edit answers: whether it changed the project (or would, on
/// a dry run) and `fields`, the block as the edit leaves it.
pub(super) fn edit_answer(changed: bool, dry_run: bool, fields: Value) -> Value {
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
