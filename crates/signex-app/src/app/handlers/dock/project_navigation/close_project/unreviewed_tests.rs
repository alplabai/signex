//! Close Project asks the extensions about unreviewed work (#3897): with
//! none objecting it closes as before; an objection opens the prompt on its
//! reason, where Review, Close anyway and Cancel each do what they say; an
//! extension that panics or answers too late is ignored and the project
//! closes.

use iced::Task;

use crate::app::contracts::{SaveAllNext, SaveAllSettle};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, ProjectCloseChoice, ProjectId, Signex};
use crate::extension::ClosedAnyway;
use crate::extension::close_check::CloseTarget;
use crate::extension::close_check_tests::{
    Answer, HOLDER, REASON, Shared, budget_for, holder, holder_and_quiet,
};
use crate::task_driver::TaskDriver;

/// A workspace with one project and one holder answering `answer`; a slow
/// answer is over the budget, any other within it ([`budget_for`]).
fn project_app(dir: &std::path::Path, answer: Answer) -> (Signex, ProjectId, Shared) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let (host, log) = holder(answer);
    app.install_extensions(host);
    app.extensions.close_check.budget = budget_for(answer);
    let id = app.document_state.projects[0].id;
    (app, id, log)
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

#[test]
fn with_no_extension_objecting_the_project_closes_as_before() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, id, log) = project_app(dir.path(), Answer::Nothing);

    let _ = close(&mut app, id);

    assert_eq!(log.lock().expect("log").asked, vec!["ProjectA".to_owned()]);
    assert!(app.ui_state.project_close_confirm.is_none(), "no prompt");
    assert!(!is_open(&app, id), "the project closed");
}

#[test]
fn an_objection_opens_the_close_prompt_on_its_reason() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, id, _log) = project_app(dir.path(), Answer::Holds);

    let _ = close(&mut app, id);

    assert!(
        app.ui_state.project_close_confirm.is_some(),
        "the prompt is up"
    );
    assert_eq!(listed(&app, id), vec![(HOLDER.into(), REASON.into())]);
    assert!(is_open(&app, id), "an objection never closes by itself");
}

#[test]
fn review_keeps_the_project_open_and_asks_the_extension_to_show_its_work() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, id, log) = project_app(dir.path(), Answer::Holds);
    let _ = close(&mut app, id);

    let review = app.handle_project_close_confirm(ProjectCloseChoice::Review);
    TaskDriver::new()
        .settle(&mut app, review)
        .expect("Review settled");

    assert!(
        app.ui_state.project_close_confirm.is_none(),
        "the prompt closed"
    );
    assert!(listed(&app, id).is_empty());
    assert!(is_open(&app, id), "Review does not close");
    let reviewed = &log.lock().expect("log").reviewed;
    assert_eq!(reviewed.len(), 1, "{reviewed:?}");
    assert_eq!(reviewed[0].reason, REASON);
    assert!(!reviewed[0].quitting);
}

#[test]
fn close_anyway_closes_although_the_extension_still_holds_its_work() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, id, log) = project_app(dir.path(), Answer::Holds);
    let _ = close(&mut app, id);

    let _ = app.handle_project_close_confirm(ProjectCloseChoice::CloseAnyway);

    assert!(!is_open(&app, id), "Close anyway always closes");
    assert!(app.ui_state.project_close_confirm.is_none());
    assert!(log.lock().expect("log").reviewed.is_empty());
}

/// What a Close anyway notice for the workspace's one project says.
fn told_of(app: &Signex) -> Vec<(String, ClosedAnyway)> {
    let project = &app.document_state.projects[0];
    let closing = ClosedAnyway::Project {
        name: project.data.name.clone(),
        folder: project.dir().to_path_buf(),
    };
    vec![(REASON.to_owned(), closing)]
}

/// #4206: Close anyway on Close Project tells the extension it listed,
/// once, as the project is removed, naming the project and its folder.
/// One that held nothing is told nothing.
#[test]
fn close_anyway_on_close_project_tells_each_listed_extension_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let (host, log, quiet_log) = holder_and_quiet(Answer::Holds);
    app.install_extensions(host);
    app.extensions.close_check.budget = budget_for(Answer::Holds);
    let id = app.document_state.projects[0].id;
    let told = told_of(&app);
    let _ = close(&mut app, id);
    assert_eq!(
        listed(&app, id),
        vec![(HOLDER.to_owned(), REASON.to_owned())]
    );

    let _ = app.handle_project_close_confirm(ProjectCloseChoice::CloseAnyway);

    assert!(!is_open(&app, id), "Close anyway always closes");
    let log = log.lock().expect("log");
    assert_eq!(log.closed_anyway, told);
    assert!(log.reviewed.is_empty());
    let quiet = quiet_log.lock().expect("log");
    assert!(quiet.closed_anyway.is_empty() && quiet.reviewed.is_empty());
}

/// #4206: Review and Cancel on the Close Project prompt send no notice.
#[test]
fn review_and_cancel_on_close_project_send_no_close_anyway_notice() {
    for choice in [ProjectCloseChoice::Review, ProjectCloseChoice::Cancel] {
        let dir = tempfile::tempdir().expect("tempdir");
        let (mut app, id, log) = project_app(dir.path(), Answer::Holds);
        let _ = close(&mut app, id);

        let answer = app.handle_project_close_confirm(choice);
        TaskDriver::new()
            .settle(&mut app, answer)
            .expect("the choice settled");

        assert!(is_open(&app, id), "{choice:?} does not close");
        assert!(
            log.lock().expect("log").closed_anyway.is_empty(),
            "{choice:?}"
        );
    }
}

/// #4206: the project was still open when Close anyway was pressed, so a
/// Cancel on the unsaved stage after it tells nobody; Discard All there
/// closes it, and the extension is told once.
#[test]
fn close_anyway_then_the_unsaved_stage_tells_only_when_the_project_goes() {
    for (choice, closes) in [
        (ProjectCloseChoice::Cancel, false),
        (ProjectCloseChoice::DiscardAll, true),
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        let (mut app, id, log) = project_app(dir.path(), Answer::Holds);
        let told = told_of(&app);
        let settings = app.document_state.projects[0].path.clone();
        app.document_state.mark_document_dirty(&settings);
        let _ = close(&mut app, id);
        let _ = app.handle_project_close_confirm(ProjectCloseChoice::CloseAnyway);
        let confirm = app.ui_state.project_close_confirm.as_ref();
        assert!(confirm.is_some(), "fixture: the unsaved prompt is up");
        assert!(log.lock().expect("log").closed_anyway.is_empty(), "not yet");

        let _ = app.handle_project_close_confirm(choice);

        assert_eq!(is_open(&app, id), !closes, "{choice:?}");
        let expected = if closes { told } else { Vec::new() };
        assert_eq!(
            log.lock().expect("log").closed_anyway,
            expected,
            "{choice:?}"
        );
    }
}

/// Close anyway waives the extensions, not the unsaved edits: those are
/// asked about next, in the same prompt.
#[test]
fn close_anyway_with_unsaved_settings_asks_about_them_next() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, id, _log) = project_app(dir.path(), Answer::Holds);
    let settings = app.document_state.projects[0].path.clone();
    app.document_state.mark_document_dirty(&settings);
    let _ = close(&mut app, id);
    assert_eq!(listed(&app, id).len(), 1, "fixture: the extension stage");

    let _ = app.handle_project_close_confirm(ProjectCloseChoice::CloseAnyway);

    let confirm = app.ui_state.project_close_confirm.as_ref();
    assert!(
        confirm.is_some_and(|c| c.dirty_paths.contains(&settings)),
        "the unsaved prompt is up"
    );
    assert!(
        listed(&app, id).is_empty(),
        "the reasons are not asked again"
    );
    assert!(is_open(&app, id));
}

/// #4206: a Save All after Close anyway that fails keeps the project open
/// and drops the notice it owed, so a later close of the project (a branch
/// switch reopening it closes it directly) does not send it.
#[test]
fn a_failed_save_all_after_close_anyway_drops_the_notice() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, id, log) = project_app(dir.path(), Answer::Holds);
    let settings = app.document_state.projects[0].path.clone();
    app.document_state.mark_document_dirty(&settings);
    let _ = close(&mut app, id);
    let _ = app.handle_project_close_confirm(ProjectCloseChoice::CloseAnyway);
    assert!(
        app.ui_state.project_close_confirm.is_some(),
        "fixture: unsaved"
    );

    let refs = app.resolve_sheet_refs_blocking().expect("refs");
    let failed = SaveAllSettle {
        next: SaveAllNext::CloseProject {
            project_id: id,
            sheet_refs: refs.clone(),
            kept_paths: Vec::new(),
        },
        items: 1,
        paths: Vec::new(),
        failed: vec![(settings.display().to_string(), "disk full".to_owned())],
        rows: Vec::new(),
        batch: 0,
        case_variants: Vec::new(),
        stopped: Vec::new(),
    };
    let _ = app.handle_save_all_settled(failed);
    assert!(
        is_open(&app, id),
        "a failed Save All keeps the project open"
    );

    let _ = app.execute_close_project(id, &refs, &[]);
    assert!(!is_open(&app, id), "fixture: closed directly");
    assert!(log.lock().expect("log").closed_anyway.is_empty());
}

/// The waiver names the extension, not its reason: a reason that changes
/// on every ask still closes on one Close anyway.
#[test]
fn close_anyway_closes_although_the_reason_changes_on_every_ask() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, id, _log) = project_app(dir.path(), Answer::Counts);
    let _ = close(&mut app, id);
    assert_eq!(listed(&app, id).len(), 1, "fixture: the extension stage");

    let _ = app.handle_project_close_confirm(ProjectCloseChoice::CloseAnyway);

    assert!(!is_open(&app, id), "Close anyway always closes");
}

/// The detached Close Project prompt's window vanishing is a Cancel: the
/// waiver goes with it, so the gate asks the extension again.
#[test]
fn a_vanished_close_prompt_leaves_no_waiver() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, id, _log) = project_app(dir.path(), Answer::Holds);
    let settings = app.document_state.projects[0].path.clone();
    app.document_state.mark_document_dirty(&settings);
    let _ = close(&mut app, id);
    let _ = app.handle_project_close_confirm(ProjectCloseChoice::CloseAnyway);
    assert!(
        listed(&app, id).is_empty(),
        "fixture: the reason was waived"
    );

    app.project_close_prompt_vanished();
    assert!(app.ui_state.project_close_confirm.is_none());

    let _ = close(&mut app, id);
    assert_eq!(listed(&app, id), vec![(HOLDER.into(), REASON.into())]);
}

#[test]
fn cancel_keeps_the_project_open_and_the_next_close_asks_again() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, id, log) = project_app(dir.path(), Answer::Holds);
    let _ = close(&mut app, id);

    let _ = app.handle_project_close_confirm(ProjectCloseChoice::Cancel);

    assert!(
        app.ui_state.project_close_confirm.is_none(),
        "the prompt closed"
    );
    assert!(is_open(&app, id), "Cancel does not close");
    assert!(log.lock().expect("log").reviewed.is_empty());

    let _ = close(&mut app, id);
    assert_eq!(listed(&app, id), vec![(HOLDER.into(), REASON.into())]);
}

/// The stage offers no save or discard: a forced one leaves it up.
#[test]
fn a_save_or_discard_sent_to_the_extension_stage_leaves_it_up() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, id, _log) = project_app(dir.path(), Answer::Holds);
    let _ = close(&mut app, id);

    for choice in [ProjectCloseChoice::SaveAll, ProjectCloseChoice::DiscardAll] {
        let _ = app.handle_project_close_confirm(choice);
        assert!(app.ui_state.project_close_confirm.is_some(), "{choice:?}");
        assert_eq!(listed(&app, id).len(), 1, "{choice:?}");
    }
    assert!(is_open(&app, id));
}

#[test]
fn an_extension_that_panics_is_ignored_and_the_project_closes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, id, log) = project_app(dir.path(), Answer::Panics);

    let _ = close(&mut app, id);

    assert_eq!(log.lock().expect("log").asked.len(), 1, "it was asked");
    assert!(app.ui_state.project_close_confirm.is_none(), "no prompt");
    assert!(!is_open(&app, id), "the project closed");
}

#[test]
fn an_answer_past_the_budget_is_ignored_and_the_project_closes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, id, log) = project_app(dir.path(), Answer::Slow);

    let _ = close(&mut app, id);

    assert_eq!(log.lock().expect("log").asked.len(), 1, "it was asked");
    assert!(app.ui_state.project_close_confirm.is_none(), "no prompt");
    assert!(!is_open(&app, id), "the project closed");
}
