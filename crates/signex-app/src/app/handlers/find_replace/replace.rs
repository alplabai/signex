//! Writing replacements. Every replace re-scans the live document: the
//! scan's text is never reused.

use iced::Task;
use signex_engine::Command;

use super::super::super::*;
use crate::app::command::RunShown;
use crate::app::handlers::dock::row_edit::row_batch;
use crate::app::sheet_in_view::engine_in_view;
use crate::app::state::commands::replace_text::{Replacement, replace_at};

impl Signex {
    /// The commands replacing the query by the replacement at `matches`, all
    /// on the active sheet, computed from its live document.
    fn active_sheet_replace_commands<'a>(
        &self,
        matches: impl IntoIterator<Item = &'a crate::find_replace::FindMatch>,
    ) -> Vec<Command> {
        active_sheet_replace_commands(self, matches)
    }

    pub(super) fn replace_current_find_match(&mut self) -> Task<Message> {
        replace_current_find_match(self)
    }

    pub(super) fn replace_all_find_matches(&mut self) -> Task<Message> {
        replace_all_find_matches(self)
    }
}

fn active_sheet_replace_commands<'a>(
    app: &Signex,
    matches: impl IntoIterator<Item = &'a crate::find_replace::FindMatch>,
) -> Vec<Command> {
    let Some(engine) = engine_in_view(app) else {
        return Vec::new();
    };
    let find = &app.ui_state.find_replace;
    // An invalid regex lists nothing, so it replaces nothing.
    let Ok(query) = find.find_query() else {
        return Vec::new();
    };
    let active = app.sheet_in_view();
    // Only this sheet's results: a list left over from another tab must not
    // be applied to the wrong document.
    let hits = matches
        .into_iter()
        .filter(|found| found.sheet.as_deref() == active)
        .map(|found| &found.hit);
    let with = Replacement {
        query: &query,
        text: &find.replacement,
    };
    replace_at(engine.document(), hits, with)
}

fn replace_current_find_match(app: &mut Signex) -> Task<Message> {
    if let Some(task) = app.refresh_stale_board_find() {
        return task;
    }
    // A board's results are replaced on the board (#2403).
    if app.ui_state.find_replace.board.is_some() {
        if let Some(index) = app.ui_state.find_replace.selected_index {
            app.replace_on_board(Some(index));
        }
        return Task::none();
    }
    let find = &app.ui_state.find_replace;
    let Some(hit) = find
        .selected_index
        .and_then(|index| find.matches.get(index))
    else {
        return Task::none();
    };
    if find.scope == crate::find_replace::FindScope::Project {
        let hit = hit.clone();
        return app.start_project_replace(vec![hit]);
    }
    let commands = app.active_sheet_replace_commands([hit]);
    row_batch(app, RunShown::COMMAND, commands);
    app.refresh_find_matches()
}

fn replace_all_find_matches(app: &mut Signex) -> Task<Message> {
    if let Some(task) = app.refresh_stale_board_find() {
        return task;
    }
    if app.replace_on_board(None) {
        return Task::none();
    }
    // Only the rows whose include box is set (#2525); the rest stay.
    let matches = app.ui_state.find_replace.included_matches();
    if matches.is_empty() {
        return Task::none();
    }
    if app.ui_state.find_replace.scope == crate::find_replace::FindScope::Project {
        return app.start_project_replace(matches);
    }
    // One batch: the whole Replace All is one undo step.
    let commands = app.active_sheet_replace_commands(matches.iter());
    row_batch(app, RunShown::COMMAND, commands);
    app.refresh_find_matches()
}
