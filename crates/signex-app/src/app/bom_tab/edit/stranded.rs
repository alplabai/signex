//! Approved lists that follow an MPN, and the ones left without a line.
//!
//! A line named by its MPN (`mpn:<MPN>`) keeps its approved list under that
//! key. An MPN edit moves the list to the new key as a General step right
//! after the sheet edit (two undo steps: the sheets and the project). Because
//! the two undo stacks are separate, undoing only one side can leave a list
//! under a key no line has; every such list is shown in the tab and can be
//! moved to a line as one step, so no list is ever out of sight.

use iced::Task;
use signex_engine::ProjectBomCommand;
use signex_i18n::{ids, t};
use signex_output::bom::studio::StudioModel;
use signex_types::project::{BomAlternateProblem, BomLineAlternates, MPN_LINE_PREFIX};

use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// The `mpn:` keys of `alternates` that hold a list (rows, a rule, a fixed
/// cell, an override; not only an overage, #3715) and that no line of
/// `model` has, in the order the project lists them.
pub(super) fn stranded_keys(alternates: &[BomLineAlternates], model: &StudioModel) -> Vec<String> {
    alternates
        .iter()
        .filter(|entry| entry.line.starts_with(MPN_LINE_PREFIX) && entry.holds_list())
        .filter(|entry| !model.lines.iter().any(|line| line.id == entry.line))
        .map(|entry| entry.line.clone())
        .collect()
}

/// A key's MPN: the key without its `mpn:` prefix.
pub(super) fn mpn_of(key: &str) -> &str {
    key.strip_prefix(MPN_LINE_PREFIX).unwrap_or(key)
}

impl Signex {
    /// The lists with no line, for the tab of `id` as the project holds them
    /// now.
    pub(super) fn bom_stranded(&self, id: ProjectId) -> Vec<String> {
        bom_stranded(self, id)
    }

    /// One Messages line per list with no line, after a build.
    pub(crate) fn bom_note_stranded(&mut self, id: ProjectId) {
        bom_note_stranded(self, id)
    }

    /// Move the approved list of `from` to `to` as one General step.
    /// `false`, with a Messages line, when nothing moved.
    pub(super) fn bom_move_list(&mut self, id: ProjectId, from: &str, to: &str) -> bool {
        bom_move_list(self, id, from, to)
    }

    /// An MPN edit changed line `old` to `new`: its entry (rows, rule, fixed
    /// cell, overrides, overage) goes along, and Messages says so when it
    /// held a list. Nothing happens for a line with no entry.
    pub(super) fn bom_follow_mpn(&mut self, id: ProjectId, old: &str, new: &str) {
        bom_follow_mpn(self, id, old, new)
    }

    /// An MPN edit changed the kind of line `old` to `new` (#3715): `refs:`
    /// to `mpn:` (an MPN typed) or `mpn:` to `refs:` (it cleared). Its own
    /// overage goes to `new` as one General step, unless `new` has one; an
    /// approved list stays where it is (a `refs:` line keeps none).
    pub(super) fn bom_follow_overage(&mut self, id: ProjectId, old: &str, new: &str) {
        bom_follow_overage(self, id, old, new)
    }

    /// Move to line…: the list of `from` goes to line `to`, as one step.
    pub(super) fn bom_finish_move(&mut self, id: ProjectId, from: &str, to: &str) -> Task<Message> {
        bom_finish_move(self, id, from, to)
    }
}

fn bom_stranded(app: &Signex, id: ProjectId) -> Vec<String> {
    let model = app
        .document_view
        .bom_studio_tabs
        .get(&id)
        .and_then(|tab| tab.model());
    let project = app.document_state.project_by_id(id);
    match (model, project) {
        (Some(model), Some(project)) => stranded_keys(&project.data.bom_alternates, model),
        _ => Vec::new(),
    }
}

fn bom_note_stranded(app: &mut Signex, id: ProjectId) {
    for key in app.bom_stranded(id) {
        let line = t!(
            app.ui_state.i18n,
            ids::BOM_STUDIO_STRANDED,
            "mpn" => mpn_of(&key).to_string()
        );
        crate::diagnostics::log_warning(line.into_string());
    }
}

fn bom_move_list(app: &mut Signex, id: ProjectId, from: &str, to: &str) -> bool {
    let command = ProjectBomCommand::MoveList {
        from: from.to_string(),
        to: to.to_string(),
    };
    match app.apply_bom_alternate(id, &command) {
        Ok(changed) => changed,
        // The hold is in Messages already.
        Err(BomAlternateProblem::Held(_)) => false,
        Err(problem) => {
            let line = t!(
                app.ui_state.i18n,
                ids::BOM_STUDIO_ALTERNATES_REFUSED,
                "why" => problem.to_string()
            );
            crate::diagnostics::log_warning(line.into_string());
            false
        }
    }
}

fn bom_follow_mpn(app: &mut Signex, id: ProjectId, old: &str, new: &str) {
    let entry = app.document_state.project_by_id(id).and_then(|project| {
        project
            .data
            .bom_alternates
            .iter()
            .find(|entry| entry.line == old && entry.holds_data())
            .map(BomLineAlternates::holds_list)
    });
    let Some(has_list) = entry else {
        return;
    };
    if old == new || !app.bom_move_list(id, old, new) || !has_list {
        return;
    }
    let line = t!(
        app.ui_state.i18n,
        ids::BOM_STUDIO_LIST_MOVED,
        "old" => mpn_of(old).to_string(),
        "new" => mpn_of(new).to_string()
    );
    crate::diagnostics::log_info(line.into_string());
}

fn bom_follow_overage(app: &mut Signex, id: ProjectId, old: &str, new: &str) {
    let Some(data) = app.document_state.project_by_id(id).map(|p| &p.data) else {
        return;
    };
    let Some(overage) = data.bom_line_overage(old) else {
        return;
    };
    let new_has_one = data
        .bom_alternates
        .iter()
        .any(|entry| entry.line == new && entry.holds_overage());
    let mut steps = vec![ProjectBomCommand::SetLineOverage {
        line: old.to_string(),
        overage: None,
    }];
    if !new_has_one {
        steps.push(ProjectBomCommand::SetLineOverage {
            line: new.to_string(),
            overage: Some(overage),
        });
    }
    let refused = ids::BOM_STUDIO_SETTING_REFUSED;
    app.bom_project_edit(id, &ProjectBomCommand::Steps(steps), refused);
}

fn bom_finish_move(app: &mut Signex, id: ProjectId, from: &str, to: &str) -> Task<Message> {
    if !super::apply::is_keyed(to) || !app.bom_move_list(id, from, to) {
        return Task::none();
    }
    if let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&id) {
        tab.edit.moving = None;
    }
    let line = t!(
        app.ui_state.i18n,
        ids::BOM_STUDIO_LIST_MOVED,
        "old" => mpn_of(from).to_string(),
        "new" => mpn_of(to).to_string()
    );
    crate::diagnostics::log_info(line.into_string());
    app.request_bom_studio_build(id)
}
