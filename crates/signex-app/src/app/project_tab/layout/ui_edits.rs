//! The layout edits of the GUI surfaces (#3666): the ERC dialog's Layout
//! page, the Modules panel and the canvas menus edit through the same path
//! the commands take (`rules::commit_layout_rules`, `modules::edit_modules`),
//! so a press and the agent's command leave the same project and one undo
//! step each. A refusal comes back in the window's words, for Messages.

use signex_types::project::{LayoutEditProblem, LayoutRules, MovedPart, ProjectLayout};

use super::Ran;
use super::modules::edit_modules;
use super::rules::commit_layout_rules;
use crate::app::Signex;
use crate::app::command::CommandOutcome;
use crate::app::state::ProjectId;
use crate::app::state::commands::modules::Edited;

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
    /// The words of a refusal the layout path answered.
    fn layout_refusal_words(&self, (outcome, _task): Ran) -> String {
        layout_refusal_words(self, (outcome, _task))
    }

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

fn layout_refusal_words(app: &Signex, (outcome, _task): Ran) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render(&app.ui_state.i18n),
        other => format!("{other:?}"),
    }
}

fn edit_layout_rules_from_ui(
    app: &mut Signex,
    id: ProjectId,
    edit: impl FnOnce(&mut LayoutRules) -> Result<(), LayoutEditProblem>,
) -> Result<bool, String> {
    match commit_layout_rules(app, id, false, edit) {
        Ok((changed, _)) => Ok(changed),
        Err(ran) => Err(app.layout_refusal_words(ran)),
    }
}

fn edit_modules_from_ui(
    app: &mut Signex,
    id: ProjectId,
    edit: impl FnOnce(&mut ProjectLayout) -> Result<(Option<String>, Vec<MovedPart>), LayoutEditProblem>,
) -> Result<ModulesEdited, String> {
    let wrapped = |layout: &mut ProjectLayout| -> Result<Edited, LayoutEditProblem> {
        let (module, moved) = edit(layout)?;
        Ok(Edited { module, moved })
    };
    match edit_modules(app, id, false, wrapped) {
        Ok(done) => Ok(ModulesEdited {
            changed: done.changed,
            moved: done.edited.moved,
            module: done.edited.module,
        }),
        Err(ran) => Err(app.layout_refusal_words(ran)),
    }
}
