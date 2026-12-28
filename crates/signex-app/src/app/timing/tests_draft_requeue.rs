//! #3579 re-review: the queue of requests waiting on a card. A branch switch
//! it resumes holds the rest until its checkout ends, a held-drafts card
//! another card replaced comes back, and a waiting Remove resumes only on
//! its own dialog.

use std::path::{Path, PathBuf};

use signex_vcs::change::BranchTarget;

use super::HeldDraftsWait;
use super::tests_draft::{
    TYPED, app_with_diagram, diagram_id, send, sheet_with_diagram, type_source,
};
use super::tests_draft_agent::{empty_sheet, project_with, project_with_diagram, select};
use super::tests_draft_close::refuse_the_draft_on;
use crate::app::contracts::CommitWaitMsg;
use crate::app::project_git::{SwitchRequest, SwitchSurface};
use crate::app::state::{ErrorNotice, NoticeAction, QuitWaitUnsaved};
use crate::app::{
    Message, OverlayMsg, ProjectMsg, RemoveChoice, RemoveDialogState, RemoveMsg, Signex, WindowMsg,
};

/// A File Changed on Disk card waiting on its choice, set as a task's
/// result sets it: straight over whatever card is up.
fn disk_changed_card(app: &mut Signex, dir: &Path) {
    let mut card = ErrorNotice::new(
        signex_i18n::ids::NOTICE_DISK_CHANGED_TITLE,
        signex_i18n::ids::NOTICE_DISK_CHANGED_TITLE,
    );
    card.action = Some(NoticeAction::DiskChanged {
        path: dir.join("elsewhere.snxsch"),
        drift: crate::persist::DiskDrift::Changed,
    });
    app.document_view.error_notice = Some(card);
}

fn held_card_names(app: &Signex, sheet: &Path) -> bool {
    let Some(notice) = app.document_view.error_notice.as_ref() else {
        return false;
    };
    let held = matches!(notice.action, Some(NoticeAction::HeldTimingDrafts { .. }));
    let name = sheet.file_name().expect("a file name").to_string_lossy();
    held && notice.detail_line_en_us().contains(&*name)
}

/// Item 2: a resumed branch switch that starts its checkout holds the rest
/// of the queue, which would otherwise run during the checkout.
#[test]
fn a_resumed_branch_switch_holds_the_rest_of_the_queue() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _path) = project_with_diagram(dir.path());
    let project = &app.document_state.projects[0];
    let (id, root) = (project.id, project.dir().to_path_buf());
    let request = SwitchRequest {
        surface: SwitchSurface::ProjectTab(id),
        root,
        target: BranchTarget::Local("other".into()),
    };
    let queue = &mut app.ui_state.timing.waiting_held;
    queue.push_back(HeldDraftsWait::BranchSwitch(Box::new(request)));
    queue.push_back(HeldDraftsWait::Project(id));
    drop(app.resume_held_drafts_wait());
    assert!(
        app.document_state.branch_switch.is_some(),
        "the switch started"
    );
    let waiting = &app.ui_state.timing.waiting_held;
    assert_eq!(waiting.len(), 1, "Close Project waits for the checkout");
}

/// Item 3: a quit's held-drafts card that another card replaced (a task's
/// result) comes back once that card is answered.
#[test]
fn a_replaced_held_card_comes_back() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    send(&mut app, Message::Window(WindowMsg::CloseMainWindow));
    assert!(held_card_names(&app, &path), "the quit asks");
    disk_changed_card(&mut app, dir.path());
    send(&mut app, Message::Overlay(OverlayMsg::DismissErrorNotice));
    assert!(held_card_names(&app, &path), "the quit's card is back");
}

/// A draft its sheet refused while a quit waited for the project commits
/// asks when the wait ends, as in any quit (#4291).
#[test]
fn a_draft_held_while_a_quit_waits_asks_before_exit() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    app.ui_state.main_window_opened = true;
    app.ui_state.quit_wait_unsaved = Some(QuitWaitUnsaved::default());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);

    let ended = CommitWaitMsg::QuitCommitsEnded;
    send(&mut app, Message::Project(ProjectMsg::CommitWait(ended)));

    assert!(held_card_names(&app, &path), "the quit asks");
}

fn remove_dialog(app: &mut Signex, target: &Path, row: usize) {
    let name = target
        .file_name()
        .expect("a name")
        .to_string_lossy()
        .into_owned();
    app.ui_state.remove_dialog = Some(RemoveDialogState {
        target_path: target.to_path_buf(),
        tree_path: vec![0, row],
        project_id: Some(app.document_state.projects[0].id),
        display_name: name,
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: false,
        choice: None,
    });
}

fn listed(app: &Signex, file: &str) -> bool {
    (app.document_state.projects[0].data.sheets.iter()).any(|sheet| sheet.filename == file)
}

/// Item 6: a waiting Exclude of one sheet does not run on a Remove dialog
/// opened since for another.
#[test]
fn a_waiting_remove_resumes_only_on_its_own_dialog() {
    let dir = tempfile::tempdir().expect("tempdir");
    let sheets = vec![
        ("other.snxsch", empty_sheet()),
        ("main.snxsch", sheet_with_diagram()),
    ];
    let (mut app, paths) = project_with(dir.path(), sheets);
    let (other, path): (PathBuf, PathBuf) = (paths[0].clone(), paths[1].clone());
    select(&mut app, diagram_id());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    disk_changed_card(&mut app, dir.path());
    remove_dialog(&mut app, &path, 1);
    let exclude = RemoveMsg::Confirm(RemoveChoice::ExcludeFromProject);
    send(&mut app, Message::Remove(exclude));
    send(&mut app, Message::Remove(RemoveMsg::Close));
    remove_dialog(&mut app, &other, 0);
    send(&mut app, Message::Overlay(OverlayMsg::DismissErrorNotice));
    assert!(listed(&app, "other.snxsch"), "the other sheet stays");
    assert!(listed(&app, "main.snxsch"), "the sheet stays");
    let open = app.ui_state.remove_dialog.as_ref();
    assert!(
        open.is_some_and(|d| d.target_path == other),
        "its dialog waits"
    );
}
