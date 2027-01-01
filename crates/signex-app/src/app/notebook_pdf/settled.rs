//! The notebook PDF is of one state of its project (#4445): the dialog's
//! export waits while the project changes under a branch switch, and a PDF
//! made from what changed since is made again and not written.

use iced::Task;
use signex_i18n::{RenderTranslatable as _, Translatable};

use super::dialog::export_result_record;
use super::{BuildRequest, jobs};
use crate::app::command::queries::{ReadHold, SettledWork};
use crate::app::state::reads::{ProjectReads, WholeRead};
use crate::app::{Message, ProjectId, Signex};

/// The dialog's export.
struct DialogPdf {
    request: BuildRequest,
}

impl SettledWork for DialogPdf {
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message> {
        let mut request = self.request;
        let project = hold.project(&app.document_state).map(|project| project.id);
        request.hold = Some(hold);
        build(app, request, project)
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        app.notebook_pdf_failed(self.request, why.render_en_us(), true)
    }
}

/// Make the PDF of `request` for the open project `id`, off the update
/// thread.
fn build(app: &mut Signex, request: BuildRequest, id: Option<ProjectId>) -> Task<Message> {
    let design = id.and_then(|id| app.notebook_design_inputs(id));
    let record = export_result_record(app, &request);
    jobs::build_task(request, design, record)
}

/// Make the PDF the dialog asked for, once its project is of one state. The
/// dialog outlives the project's closing, and then the notebook's own files
/// are all there is to read.
pub(super) fn start(app: &mut Signex, request: BuildRequest, project: ProjectId) -> Task<Message> {
    let open = (app.document_state.projects.iter())
        .find(|open| open.id == project || open.dir() == request.project_dir);
    let Some(open) = open else {
        return build(app, request, None);
    };
    let read = WholeRead::of_project(open, ProjectReads::SheetsAndBoards);
    app.start_settled(read, Box::new(DialogPdf { request }))
}

/// Before the PDF of `request` is written: the task that makes it again when
/// the project changed while it was made, `None` when it may be written.
pub(super) fn made_again(app: &mut Signex, request: &BuildRequest) -> Option<Task<Message>> {
    if let Some(waiting) = &request.waiting {
        return app.read_again_if_changed(waiting.ticket);
    }
    let hold = (request.hold.clone()).filter(|hold| !hold.holds(&app.document_state))?;
    let request = request.clone();
    Some(app.start_again_settled(hold, Box::new(DialogPdf { request })))
}
