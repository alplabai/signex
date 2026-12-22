//! What a command client's `undo` / `redo document=..` of a board or a
//! project waits for (#4182): the person's work the step would
//! cut under, asked of what the step moves and nothing else. A board asks
//! `board_busy_refusal`, as `revert` and `restore_revisions` do, for itself
//! and, when the step is an undo group's, for every member the group
//! moves. A project asks the Project tab's typed text for a Project tab
//! step (and the Rules tab for a fab tier step, which puts the rules back),
//! the Rules tab for a rules step, and the members of the group a grouped
//! rules step moves. The person's own Undo and Redo do not ask: they are
//! the person's. Rules: `docs/AGENT_EDITS.md`, "Undo and redo by document
//! wait for the person".

use std::path::Path;

use signex_engine::UndoGroupId;

use crate::app::busy_refusal::{busy_file_name as file_name, busy_refusal_naming};
use crate::app::project_busy::{EDITING_RULES, RulesTyping, project_busy_refusal};
use crate::app::rules_tab::TEXT_UNAPPLIED;
use crate::app::{ProjectId, Signex};

impl Signex {
    /// Why a command client's undo (`undo`, else redo) of the board at
    /// `path` waits, or `None` when nothing the step moves is busy.
    pub(crate) fn board_step_busy_refusal(&self, path: &Path, undo: bool) -> Option<String> {
        board_step_busy_refusal(self, path, undo)
    }

    /// Why a command client's undo (`undo`, else redo) of project `id`
    /// waits, or `None` when nothing the step moves is busy.
    pub(crate) fn project_step_busy_refusal(&self, id: ProjectId, undo: bool) -> Option<String> {
        project_step_busy_refusal(self, id, undo)
    }
}

fn board_step_busy_refusal(app: &Signex, path: &Path, undo: bool) -> Option<String> {
    if let Some(busy) = app.board_busy_refusal(path, &file_name(path)) {
        return Some(busy);
    }
    let group = app.board_step_group(path, undo)?;
    group_busy_refusal(app, group, undo)
}

fn project_step_busy_refusal(app: &Signex, id: ProjectId, undo: bool) -> Option<String> {
    let Some(project) = app.document_state.project_by_id(id) else {
        return app
            .rules_text_unapplied(id)
            .then(|| TEXT_UNAPPLIED.to_string());
    };
    let path = project.path.as_path();
    if !app.project_step_is_rules(id, undo) {
        if let Some(typing) = app.project_tab_typing(id, undo) {
            return Some(project_busy_refusal(typing.busy(), &file_name(path)));
        }
        let history = app.document_state.general_history.get(&id);
        if !history.is_some_and(|history| history.next_step_moves_rules(undo)) {
            return None;
        }
        return rules_busy_refusal(app, id, path);
    }
    if let Some(busy) = rules_busy_refusal(app, id, path) {
        return Some(busy);
    }
    let group = app.grouped_rules_step(id, undo)?;
    group_busy_refusal(app, group, undo)
}

/// The Rules tab of project `id` (file `path`) holds typing: rules text
/// not applied keeps the text view's words, as the step itself says them;
/// a cell, matrix cell or pour row says the Rules tab is being edited.
fn rules_busy_refusal(app: &Signex, id: ProjectId, path: &Path) -> Option<String> {
    Some(match app.rules_typing(id)? {
        RulesTyping::TextUnapplied => busy_refusal_naming(path, TEXT_UNAPPLIED),
        RulesTyping::Cell => project_busy_refusal(EDITING_RULES, &file_name(path)),
    })
}

/// The members `group`'s step (`undo`, else redo) moves that the person is
/// busy on: its boards and sheets, the net classes and the rules of its
/// projects. A redo moves only what the undo moved (`undone`).
fn group_busy_refusal(app: &Signex, group: UndoGroupId, undo: bool) -> Option<String> {
    let recorded = app.document_state.undo_groups.get(&group)?;
    let owed = |file: &Path| undo || recorded.undone.iter().any(|done| done == file);
    let project_file = |id: &ProjectId| {
        let project = app.document_state.project_by_id(*id)?;
        owed(&project.path).then(|| project.path.clone())
    };
    let mut boards = (recorded.boards.iter()).filter(|board| owed(board.as_path()));
    let mut sheets = (recorded.live.iter()).filter(|sheet| owed(sheet.as_path()));
    let mut classes = (recorded.classes.iter()).filter(|id| project_file(id).is_some());
    let mut rules = (recorded.rules.iter()).filter_map(|id| Some((*id, project_file(id)?)));
    let board = boards.find_map(|board| app.board_busy_refusal(board, &file_name(board)));
    board
        .or_else(|| sheets.find_map(|sheet| app.person_busy_refusal(sheet)))
        .or_else(|| classes.find_map(|id| app.net_class_draft_refusal(*id)))
        .or_else(|| rules.find_map(|(id, file)| rules_busy_refusal(app, id, &file)))
}
