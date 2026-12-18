//! Finding matches. Sheet scope reads the active tab's engine document.

use iced::Task;
use signex_engine::DesignatorScope;

use super::super::super::*;
use crate::find_replace::FindMatch;

impl Signex {
    /// The placement whose designators the active tab shows and edits, and
    /// whether the walk knows the sheet is placed at most once (#1200).
    pub(super) fn active_designator_scope(&self) -> DesignatorScope {
        active_designator_scope(self)
    }

    /// Re-run the search for the current scope. Sheet scope answers at once;
    /// project scope returns the off-thread scan.
    pub(super) fn refresh_find_matches(&mut self) -> Task<Message> {
        refresh_find_matches(self)
    }

    /// Board results left from a tab no longer in view (#2403): search the
    /// document in view again instead of acting on them, and say so. `None`
    /// when the results are current.
    pub(super) fn refresh_stale_board_find(&mut self) -> Option<Task<Message>> {
        refresh_stale_board_find(self)
    }

    /// Sheet-scope refresh, for callers that need the list current right now.
    pub(super) fn refresh_find_matches_now(&mut self) {
        refresh_find_matches_now(self)
    }

    fn refresh_active_sheet_matches(&mut self) {
        refresh_active_sheet_matches(self)
    }
}

fn active_designator_scope(app: &Signex) -> DesignatorScope {
    let active = app.document_state.active_path.as_deref();
    let Some(placement) = active.and_then(|path| app.shown_placement(path)) else {
        return DesignatorScope::default();
    };
    let known_single = active.is_some_and(|path| app.known_single_placement(path));
    DesignatorScope::at(placement, known_single)
}

fn refresh_find_matches(app: &mut Signex) -> Task<Message> {
    use crate::find_replace::FindScope;
    // A new search outdates any replace still reading the disk.
    app.cancel_replace_job("the search changed");
    // A board in view is searched instead of a sheet (#2403).
    if app.refresh_board_find() {
        return Task::none();
    }
    match app.ui_state.find_replace.scope {
        FindScope::Sheet => {
            // A project scan still in flight must not land on top.
            app.ui_state.find_replace.scan_generation += 1;
            app.ui_state.find_replace.scanning = false;
            app.refresh_active_sheet_matches();
            Task::none()
        }
        FindScope::Project => app.start_project_scan(),
    }
}

fn refresh_stale_board_find(app: &mut Signex) -> Option<Task<Message>> {
    if !app.board_find_is_stale() {
        return None;
    }
    crate::diagnostics::log_info(
        "Find: the results were for a board no longer in view; searched the document in view",
    );
    Some(app.refresh_find_matches())
}

fn refresh_find_matches_now(app: &mut Signex) {
    if !app.refresh_board_find() {
        app.refresh_active_sheet_matches();
    }
}

fn refresh_active_sheet_matches(app: &mut Signex) {
    // An invalid regex finds nothing; the field shows why (#2525).
    let query = match app.ui_state.find_replace.find_query() {
        Ok(query) if !query.is_empty() => query,
        _ => {
            app.ui_state.find_replace.matches.clear();
            app.ui_state.find_replace.selected_index = None;
            return;
        }
    };

    let scope = app.active_designator_scope();
    let path = app.document_state.active_path.clone();
    let mut hits = app
        .document_state
        .active_engine()
        .map(|engine| signex_engine::scan_sheet(engine.document(), &query, &scope))
        .unwrap_or_default();
    // With no placement known, a designator hit would write the shared
    // reference of a sheet that may be placed more than once (#2021).
    if let Some(why) = path
        .as_deref()
        .filter(|_| scope.placements.is_empty())
        .and_then(|p| app.designator_write_refusal(p))
    {
        let before = hits.len();
        hits.retain(|hit| hit.kind != signex_engine::FindKind::Designator);
        // Once per sheet until the Find state resets, not per keystroke;
        // a search that filtered nothing does not use up the warning.
        if hits.len() != before
            && path
                .as_ref()
                .is_some_and(|p| app.ui_state.find_replace.skips_reported.insert(p.clone()))
        {
            crate::diagnostics::log_warning(format!(
                "Find/Replace skipped this sheet's designators: {why}."
            ));
        }
    }
    let matches: Vec<FindMatch> =
        hits.into_iter()
            .map(|hit| {
                let placement_label = app.document_state.active_engine().and_then(|engine| {
                    signex_engine::value_part_name(engine.document(), &hit, &scope)
                });
                FindMatch {
                    sheet: path.clone(),
                    hit,
                    placement_label,
                }
            })
            .collect();

    app.ui_state.find_replace.selected_index = if matches.is_empty() {
        None
    } else {
        Some(
            app.ui_state
                .find_replace
                .selected_index
                .unwrap_or(0)
                .min(matches.len() - 1),
        )
    };
    app.ui_state.find_replace.matches = matches;

    if let Some(index) = app.ui_state.find_replace.selected_index {
        app.select_find_result(index);
    }
}
