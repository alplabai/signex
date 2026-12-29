//! The module edits (#3666): `create_module`, `rename_module`,
//! `set_module_core`, `add_module_members` and `remove_module_members`;
//! `delete_module` is planned by the core (`state/commands/modules.rs`).
//! Each is one step of the project's General history. A part belongs to one
//! module: adding it elsewhere moves it, and the answer lists each part that
//! moved and the module it left. The parts an edit names are looked up in
//! memory only (`names`); one not found is taken, and listed as
//! `not_found_in_open_sheets`.

use iced::Task;
use signex_engine::ProjectModulesCommand;
use signex_types::project::{LayoutEditProblem, ProjectLayout, member_list};

use super::names::KnownNames;
use super::{Ran, declined, dry_run, named_project, refused_why, text};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::state::ProjectId;
use crate::app::state::commands::modules::{Edited, ModulesEdit};

/// Apply `edit` to the project's modules: one step of its General history
/// unless `dry_run` or nothing changed. The commands and the GUI surfaces
/// (`ui_edits`) edit through it.
pub(super) fn edit_modules(
    app: &mut Signex,
    id: ProjectId,
    dry_run: bool,
    edit: impl FnOnce(&mut ProjectLayout) -> Result<Edited, LayoutEditProblem>,
) -> Result<ModulesEdit, Ran> {
    let done = (app.document_state.plan_modules(id, edit)).map_err(declined)?;
    if let Some(command) = done.command(dry_run) {
        app.apply_project_modules(id, &command)
            .map_err(refused_why)?;
    }
    Ok(done)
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
    match edit_modules(app, id, dry_run, edit) {
        Ok(done) => {
            let answer = done.answer(dry_run, not_found);
            (CommandOutcome::Answered(answer), Task::none())
        }
        Err(ran) => ran,
    }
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
        if self.document_state.project_by_id(project_id).is_none() {
            return Err("the project is no longer open".to_string());
        }
        let changed = self
            .document_state
            .apply_project_modules(project_id, command)
            .map_err(|why| why.to_string())?;
        if changed {
            self.after_project_general_change(false);
        }
        Ok(changed)
    }
}
