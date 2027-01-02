//! The layout edits of the GUI surfaces (#3666): the ERC dialog's Layout
//! page, the Modules panel and the canvas menus run the plans of the core the
//! commands run (`DocumentState::plan_layout_rules`, `plan_modules`), so a
//! press and the agent's command leave the same project and one undo step
//! each. A refusal comes back in the window's words, for Messages.

use signex_types::project::{LayoutEditProblem, LayoutRules, MovedPart, ProjectLayout};

use crate::app::Signex;
use crate::app::state::ProjectId;
use crate::app::state::commands::modules::{Edited, refused_why};

/// What a module edit from a GUI surface did.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ModulesEdited {
    pub changed: bool,
    /// The parts it took out of another module.
    pub moved: Vec<MovedPart>,
    /// The module it made, edited or deleted.
    pub module: Option<String>,
}

impl Signex {
    /// Apply `edit` to project `id`'s layout rules as one step of its rule
    /// history (nothing when it changes nothing). `Ok` says whether it
    /// changed them; `Err` is why it was refused, in words.
    pub(crate) fn edit_layout_rules_from_ui(
        &mut self,
        id: ProjectId,
        edit: impl FnOnce(&mut LayoutRules) -> Result<(), LayoutEditProblem>,
    ) -> Result<bool, String> {
        edit_layout_rules_from_ui(self, id, edit)
    }

    /// Apply `edit` to project `id`'s modules as one step of its General
    /// history. `edit` answers the module it touched and the parts it
    /// moved; `Err` is why it was refused, in words.
    pub(crate) fn edit_modules_from_ui(
        &mut self,
        id: ProjectId,
        edit: impl FnOnce(
            &mut ProjectLayout,
        ) -> Result<(Option<String>, Vec<MovedPart>), LayoutEditProblem>,
    ) -> Result<ModulesEdited, String> {
        edit_modules_from_ui(self, id, edit)
    }
}

fn edit_layout_rules_from_ui(
    app: &mut Signex,
    id: ProjectId,
    edit: impl FnOnce(&mut LayoutRules) -> Result<(), LayoutEditProblem>,
) -> Result<bool, String> {
    let done = (app.document_state)
        .plan_layout_rules(id, false, edit)
        .map_err(|reason| reason.render(&app.ui_state.i18n))?;
    if let Some(rules) = done.store {
        app.replace_rules_of(id, Some(rules), true)
            .map_err(|why| refused_why(why).render(&app.ui_state.i18n))?;
    }
    Ok(done.changed)
}

fn edit_modules_from_ui(
    app: &mut Signex,
    id: ProjectId,
    edit: impl FnOnce(&mut ProjectLayout) -> Result<(Option<String>, Vec<MovedPart>), LayoutEditProblem>,
) -> Result<ModulesEdited, String> {
    let done = (app.document_state)
        .plan_modules(id, |layout| {
            let (module, moved) = edit(layout)?;
            Ok(Edited { module, moved })
        })
        .map_err(|reason| reason.render(&app.ui_state.i18n))?;
    if let Some(command) = done.command(false) {
        app.apply_project_modules(id, &command)
            .map_err(|why| refused_why(why).render(&app.ui_state.i18n))?;
    }
    Ok(ModulesEdited {
        changed: done.changed,
        moved: done.edited.moved,
        module: done.edited.module,
    })
}
