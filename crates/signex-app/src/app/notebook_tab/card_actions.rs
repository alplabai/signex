//! The card actions that act on the notebook tab itself (#3094, mockup
//! row 196): Show in source moves the cursor to the reference's first use
//! in the notebook file, switching Preview to Split (question 19); Update
//! all updates every renamed reference in the tab's text, listing each
//! change in Messages, and closes the card it was pressed on. The other
//! actions go to the references slice, as they do from the schematic.

use iced::Task;
use signex_i18n::{ids, t};
use signex_notebook::{NotebookDocument, Reference, plan_update_all, references};

use super::open::MAIN_FILE;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// The 1-based file line of `reference`'s first use in the notebook file
/// as typed now.
pub(super) fn first_use(doc: &NotebookDocument, reference: &Reference) -> Option<u32> {
    use_lines(doc, reference).first().copied()
}

/// The 1-based file lines of every use of `reference` in the notebook file
/// as typed now, in source order.
pub(super) fn use_lines(doc: &NotebookDocument, reference: &Reference) -> Vec<u32> {
    let sources = doc.compile_sources();
    let Some(main) = sources.get(MAIN_FILE) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(main).into_owned();
    references(&text)
        .into_iter()
        .filter(|at| &at.reference == reference)
        .map(|at| at.line)
        .collect()
}

impl Signex {
    /// Show in source: the cursor goes to the first use of `reference`, and
    /// the preview follows it. A reference the text no longer makes is
    /// said in Messages.
    pub(super) fn notebook_show_in_source(
        &mut self,
        id: ProjectId,
        reference: &Reference,
    ) -> Task<Message> {
        notebook_show_in_source(self, id, reference)
    }

    /// Update all on a stale card: each stale reference and what happens
    /// to it is said in Messages, the renamed ones are updated in the
    /// tab's text (written on Save) and the card closes.
    pub(super) fn notebook_update_all_stale(&mut self, id: ProjectId) -> Task<Message> {
        notebook_update_all_stale(self, id)
    }
}

fn notebook_show_in_source(
    app: &mut Signex,
    id: ProjectId,
    reference: &Reference,
) -> Task<Message> {
    let line = app
        .document_state
        .notebooks
        .get(&id)
        .and_then(|doc| first_use(doc, reference));
    let Some(line) = line else {
        let why = t!(
            app.ui_state.i18n, ids::NOTEBOOK_TAB_CMD_NOT_FOUND,
            "what" => reference.name()
        );
        crate::diagnostics::log_info(why.into_string());
        return Task::none();
    };
    app.notebook_line_picked(id, line);
    app.notebook_follow_cursor(id)
}

fn notebook_update_all_stale(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let Some(report) = app.notebook_references_report(id).cloned() else {
        return Task::none();
    };
    for planned in plan_update_all(&report) {
        let line = match &planned.fix {
            Some(signex_notebook::Fix::UpdateTo { to }) => t!(
                app.ui_state.i18n, ids::NOTEBOOK_REF_UPDATE_ALL_RENAMED,
                "old" => planned.reference.name(), "new" => to.name()
            ),
            _ => t!(
                app.ui_state.i18n, ids::NOTEBOOK_REF_UPDATE_ALL_LEFT,
                "name" => planned.reference.name()
            ),
        };
        crate::diagnostics::log_info(line.into_string());
    }
    match app.apply_update_all(MAIN_FILE, &report) {
        Ok((changed, task)) => {
            let done = t!(app.ui_state.i18n, ids::NOTEBOOK_REF_UPDATE_ALL_DONE, "count" => changed);
            crate::diagnostics::log_info(done.into_string());
            if let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) {
                tab.card = None;
                tab.preview.card_anchor = None;
            }
            task
        }
        Err(why) => {
            crate::diagnostics::log_info(why);
            Task::none()
        }
    }
}
