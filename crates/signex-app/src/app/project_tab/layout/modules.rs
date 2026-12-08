//! The module edits (#3666): `create_module`, `rename_module`,
//! `set_module_core`, `add_module_members`, `remove_module_members` and
//! `delete_module`. Each is one step of the project's General history. A
//! part belongs to one module: adding it elsewhere moves it, and the answer
//! lists each part that moved and the module it left. The parts an edit
//! names are looked up in memory only (`names`); one not found is taken, and
//! listed as `not_found_in_open_sheets`.

use serde_json::{Value, json};
use signex_engine::ProjectModulesCommand;
use signex_i18n::{Translatable, ids};
use signex_types::project::{LayoutEditProblem, MovedPart, ProjectLayout, member_list};

use super::names::KnownNames;
use super::{
    Ran, declined, dry_run, edit_answer, module_json, modules_json, named_project, problem,
    refused_why, text,
};
use crate::app::Signex;
use crate::app::command::CommandArgs;
use crate::app::state::ProjectId;

/// What a module edit answers besides the modules: the module it made or
/// edited (or deleted) and the parts it moved.
pub(super) struct Edited {
    pub(super) module: Option<String>,
    pub(super) moved: Vec<MovedPart>,
}

/// A module edit applied (or, on a dry run, only worked out): whether it
/// changed the modules, the modules before and after, and what it edited.
pub(super) struct ModulesEdit {
    pub(super) changed: bool,
    pub(super) before: ProjectLayout,
    pub(super) after: ProjectLayout,
    pub(super) edited: Edited,
}

/// Apply `edit` to the project's modules: one step of its General history
/// unless `dry_run` or nothing changed. A module set the file holds but this
/// build could not read is never replaced. The commands and the GUI
/// surfaces (`ui_edits`) edit through it.
pub(super) fn edit_modules(
    app: &mut Signex,
    id: ProjectId,
    dry_run: bool,
    edit: impl FnOnce(&mut ProjectLayout) -> Result<Edited, LayoutEditProblem>,
) -> Result<ModulesEdit, Ran> {
    let Some(project) = app.document_state.project_by_id(id) else {
        return Err(refused_why("the project is no longer open"));
    };
    if project.data.has_unreadable_layout() {
        return Err(declined(Translatable::new(ids::LAYOUT_EDIT_MODULES_UNREAD)));
    }
    let before = project.data.layout.clone().unwrap_or_default();
    let mut after = before.clone();
    let edited = edit(&mut after).map_err(problem)?;
    let changed = after != before;
    if changed && !dry_run {
        let command = ProjectModulesCommand {
            layout: after.clone(),
        };
        app.apply_project_modules(id, &command)
            .map_err(refused_why)?;
    }
    Ok(ModulesEdit {
        changed,
        before,
        after,
        edited,
    })
}

impl Edited {
    fn module(id: &str) -> Self {
        Self {
            module: Some(id.to_string()),
            moved: Vec::new(),
        }
    }
}

/// [`edit_modules`], answered as a command answers.
/// `not_found` is the note of an edit that names parts, `None` otherwise.
fn commit_modules(
    app: &mut Signex,
    id: ProjectId,
    args: &CommandArgs,
    not_found: Option<Vec<String>>,
    edit: impl FnOnce(&mut ProjectLayout) -> Result<Edited, LayoutEditProblem>,
) -> Ran {
    let dry_run = dry_run(args);
    let ModulesEdit {
        changed,
        before,
        after: layout,
        edited,
    } = match edit_modules(app, id, dry_run, edit) {
        Ok(done) => done,
        Err(ran) => return ran,
    };
    // A deleted module is answered as it was.
    let was = |module: &str| before.module(module).map(module_json);
    let module = edited.module.as_deref().and_then(|module| {
        layout
            .module(module)
            .map(module_json)
            .or_else(|| was(module))
    });
    let mut fields = json!({
        "module": module.unwrap_or(Value::Null),
        "moved": edited.moved,
        "modules": modules_json(&layout.modules),
    });
    if let (Some(not_found), Value::Object(map)) = (not_found, &mut fields) {
        map.insert("not_found_in_open_sheets".into(), json!(not_found));
    }
    edit_answer(changed, dry_run, fields)
}

/// The parts of `members` the app holds no part for (`names`).
fn parts_not_found(app: &Signex, id: ProjectId, members: &[String]) -> Vec<String> {
    KnownNames::missing(&app.layout_known_names(id).parts, members)
}

/// `create_module {document, title, members, core?, dry_run?}`.
pub(crate) fn create_module(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = match named_project(app, args) {
        Ok(id) => id,
        Err(ran) => return ran,
    };
    let members = member_list(text(args, "members"));
    let not_found = parts_not_found(app, id, &members);
    let core = Some(text(args, "core")).filter(|core| !core.is_empty() && *core != "none");
    commit_modules(app, id, args, Some(not_found), |layout| {
        let (module, moved) = layout.create_module(text(args, "title"), &members, core)?;
        Ok(Edited {
            module: Some(module),
            moved,
        })
    })
}

/// `rename_module {document, id, title, dry_run?}`: the id stays.
pub(crate) fn rename_module(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = match named_project(app, args) {
        Ok(id) => id,
        Err(ran) => return ran,
    };
    let module = text(args, "id");
    commit_modules(app, id, args, None, |layout| {
        layout.rename_module(module, text(args, "title"))?;
        Ok(Edited::module(module))
    })
}

/// `set_module_core {document, id, core, dry_run?}`; `core=none` clears it.
pub(crate) fn set_module_core(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = match named_project(app, args) {
        Ok(id) => id,
        Err(ran) => return ran,
    };
    let module = text(args, "id");
    let core = Some(text(args, "core")).filter(|core| !core.is_empty() && *core != "none");
    commit_modules(app, id, args, None, |layout| {
        layout.set_module_core(module, core)?;
        Ok(Edited::module(module))
    })
}

/// `add_module_members {document, id, members, dry_run?}`: a part in
/// another module moves here.
pub(crate) fn add_module_members(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = match named_project(app, args) {
        Ok(id) => id,
        Err(ran) => return ran,
    };
    let module = text(args, "id");
    let members = member_list(text(args, "members"));
    let not_found = parts_not_found(app, id, &members);
    commit_modules(app, id, args, Some(not_found), |layout| {
        let moved = layout.add_module_members(module, &members)?;
        Ok(Edited {
            module: Some(module.to_string()),
            moved,
        })
    })
}

/// `remove_module_members {document, id, members, dry_run?}`.
pub(crate) fn remove_module_members(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = match named_project(app, args) {
        Ok(id) => id,
        Err(ran) => return ran,
    };
    let module = text(args, "id");
    let members = member_list(text(args, "members"));
    commit_modules(app, id, args, None, |layout| {
        layout.remove_module_members(module, &members)?;
        Ok(Edited::module(module))
    })
}

/// `delete_module {document, id, dry_run?}`: answers the module as it was.
pub(crate) fn delete_module(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = match named_project(app, args) {
        Ok(id) => id,
        Err(ran) => return ran,
    };
    let module = text(args, "id");
    commit_modules(app, id, args, None, |layout| {
        layout.delete_module(module)?;
        Ok(Edited::module(module))
    })
}

impl Signex {
    /// Store `command`'s modules as one step of the project's General
    /// history and mark the `.snxprj` dirty. `Ok(false)` when nothing
    /// changed; `Err` is why it was refused (a held project file).
    pub(crate) fn apply_project_modules(
        &mut self,
        project_id: ProjectId,
        command: &ProjectModulesCommand,
    ) -> Result<bool, String> {
        let edit = crate::extension::EditKind::Edit;
        if let Some(line) = self.refuse_if_project_leased(project_id, edit) {
            return Err(line);
        }
        let document = &mut self.document_state;
        document.note_project_clean_state(project_id);
        let Some(project) = document.projects.iter_mut().find(|p| p.id == project_id) else {
            return Err("the project is no longer open".to_string());
        };
        let history = document.general_history.entry(project_id).or_default();
        if !history
            .apply_modules(&mut project.data, command)
            .map_err(|why| why.to_string())?
        {
            return Ok(false);
        }
        // ERC's layout checks read the modules: its results go stale.
        document.sync_project_history_dirty(project_id, true);
        self.after_project_general_change(false);
        Ok(true)
    }
}
