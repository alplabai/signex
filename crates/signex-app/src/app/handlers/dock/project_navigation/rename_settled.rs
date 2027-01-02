//! Rename of a sheet re-points the sheets that place it, so it looks for them
//! once the project is of one state (#4445). A sheet of another open project
//! that places it refuses the rename, so those are waited for too. Nothing has
//! moved until then: every check and the plan run after the wait. Once it
//! runs, the path operation it registers keeps a branch switch from starting.

use iced::Task;
use signex_i18n::{RenderTranslatable as _, Translatable};

use crate::app::agent::Origin;
use crate::app::command::queries::{Purpose, ReadHold, SettledWork};
use crate::app::state::reads::{ProjectReads, WholeRead};
use crate::app::{Message, RenameDialogState, Signex};

/// Rename was pressed in the dialog. A rename of a sheet waits first while a
/// project with sheets changes; any other runs now.
pub(crate) fn submit_rename(app: &mut Signex) -> Task<Message> {
    let asked = app.ui_state.rename_dialog.as_deref().cloned();
    let read = asked.as_ref().and_then(|dialog| sheets_of(app, dialog));
    let (Some(asked), Some(read)) = (asked, read) else {
        return app.handle_rename_submit();
    };
    let rename = SheetRename {
        asked,
        origin: app.agent.origin.clone(),
        serving: app.agent.serving,
    };
    app.start_settled(read, Box::new(rename))
}

/// The sheets of the project whose sheet `dialog` renames; `None` when it
/// renames no sheet of an open project.
fn sheets_of(app: &Signex, dialog: &RenameDialogState) -> Option<WholeRead> {
    let is_sheet = crate::app::file_extension::has_extension(&dialog.target_path, "snxsch");
    if dialog.is_project_rename || !is_sheet {
        return None;
    }
    let docs = &app.document_state;
    let project = match dialog.project_id {
        Some(id) => docs.project_by_id(id)?,
        None => docs.projects.get(*dialog.tree_path.first()?)?,
    };
    Some(WholeRead::of_project(project, ProjectReads::Sheets))
}

/// The rename as it was asked, and who asked for it.
struct SheetRename {
    asked: RenameDialogState,
    origin: Origin,
    serving: bool,
}

impl SheetRename {
    /// Whether the dialog still asks for it: closed, opened for another file
    /// or given another name, it takes the rename back.
    fn is_still_asked(&self, app: &Signex) -> bool {
        let dialog = app.ui_state.rename_dialog.as_ref();
        dialog.is_some_and(|now| {
            now.target_path == self.asked.target_path
                && now.project_id == self.asked.project_id
                && now.is_project_rename == self.asked.is_project_rename
                && now.buffer == self.asked.buffer
        })
    }
}

impl SettledWork for SheetRename {
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message> {
        if !self.is_still_asked(app) {
            return Task::none();
        }
        if let Some(read) = app.document_state.unsettled_sheets() {
            let hold = hold.also_of(&app.document_state, read);
            return app.start_again_settled(hold, self);
        }
        app.as_asked(self.origin, self.serving, Signex::handle_rename_submit)
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        if self.is_still_asked(app) {
            let why = why.render_en_us();
            app.set_rename_error(&why);
            crate::diagnostics::log_worded_warning(format!("Rename refused: {why}"));
        }
        Task::none()
    }

    fn purpose(&self) -> Purpose {
        Purpose::Change
    }
}
