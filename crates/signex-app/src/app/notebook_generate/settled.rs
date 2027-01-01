//! The design report is of one state of its project (#4445): a run of the
//! dialog or of Regenerate waits while the project changes under a branch
//! switch, and what a run made from a project that changed since is neither
//! kept nor written; the run starts again.

use std::path::Path;

use iced::Task;
use signex_i18n::{RenderTranslatable as _, Translatable};

use super::update::{not_generated, not_open};
use super::{GenerateFinished, GenerateRequest};
use crate::app::command::queries::{ReadHold, SettledWork};
use crate::app::state::reads::{ProjectReads, WholeRead};
use crate::app::{Message, Signex};

/// A run of the window.
struct WindowRun {
    request: GenerateRequest,
}

impl SettledWork for WindowRun {
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message> {
        let request = self.request;
        app.start_notebook_generate(request.clone(), None, Some(hold))
            .unwrap_or_else(|why| not_generated(app, request, why))
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        not_generated(app, self.request, why.render_en_us())
    }
}

/// Run `request` for the window once its project is of one state. The dialog
/// or the tab that asked is marked as running before, and shows why when
/// there is no report.
pub(super) fn start(app: &mut Signex, request: GenerateRequest) -> Task<Message> {
    let project: &Path = &request.project;
    let mut open = app.document_state.projects.iter();
    let Some(open) = open.find(|open| open.path == project) else {
        let why = not_open(project);
        return not_generated(app, request, why);
    };
    let read = WholeRead::of_project(open, ProjectReads::SheetsAndBoards);
    app.start_settled(read, Box::new(WindowRun { request }))
}

/// The task that runs `finished` again when its project changed since it
/// started, `None` when what it made counts.
pub(super) fn made_again(app: &mut Signex, finished: &GenerateFinished) -> Option<Task<Message>> {
    if let Some(waiting) = &finished.waiting {
        return app.read_again_if_changed(waiting.ticket);
    }
    let hold = (finished.hold.clone()).filter(|hold| !hold.holds(&app.document_state))?;
    let request = finished.request.clone();
    Some(app.start_again_settled(hold, Box::new(WindowRun { request })))
}
