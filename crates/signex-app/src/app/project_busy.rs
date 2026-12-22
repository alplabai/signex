//! What the person is typing into a project's net classes or design rules
//! and has not committed: the one decision `revert` of a command's group
//! (#4078) and a command client's net-class edit (#4180) both wait on.
//! `revert` asks all of it; a net-class command asks the net-class drafts
//! only, since the rules are not its to change. A busy sheet does not
//! hold a net-class edit: nothing of the sheet's content changes. The
//! person's own Undo and Redo of a group with net-class steps waits on the
//! net-class drafts too (#4175). A command client's undo or redo of the
//! project asks the parts its step moves (#4182,
//! `step_busy.rs`), the Project tab's typed text among them. Rules:
//! `docs/AGENT_EDITS.md`, "A net-class edit waits for the person's typed
//! draft".

use std::path::Path;

use crate::app::project_tab::ProjectTabTyping;
use crate::app::{ProjectId, Signex};

impl Signex {
    /// What the person is typing into project `id`'s net classes or rules,
    /// which a revert must not cut under: a Net Classes panel draft, a board
    /// Net Classes cell, a Rules tab cell, matrix cell or pour row, or rules
    /// text not applied.
    pub(crate) fn person_busy_on_project(&self, id: ProjectId) -> Option<&'static str> {
        person_busy_on_project(self, id)
    }

    /// Why a command client's edit of project `id`'s net classes is refused:
    /// the person has typed into a Net Classes panel field or a board Net
    /// Classes cell of that project and not committed it, and the edit
    /// would replace it. `None` when nothing is typed.
    pub(crate) fn net_class_draft_refusal(&self, id: ProjectId) -> Option<String> {
        net_class_draft_refusal(self, id)
    }

    /// [`Self::net_class_draft_refusal`] for the project whose net classes
    /// `board` uses; `None` for a board in no open project.
    pub(crate) fn board_net_class_draft_refusal(&self, board: &Path) -> Option<String> {
        board_net_class_draft_refusal(self, board)
    }

    /// Where the person has typed into project `id`'s net classes and not
    /// committed it, if anywhere: the decision the refusals above read, for
    /// the person's own grouped Undo and Redo (#4175).
    pub(crate) fn net_class_typing(&self, id: ProjectId) -> Option<NetClassTyping> {
        net_class_typing(self, id)
    }

    /// Where the person is typing into project `id`'s Rules tab and has
    /// not committed it: the Rules tab part of
    /// [`Self::person_busy_on_project`].
    pub(crate) fn rules_typing(&self, id: ProjectId) -> Option<RulesTyping> {
        rules_typing(self, id)
    }

    /// Where the person typed into project `id`'s Project tab text that
    /// its next General step (`undo`, else redo) would clear.
    pub(crate) fn project_tab_typing(&self, id: ProjectId, undo: bool) -> Option<ProjectTabTyping> {
        project_tab_typing(self, id, undo)
    }
}

/// Where the person typed into a project's net classes and has not
/// committed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NetClassTyping {
    /// A field of the class the Net Classes panel shows for the project.
    Panel,
    /// A board Net Classes cell of one of the project's boards.
    BoardCell,
}

impl NetClassTyping {
    fn busy(self) -> &'static str {
        match self {
            NetClassTyping::Panel => "the person is typing into a net class",
            NetClassTyping::BoardCell => "the person is typing into a board net class",
        }
    }
}

/// The refusal of an edit the person's `busy` (one of the reasons above)
/// holds on the project file `name`.
pub(crate) fn project_busy_refusal(busy: &str, name: &str) -> String {
    format!("{busy} of {name}; try again when done; nothing was changed")
}

/// What the person is typing into project `id`'s net classes and has not
/// committed, as the busy reason.
fn person_typing_net_class(app: &Signex, id: ProjectId) -> Option<&'static str> {
    net_class_typing(app, id).map(NetClassTyping::busy)
}

/// Where the person is typing into project `id`'s net classes and has not
/// committed it: a Net Classes panel draft that differs from the stored
/// class, or a board Net Classes cell of a board of that project.
fn net_class_typing(app: &Signex, id: ProjectId) -> Option<NetClassTyping> {
    let docs = &app.document_state;
    let panel = &app.document_view.panel_ctx.net_classes;
    if panel.project == Some(id)
        && let Some(project) = docs.project_by_id(id)
    {
        let classes = &project.data.net_classes;
        let stored = (classes.get(panel.selected)).map(crate::panels::NetClassDraft::from_class);
        if panel.draft != stored.unwrap_or_default() {
            return Some(NetClassTyping::Panel);
        }
    }
    let typed_board = app.interaction_state.board_net_classes.typed_board();
    if typed_board.is_some_and(|board| docs.board_project(board, None).is_some_and(|p| p.id == id))
    {
        return Some(NetClassTyping::BoardCell);
    }
    None
}

/// Where the person is typing into a project's Rules tab and has not
/// committed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RulesTyping {
    /// Rules text typed in the text view and not applied.
    TextUnapplied,
    /// A cell, a matrix cell or a pour row being edited.
    Cell,
}

/// The busy words of [`RulesTyping`] where the words of the text view
/// (`TEXT_UNAPPLIED`) are not said.
pub(crate) const EDITING_RULES: &str = "the person is editing the design rules";

fn person_busy_on_project(app: &Signex, id: ProjectId) -> Option<&'static str> {
    if let Some(busy) = person_typing_net_class(app, id) {
        return Some(busy);
    }
    rules_typing(app, id).map(|_| EDITING_RULES)
}

fn rules_typing(app: &Signex, id: ProjectId) -> Option<RulesTyping> {
    if app.rules_text_unapplied(id) {
        return Some(RulesTyping::TextUnapplied);
    }
    let tab = &app.document_view.project_tabs.get(&id)?.rules;
    let cell = tab.edit.is_some() || tab.matrix_edit.is_some() || tab.pour_edit.is_some();
    cell.then_some(RulesTyping::Cell)
}

/// What the person typed into project `id`'s Project tab that its next
/// General step (`undo`, else redo) would clear (`project_tab/typed.rs`).
fn project_tab_typing(app: &Signex, id: ProjectId, undo: bool) -> Option<ProjectTabTyping> {
    let tab = app.document_view.project_tabs.get(&id)?;
    let project = app.document_state.project_by_id(id)?;
    let history = app.document_state.general_history.get(&id);
    let after = history.and_then(|history| history.next_step_requirements(undo));
    tab.typing_a_step_clears(&project.data, after)
}

fn net_class_draft_refusal(app: &Signex, id: ProjectId) -> Option<String> {
    let busy = person_typing_net_class(app, id)?;
    let path = &app.document_state.project_by_id(id)?.path;
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    Some(project_busy_refusal(busy, &name))
}

fn board_net_class_draft_refusal(app: &Signex, board: &Path) -> Option<String> {
    let id = app.document_state.board_project(board, None)?.id;
    net_class_draft_refusal(app, id)
}
