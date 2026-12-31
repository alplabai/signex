//! Find / Replace: the message router. Scanning is in `scan`, writing in
//! `replace`, result selection in `navigate`.

mod navigate;
mod project_replace;
mod project_scan;
mod replace;
mod scan;

#[cfg(test)]
mod replace_all_tests;
#[cfg(test)]
mod replace_behaviour_tests;
#[cfg(test)]
mod replace_discard_tests;
#[cfg(test)]
mod tests;

use iced::Task;

use super::super::*;

impl Signex {
    pub(crate) fn handle_find_replace_open_requested(
        &mut self,
        replace_mode: bool,
    ) -> Task<Message> {
        handle_find_replace_open_requested(self, replace_mode)
    }

    /// F3 / Shift+F3 pressed in `window` (the main window included). The Find
    /// dialog renders only in its owner, so taking the search over moves an
    /// open dialog from the window that had it to this one. A Sheet-scope search belongs to the
    /// window it was opened in; a press in any other window takes it over
    /// without opening the dialog, the way Find Next in the main window
    /// searches the sheet with the last query while the dialog is closed.
    /// A Project-scope list is not tied to a sheet, so it is stepped as it
    /// is (a hit on another sheet opens on the main window).
    pub(crate) fn step_find_in_window(
        &mut self,
        window: iced::window::Id,
        step: Message,
    ) -> Task<Message> {
        step_find_in_window(self, window, step)
    }

    /// A Find message acts on the sheet of the window the dialog was opened
    /// in: it runs in that window's swap. A project scan answer holds no
    /// sheet, so it stays on the main window; a project replace answer applies
    /// in the window's swap (its project, its visible sheet) while it is open.
    pub(crate) fn handle_find_replace_message(
        &mut self,
        msg: crate::find_replace::FindReplaceMsg,
    ) -> Task<Message> {
        handle_find_replace_message(self, msg)
    }

    fn handle_find_replace_message_here(
        &mut self,
        msg: crate::find_replace::FindReplaceMsg,
    ) -> Task<Message> {
        handle_find_replace_message_here(self, msg)
    }

    /// Match case, Whole word or Regex was flipped: the old include boxes
    /// belonged to another set of results, so they reset, and the search
    /// runs again (#2525).
    fn change_match_options(
        &mut self,
        change: impl FnOnce(&mut signex_engine::MatchOptions),
    ) -> Task<Message> {
        change_match_options(self, change)
    }
}

fn handle_find_replace_open_requested(app: &mut Signex, replace_mode: bool) -> Task<Message> {
    // Opened from an undocked window (its swap is on), Find searches that
    // window's sheet; a list read from another window's sheet is dropped.
    let window = app.interaction_state.acting_window;
    let find = &mut app.ui_state.find_replace;
    if find.window != window {
        find.matches.clear();
        find.excluded.clear();
        find.selected_index = None;
        find.window = window;
    }
    find.open = true;
    find.replace_mode = replace_mode;
    app.interaction_state.context_menu = None;
    app.ui_state.panel_list_open = false;
    app.ui_state.find_replace.skips_reported.clear();
    app.refresh_find_matches()
}

fn step_find_in_window(app: &mut Signex, window: iced::window::Id, step: Message) -> Task<Message> {
    let owner = app.overlay_owner(window);
    let find = &mut app.ui_state.find_replace;
    if find.window != owner && find.scope == crate::find_replace::FindScope::Sheet {
        find.matches.clear();
        find.selected_index = None;
        find.skips_reported.clear();
        find.window = owner;
    }
    app.dispatch_update(step)
}

fn handle_find_replace_message(
    app: &mut Signex,
    msg: crate::find_replace::FindReplaceMsg,
) -> Task<Message> {
    use crate::find_replace::FindReplaceMsg;
    let Some(window) = app.ui_state.find_replace.window else {
        return app.handle_find_replace_message_here(msg);
    };
    if matches!(
        msg,
        FindReplaceMsg::ProjectScanFinished { .. } | FindReplaceMsg::Close
    ) {
        return app.handle_find_replace_message_here(msg);
    }
    // A replace answer for a window that has closed is stale (closing
    // superseded the job): its generation check drops it quietly.
    if !app.is_document_window(window)
        && matches!(msg, FindReplaceMsg::ProjectReplacePrepared { .. })
    {
        return app.handle_find_replace_message_here(msg);
    }
    if !app.is_document_window(window) {
        crate::diagnostics::log_warning(
            "Find was dropped: the window it searches has closed; open Find again.",
        );
        return Task::none();
    }
    app.run_in_window_document(window, |app| app.handle_find_replace_message_here(msg))
}

fn handle_find_replace_message_here(
    app: &mut Signex,
    msg: crate::find_replace::FindReplaceMsg,
) -> Task<Message> {
    use crate::find_replace::FindReplaceMsg;

    match msg {
        FindReplaceMsg::Close => {
            app.ui_state.find_replace.open = false;
            // A scan that lands after Close has nobody to show it to, and
            // a replace still reading the disk must not apply unseen.
            app.cancel_replace_job("Find was closed");
        }
        FindReplaceMsg::QueryChanged(query) => {
            let find = &mut app.ui_state.find_replace;
            find.query = query;
            find.excluded.clear();
            return app.refresh_find_matches();
        }
        FindReplaceMsg::ScopeChanged(scope) => {
            let find = &mut app.ui_state.find_replace;
            if find.scope != scope {
                find.scope = scope;
                find.skips_reported.clear();
                find.skipped_note = None;
                find.matches.clear();
                find.excluded.clear();
                find.selected_index = None;
            }
            return app.refresh_find_matches();
        }
        FindReplaceMsg::ModeChanged(replace_mode) => {
            app.ui_state.find_replace.replace_mode = replace_mode;
        }
        FindReplaceMsg::MatchCaseToggled => {
            return app.change_match_options(|o| o.match_case = !o.match_case);
        }
        FindReplaceMsg::WholeWordToggled => {
            return app.change_match_options(|o| o.whole_word = !o.whole_word);
        }
        FindReplaceMsg::RegexToggled => {
            return app.change_match_options(|o| o.regex = !o.regex);
        }
        FindReplaceMsg::ResultIncludeToggled(key) => {
            app.ui_state.find_replace.toggle_included(key);
        }
        FindReplaceMsg::ProjectReplacePrepared { generation, result } => {
            return app.apply_project_replace(generation, &result);
        }
        FindReplaceMsg::ProjectScanFinished { generation, result } => {
            app.apply_project_scan(generation, &result);
        }
        FindReplaceMsg::ReplacementChanged(value) => {
            app.ui_state.find_replace.replacement = value;
        }
        FindReplaceMsg::SelectResult(index) => return app.focus_find_result(index),
        FindReplaceMsg::NextRequested => return app.step_find_result(true),
        FindReplaceMsg::PreviousRequested => return app.step_find_result(false),
        FindReplaceMsg::ReplaceCurrent => return app.replace_current_find_match(),
        FindReplaceMsg::ReplaceAll => return app.replace_all_find_matches(),
    }

    Task::none()
}

fn change_match_options(
    app: &mut Signex,
    change: impl FnOnce(&mut signex_engine::MatchOptions),
) -> Task<Message> {
    let find = &mut app.ui_state.find_replace;
    change(&mut find.options);
    find.excluded.clear();
    app.refresh_find_matches()
}
