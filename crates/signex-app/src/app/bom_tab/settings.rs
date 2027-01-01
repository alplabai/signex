//! BOM Studio's three project settings (#3715, DECISIONS 2026-12-09): the
//! Build quantity, the project's overage and each line's own overage are
//! the project's, saved in its file and shared through git. An edit goes
//! through the project's General history (`apply_bom_alternate`), so it is
//! one undo step and leaves the project unsaved. The tab holds a copy for
//! its boxes and builds, and follows the project after an undo or redo
//! (`sync_bom_studio`). A snapshot tab keeps its own numbers.

use std::collections::BTreeMap;

use iced::Task;
use signex_engine::ProjectBomCommand;
use signex_i18n::{MessageId, ids, t};
use signex_output::bom::studio::Overage;
use signex_types::project::{BomAlternateProblem, ProjectData};

use super::state::BomStudioTab;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// The three settings as a project stores them.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct StoredSettings {
    pub boards: u32,
    pub overage: Overage,
    pub lines: BTreeMap<String, Overage>,
}

impl StoredSettings {
    pub(super) fn of(data: &ProjectData) -> Self {
        Self {
            boards: data.bom_build_quantity(),
            overage: Overage::from_basis_points(data.bom_overage()),
            lines: data
                .bom_line_overages()
                .into_iter()
                .map(|(line, overage)| (line, Overage::from_basis_points(overage)))
                .collect(),
        }
    }

    /// Give `tab` these settings; a box whose value moved shows the stored
    /// one. `true` when anything moved.
    fn apply_to(self, tab: &mut BomStudioTab) -> bool {
        let mut moved = false;
        if tab.boards != self.boards {
            tab.boards = self.boards;
            tab.boards_text = self.boards.to_string();
            moved = true;
        }
        if tab.overage != self.overage {
            tab.overage = self.overage;
            tab.overage_text = crate::bom_overage::percent_text(self.overage);
            moved = true;
        }
        if tab.line_overage != self.lines {
            tab.line_overage = self.lines;
            tab.sourcing.overage_draft = None;
            moved = true;
        }
        moved
    }
}

impl Signex {
    /// Give `id`'s tab the settings the project stores now. `true` when the
    /// tab's moved (an undo, a redo, a refused edit); never for a snapshot.
    pub(super) fn follow_project_bom_settings(&mut self, id: ProjectId) -> bool {
        follow_project_bom_settings(self, id)
    }

    /// Apply one BOM edit (a setting, a pick, an alternate) to project `id`
    /// as one undo step. A refusal is said in Messages with `refused`,
    /// changes nothing and answers `None`; else whether the project changed
    /// (not when it is leased or the edit changes nothing).
    pub(crate) fn bom_project_edit(
        &mut self,
        id: ProjectId,
        command: &ProjectBomCommand,
        refused: MessageId,
    ) -> Option<bool> {
        bom_project_edit(self, id, command, refused)
    }

    /// End the typing run of project `id`'s General history, so the next
    /// edit of a BOM box is an undo step of its own. Edits of one box in a
    /// row join one step (`ProjectGeneralHistory::apply_bom_alternate`);
    /// Enter in the box and opening the BOM dialog end the run, as do a
    /// save, an undo and any other project edit.
    pub(crate) fn close_bom_typing(&mut self, id: ProjectId) {
        close_bom_typing(self, id)
    }

    /// The Build qty box was edited: the text is kept as typed, and a whole
    /// number of at least 1 is the project's Build quantity and reprices
    /// the lines.
    pub(super) fn bom_studio_boards_edited(
        &mut self,
        id: ProjectId,
        text: String,
    ) -> Task<Message> {
        bom_studio_boards_edited(self, id, text)
    }

    /// The Overage box was edited: the text is kept as typed, and a
    /// percentage from 0 to 100 is the project's overage and re-needs the
    /// lines.
    pub(super) fn bom_studio_overage_edited(
        &mut self,
        id: ProjectId,
        text: String,
    ) -> Task<Message> {
        bom_studio_overage_edited(self, id, text)
    }
}

fn follow_project_bom_settings(app: &mut Signex, id: ProjectId) -> bool {
    let Some(stored) = app
        .document_state
        .project_by_id(id)
        .map(|project| StoredSettings::of(&project.data))
    else {
        return false;
    };
    match app.document_view.bom_studio_tabs.get_mut(&id) {
        Some(tab) if tab.snapshot.is_none() => stored.apply_to(tab),
        _ => false,
    }
}

fn bom_project_edit(
    app: &mut Signex,
    id: ProjectId,
    command: &ProjectBomCommand,
    refused: MessageId,
) -> Option<bool> {
    match app.apply_bom_alternate(id, command) {
        Ok(changed) => Some(changed),
        // The hold is in Messages already.
        Err(BomAlternateProblem::Held(_)) => Some(false),
        Err(problem) => {
            let words = t!(app.ui_state.i18n, refused, "why" => problem.to_string());
            crate::diagnostics::log_error_line(words.into_string());
            app.sync_diagnostics_panel_ctx();
            None
        }
    }
}

fn close_bom_typing(app: &mut Signex, id: ProjectId) {
    app.document_state.end_project_typing_run(id);
}

fn bom_studio_boards_edited(app: &mut Signex, id: ProjectId, text: String) -> Task<Message> {
    let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&id) else {
        return Task::none();
    };
    // Enter sends the box's text again unchanged: the typing ends.
    if text == tab.boards_text {
        app.close_bom_typing(id);
        return Task::none();
    }
    let boards = text.trim().parse::<u32>().ok().filter(|&n| n >= 1);
    tab.boards_text = text;
    let Some(boards) = boards.filter(|&n| n != tab.boards) else {
        return Task::none();
    };
    tab.boards = boards;
    let edit = ProjectBomCommand::SetBuildQuantity(boards);
    app.bom_project_edit(id, &edit, ids::BOM_STUDIO_SETTING_REFUSED);
    app.request_bom_studio_build(id)
}

fn bom_studio_overage_edited(app: &mut Signex, id: ProjectId, text: String) -> Task<Message> {
    let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&id) else {
        return Task::none();
    };
    if text == tab.overage_text {
        app.close_bom_typing(id);
        return Task::none();
    }
    let overage = crate::bom_overage::parse_percent(&text);
    tab.overage_text = text;
    let Some(overage) = overage.filter(|&o| o != tab.overage) else {
        return Task::none();
    };
    tab.overage = overage;
    let edit = ProjectBomCommand::SetOverage(overage.basis_points());
    app.bom_project_edit(id, &edit, ids::BOM_STUDIO_SETTING_REFUSED);
    app.request_bom_studio_build(id)
}
