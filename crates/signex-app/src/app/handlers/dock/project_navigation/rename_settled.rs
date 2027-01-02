//! Rename of a sheet re-points the sheets that place it, so it looks for them
//! once the project is of one state (#4445). A sheet of another open project
//! that places it refuses the rename, so those are waited for too. Nothing has
//! moved until then: every check and the plan run after the wait. Once it
//! runs, the path operation it registers keeps a branch switch from starting.

use iced::Task;
use signex_i18n::{RenderTranslatable as _, Translatable};

use crate::app::command::queries::{Purpose, ReadHold, SettledWork};
use crate::app::state::file_rename::RenameQuestion;
use crate::app::{Message, RenameDialogState, Signex};

/// Rename was pressed in the dialog. A rename of a sheet waits first while a
/// project with sheets changes; any other runs now.
pub(crate) fn submit_rename(app: &mut Signex) -> Task<Message> {
    let asked = (app.ui_state.rename_dialog.as_deref()).map(RenameDialogState::question);
    let read = (asked.as_ref()).and_then(|asked| app.document_state.rename_waits_for(asked));
    let (Some(asked), Some(read)) = (asked, read) else {
        return app.handle_rename_submit();
    };
    app.start_settled(read, Box::new(SheetRename { asked }))
}

/// The rename as the person asked for it.
struct SheetRename {
    asked: RenameQuestion,
}

impl SheetRename {
    /// Whether the dialog still asks for it: closed, opened for another file
    /// or given another name, it takes the rename back.
    fn is_still_asked(&self, app: &Signex) -> bool {
        let dialog = app.ui_state.rename_dialog.as_deref();
        dialog.is_some_and(|now| self.asked.is_still(&now.question()))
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
        app.handle_rename_submit()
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
