//! Close Project with the deferred close hook (#4149): the close waits for
//! an owed answer; one that comes in time opens the prompt on its reason,
//! and one that comes after the project went leaves nothing behind.

use iced::Task;

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, ProjectId, Signex};
use crate::extension::UnreviewedWork;
use crate::extension::close_check::CloseTarget;
use crate::extension::close_deferred_tests::{Kept, NAME, REASON, later};
use crate::task_driver::TaskDriver;

type Shared = std::sync::Arc<std::sync::Mutex<Kept>>;

/// A workspace with one project and one extension that answers later.
fn project_app(dir: &std::path::Path) -> (Signex, ProjectId, Shared) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let (host, kept) = later();
    app.install_extensions(host);
    let id = app.document_state.projects[0].id;
    (app, id, kept)
}

/// The close gate, as the sheet-reference read hands it its answer.
fn close(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let refs = app.resolve_sheet_refs_blocking().expect("refs");
    app.handle_close_refs_resolved(id, Ok(refs))
}

fn is_open(app: &Signex, id: ProjectId) -> bool {
    app.document_state.projects.iter().any(|p| p.id == id)
}

fn listed(app: &Signex, id: ProjectId) -> Vec<(String, String)> {
    let shown = app.extensions.close_check.shown(CloseTarget::Project(id));
    shown.map_or_else(Vec::new, |listed| {
        listed
            .iter()
            .map(|o| (o.extension.name().to_owned(), o.reason.clone()))
            .collect()
    })
}

/// Send the kept reply with `work`.
fn answer(kept: &Shared, work: Option<UnreviewedWork>) {
    let reply = kept.lock().expect("kept").reply.take();
    reply.expect("it was asked").send(work);
}

#[test]
fn a_deferred_answer_in_time_opens_the_close_project_prompt_on_its_reason() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, id, kept) = project_app(dir.path());

    let waiting = close(&mut app, id);
    assert!(
        app.ui_state.project_close_confirm.is_none(),
        "the close waits for the answer"
    );
    answer(&kept, Some(UnreviewedWork::new(REASON)));
    TaskDriver::new()
        .settle(&mut app, waiting)
        .expect("the answer settled");

    assert!(
        app.ui_state.project_close_confirm.is_some(),
        "the prompt is up"
    );
    assert_eq!(listed(&app, id), vec![(NAME.into(), REASON.into())]);
    assert!(is_open(&app, id), "an objection never closes by itself");
    assert_eq!(kept.lock().expect("kept").asked, 1, "asked once");
}

#[test]
fn an_answer_after_the_project_went_opens_no_prompt_and_keeps_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, id, kept) = project_app(dir.path());

    let waiting = close(&mut app, id);
    app.document_state.projects.retain(|p| p.id != id);
    answer(&kept, Some(UnreviewedWork::new(REASON)));
    TaskDriver::new()
        .settle(&mut app, waiting)
        .expect("the answer settled");

    assert!(app.ui_state.project_close_confirm.is_none(), "no prompt");
    assert!(listed(&app, id).is_empty());
    assert!(
        !app.extensions
            .close_check
            .has_answered(CloseTarget::Project(id)),
        "the answers kept for the gone project are dropped"
    );
}
