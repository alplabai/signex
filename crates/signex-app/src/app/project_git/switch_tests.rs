//! Mockup rows 35 and 39: one switch for both surfaces, Save and switch, and
//! what a landed switch does to open documents.

use std::path::{Path, PathBuf};

use signex_types::schematic::SchematicSheet;
use signex_vcs::change::{BranchTarget, SwitchRefusal};

use super::{ProjectGitMsg, SwitchBlock, SwitchDone, SwitchRequest, SwitchSurface};
use crate::app::contracts::{SaveAllNext, SaveAllSettle};
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::state::ProjectId;
use crate::app::{FileMsg, Message, ProjectSection, Signex, TabInfo, TabKind};
use crate::dock::DockMessage;
use crate::panels::{PanelMsg, TitleBlockField};

fn app() -> (Signex, ProjectId, PathBuf) {
    let dir = std::env::temp_dir().join(format!("signex-switch-{}", uuid::Uuid::now_v7()));
    let app = app_workspace(&dir.to_string_lossy(), &["a.snxsch"]);
    let id = app.document_state.projects[0].id;
    let root = app.document_state.projects[0].dir().to_path_buf();
    (app, id, root)
}

fn request(id: ProjectId, root: &std::path::Path) -> SwitchRequest {
    SwitchRequest {
        surface: SwitchSurface::ProjectTab(id),
        root: root.to_path_buf(),
        target: BranchTarget::Local("other".into()),
    }
}

fn send(app: &mut Signex, msg: ProjectGitMsg) {
    let _ = app.update(Message::from(msg));
}

/// Both surfaces read one block: a commit running blocks the History panel
/// the way it blocks the Project tab.
#[test]
fn both_surfaces_share_one_block() {
    let (mut app, id, root) = app();
    let commits = &mut app.document_state.version_queue;
    commits.note_running(id, &root, "a.snxsch");
    let _ = app.request_branch_switch(request(id, &root));
    let _ = app.request_branch_switch(SwitchRequest {
        surface: SwitchSurface::History,
        ..request(id, &root)
    });
    assert_eq!(
        app.ui_state.project_git.repo(id).unwrap().block,
        Some(SwitchBlock::WorkRunning)
    );
    assert_eq!(
        app.document_view.history.ui.switch_block,
        Some(SwitchBlock::WorkRunning)
    );
}

#[test]
fn a_differing_project_file_with_edits_offers_save_and_switch() {
    let (mut app, id, root) = app();
    let sheet = root.join("a.snxsch");
    app.document_state.mark_document_dirty(&sheet);
    send(
        &mut app,
        ProjectGitMsg::SwitchChecked {
            request: Box::new(request(id, &root)),
            pick: 0,
            result: Ok(true),
        },
    );
    assert!(app.ui_state.project_git.offers_save_and_switch(id));
}

/// The same project file: the plain notice stays, nothing is offered.
#[test]
fn the_same_project_file_offers_nothing() {
    let (mut app, id, root) = app();
    app.document_state
        .mark_document_dirty(&root.join("a.snxsch"));
    send(
        &mut app,
        ProjectGitMsg::SwitchChecked {
            request: Box::new(request(id, &root)),
            pick: 0,
            result: Ok(false),
        },
    );
    assert!(!app.ui_state.project_git.offers_save_and_switch(id));
}

/// Edits saved while the read ran leave nothing to ask about.
#[test]
fn no_offer_once_the_edits_are_gone() {
    let (mut app, id, root) = app();
    send(
        &mut app,
        ProjectGitMsg::SwitchChecked {
            request: Box::new(request(id, &root)),
            pick: 0,
            result: Ok(true),
        },
    );
    assert!(!app.ui_state.project_git.offers_save_and_switch(id));
}

/// Signex saves only on the press, and the switch is what follows the save.
#[test]
fn save_and_switch_saves_first_and_starts_no_switch() {
    let (mut app, id, root) = app();
    let sheet = root.join("a.snxsch");
    app.document_state.mark_document_dirty(&sheet);
    app.ui_state.project_git.save_offer = Some(request(id, &root));

    let _ = app.save_then_switch();

    assert!(app.ui_state.project_git.save_offer.is_none());
    assert!(
        app.document_state.branch_switch.is_none(),
        "the switch waits for the save"
    );
}

/// The save's commit still runs: the switch waits, then the tick starts it.
#[test]
fn a_switch_waits_for_the_commit_of_its_save() {
    let (mut app, id, root) = app();
    let commits = &mut app.document_state.version_queue;
    commits.note_running(id, &root, "a.snxsch");

    let _ = app.resume_branch_switch(request(id, &root));
    assert!(app.document_state.branch_switch.is_none());
    assert!(app.ui_state.project_git.parked.is_some());

    app.document_state.version_ended(&root);
    let _ = app.resume_parked_branch_switch();
    assert!(app.ui_state.project_git.parked.is_none());
    assert_eq!(app.document_state.branch_switch, Some(root));
}

/// A refusal changes nothing: the guard is released and the project stays.
#[test]
fn a_refused_switch_keeps_the_project_open() {
    let (mut app, id, root) = app();
    app.document_state.branch_switch = Some(root);
    let _ = app.finish_branch_switch(
        SwitchSurface::ProjectTab(id),
        Err(SwitchRefusal::ProjectFileUnreadable("p.snxprj".into())),
    );
    assert!(app.document_state.branch_switch.is_none());
    assert!(app.document_state.project_by_id(id).is_some());
}

/// Until the project has reopened, saves of its files stay refused.
#[test]
fn the_guard_holds_while_the_project_reopens() {
    let (mut app, id, root) = app();
    let file = app.document_state.projects[0]
        .path
        .file_name()
        .map(PathBuf::from)
        .unwrap();
    app.document_state.branch_switch = Some(root.clone());
    let done = SwitchDone {
        root: root.clone(),
        branch: "other".into(),
        changed: vec![file.clone()],
        reopen: vec![file.clone()],
        projects: vec![(file, id)],
    };
    let _ = app.finish_branch_switch(SwitchSurface::ProjectTab(id), Ok(done));
    assert_eq!(app.document_state.branch_switch, Some(root));
    assert!(app.document_state.project_by_id(id).is_some());
}

/// A landed switch with no project file change releases the guard and
/// closes the switcher.
#[test]
fn a_landed_switch_releases_the_guard() {
    let (mut app, id, root) = app();
    send(&mut app, ProjectGitMsg::SwitcherToggled { project_id: id });
    app.document_state.branch_switch = Some(root.clone());
    let done = SwitchDone {
        root,
        branch: "other".into(),
        changed: vec![PathBuf::from("a.snxsch")],
        reopen: Vec::new(),
        projects: Vec::new(),
    };
    let _ = app.finish_branch_switch(SwitchSurface::ProjectTab(id), Ok(done));
    assert!(app.document_state.branch_switch.is_none());
    assert!(!app.ui_state.project_git.is_switcher_open(id));
}

/// A project on disk, its Project tab on Version control, mid-switch.
fn reopening() -> (Signex, ProjectId, PathBuf, SwitchDone) {
    let (mut app, id, root) = app();
    let path = app.document_state.projects[0].path.clone();
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(&path, "").unwrap();
    app.open_project_tab(0);
    app.document_view.project_tabs.get_mut(&id).unwrap().section = ProjectSection::VersionControl;
    app.document_state.branch_switch = Some(root.clone());
    let rel = PathBuf::from(path.file_name().unwrap());
    let done = SwitchDone {
        root: root.clone(),
        branch: "other".into(),
        changed: vec![rel.clone()],
        reopen: vec![rel.clone()],
        projects: vec![(rel, id)],
    };
    // The landing marks the project behind its file (#3076).
    app.mark_projects_behind_switch(&done);
    (app, id, root, done)
}

/// Decision 2026-11-22: a differing project file closes and reopens the
/// project, and the Project tab comes back on its section.
#[test]
fn a_changed_project_file_reopens_the_project_with_its_tab() {
    let (mut app, old, root, done) = reopening();
    let refs = app.resolve_sheet_refs_blocking().unwrap();

    let _ = app.finish_project_reopen(Box::new(done), Ok(refs));

    assert!(app.document_state.project_by_id(old).is_none());
    assert_eq!(app.document_state.projects.len(), 1);
    let new = app.document_state.projects[0].id;
    assert!(
        app.document_state
            .tabs
            .iter()
            .any(|t| t.kind.as_project() == Some(new))
    );
    assert_eq!(
        app.document_view.project_tabs[&new].section,
        ProjectSection::VersionControl
    );
    assert!(app.document_state.branch_switch.is_none());
    let _ = std::fs::remove_dir_all(root);
}

/// Data-loss guard: a `.snxprj` edited during the switch is not closed.
#[test]
fn a_project_edited_during_the_switch_stays_open_and_says_so() {
    let (mut app, id, root, done) = reopening();
    let path = app.document_state.projects[0].path.clone();
    app.document_state.mark_document_dirty(&path);
    let refs = app.resolve_sheet_refs_blocking().unwrap();

    let _ = app.finish_project_reopen(Box::new(done), Ok(refs));

    assert!(app.document_state.project_by_id(id).is_some());
    assert!(app.document_state.is_document_dirty(&path));
    assert!(app.document_view.error_notice.is_some());
    assert!(app.document_state.branch_switch.is_none());
    let _ = std::fs::remove_dir_all(root);
}

/// A project at `<tmp>/proj` that lists `../outside.snxsch`, open with unsaved
/// edits, mid-switch to a branch with another project file.
fn reopening_with_an_outside_sheet() -> (Signex, ProjectId, PathBuf, PathBuf, SwitchDone) {
    let top = std::env::temp_dir().join(format!("signex-switch-{}", uuid::Uuid::now_v7()));
    let root = top.join("proj");
    let mut app = app_workspace(&root.to_string_lossy(), &["a.snxsch", "../outside.snxsch"]);
    let id = app.document_state.projects[0].id;
    let path = app.document_state.projects[0].path.clone();
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(&path, "").unwrap();
    let outside = top.join("outside.snxsch");
    open_with(&mut app.document_state, &outside, SchematicSheet::default());
    app.document_state.mark_document_dirty(&outside);
    app.document_state.branch_switch = Some(root.clone());
    let rel = PathBuf::from(path.file_name().unwrap());
    let done = SwitchDone {
        root,
        branch: "other".into(),
        changed: vec![rel.clone()],
        reopen: vec![rel.clone()],
        projects: vec![(rel, id)],
    };
    app.mark_projects_behind_switch(&done);
    (app, id, top, outside, done)
}

/// Data-loss guard: the close the reopen runs would remove this engine, and
/// no prompt would have asked.
#[test]
fn an_unsaved_sheet_outside_the_project_folder_holds_the_reopen() {
    let (mut app, id, top, outside, done) = reopening_with_an_outside_sheet();
    let refs = app.resolve_sheet_refs_blocking().unwrap();

    let _ = app.finish_project_reopen(Box::new(done), Ok(refs));

    assert!(app.document_state.project_by_id(id).is_some());
    assert!(app.document_state.engines.contains_key(&outside));
    assert!(app.document_state.is_document_dirty(&outside));
    assert!(app.document_view.error_notice.is_some());
    assert!(app.document_state.branch_switch.is_none());
    let _ = std::fs::remove_dir_all(top);
}

/// The same sheet stops the switch before anything moves.
#[test]
fn an_unsaved_sheet_the_project_reaches_from_outside_blocks_the_switch() {
    let (mut app, _id, top, _outside, done) = reopening_with_an_outside_sheet();
    app.document_state.branch_switch = None;
    assert!(matches!(
        app.branch_switch_block(&done.root),
        Some(SwitchBlock::UnsavedEdits(name)) if name == "outside.snxsch"
    ));
    let _ = std::fs::remove_dir_all(top);
}

/// A field typed and not committed when the switch lands is an edit: it
/// holds the reopen instead of going with the closed tab.
#[test]
fn a_title_block_draft_typed_during_the_switch_holds_the_reopen() {
    let (mut app, id, root, done) = reopening();
    let sheet = root.join("a.snxsch");
    open_with(&mut app.document_state, &sheet, SchematicSheet::default());
    app.document_state.tabs.push(TabInfo {
        title: "a".into(),
        path: sheet.clone(),
        project_id: Some(id),
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.document_state.active_path = Some(sheet.clone());
    let _ = app.update(Message::Dock(DockMessage::Panel(
        PanelMsg::TitleBlockTyping(TitleBlockField::DrawnBy, "X".to_string()),
    )));

    // The commit can make the first read stale; the second acts on it.
    let refs = app.resolve_sheet_refs_blocking().unwrap();
    let _ = app.finish_project_reopen(Box::new(done.clone()), Ok(refs));
    let refs = app.resolve_sheet_refs_blocking().unwrap();
    let _ = app.finish_project_reopen(Box::new(done), Ok(refs));

    assert!(app.document_state.project_by_id(id).is_some());
    assert!(app.document_state.is_document_dirty(&sheet));
    let drawn_by = app.document_state.engines[&sheet]
        .document()
        .title_block
        .get("drawn_by")
        .cloned();
    assert_eq!(drawn_by.as_deref(), Some("X"));
    let _ = std::fs::remove_dir_all(root);
}

/// The Rules tab is one of the tabs the project had.
#[test]
fn a_clean_project_still_reopens_with_its_rules_tab() {
    let (mut app, old, root, done) = reopening();
    app.open_rules_tab(old);
    let refs = app.resolve_sheet_refs_blocking().unwrap();

    let _ = app.finish_project_reopen(Box::new(done), Ok(refs));

    let new = app.document_state.projects[0].id;
    assert_ne!(new, old);
    assert!(
        app.document_state
            .tabs
            .iter()
            .any(|tab| tab.kind.as_rules() == Some(new))
    );
    let _ = std::fs::remove_dir_all(root);
}

/// A Layer Stack tab comes back once its board has reopened.
#[test]
fn a_reopened_board_gets_its_layer_stack_tab_back() {
    let (mut app, _id, root) = app();
    let board = root.join("b.snxpcb");
    app.ui_state
        .project_git
        .reopened_stacks
        .insert(board.clone(), true);
    app.document_state
        .tabs
        .push(crate::test_adapter::boardless_tab(
            "b",
            &board,
            TabKind::Pcb,
        ));

    let takes_focus = app.ui_state.project_git.take_reopened_stack(&board);
    assert_eq!(takes_focus, Some(true));
    app.restore_layer_stack_tab(board.clone(), true);

    let active = &app.document_state.tabs[app.document_state.active_tab];
    assert!(active.kind.is_layer_stack());
    assert_eq!(active.path, board);
    assert_eq!(app.ui_state.project_git.take_reopened_stack(&board), None);
}

/// Picking again replaces a switch still waiting for its commit.
#[test]
fn a_new_pick_cancels_a_parked_switch() {
    let (mut app, id, root) = app();
    app.ui_state.project_git.parked = Some(request(id, &root));
    let commits = &mut app.document_state.version_queue;
    commits.note_running(id, &root, "a.snxsch");

    let _ = app.request_branch_switch(SwitchRequest {
        target: BranchTarget::Local("third".into()),
        ..request(id, &root)
    });

    assert!(app.ui_state.project_git.parked.is_none());
}

/// Closing the project takes its waiting History switch with it: the tick
/// must not check out a repository nothing has open.
#[test]
fn closing_the_project_cancels_its_parked_history_switch() {
    let (mut app, id, root) = app();
    app.ui_state.project_git.parked = Some(SwitchRequest {
        surface: SwitchSurface::History,
        ..request(id, &root)
    });
    let refs = app.resolve_sheet_refs_blocking().unwrap();

    let _ = app.execute_close_project(id, &refs, &[]);

    assert!(app.ui_state.project_git.parked.is_none());
}

/// Another open project in the repository keeps a History switch valid.
#[test]
fn a_parked_history_switch_outlives_a_sibling_project() {
    let (mut app, id, root) = app();
    let mut sibling = app_workspace(&root.join("sub").to_string_lossy(), &["b.snxsch"]);
    let mut other = sibling.document_state.projects.remove(0);
    other.id = app.document_state.mint_project_id();
    app.document_state.projects.push(other);
    app.ui_state.project_git.parked = Some(SwitchRequest {
        surface: SwitchSurface::History,
        ..request(id, &root)
    });

    app.forget_switch_requests_of(id);

    assert!(app.ui_state.project_git.parked.is_some());
}

/// Two picks read at once: the first one's late answer offers nothing.
#[test]
fn the_read_of_an_earlier_pick_offers_nothing() {
    let (mut app, id, root) = app();
    app.document_state
        .mark_document_dirty(&root.join("a.snxsch"));
    let earlier = app.ui_state.project_git.pick;
    let _ = app.request_branch_switch(SwitchRequest {
        target: BranchTarget::Local("third".into()),
        ..request(id, &root)
    });
    send(
        &mut app,
        ProjectGitMsg::SwitchChecked {
            request: Box::new(request(id, &root)),
            pick: earlier,
            result: Ok(true),
        },
    );
    assert!(!app.ui_state.project_git.offers_save_and_switch(id));
}

/// A Layer Stack tab shares its board's path but holds no document, so a
/// clean board stays free to change with the branch.
#[test]
fn a_layer_stack_tab_does_not_hold_its_board() {
    let (mut app, _id, root) = app();
    app.document_state.tabs.push(TabInfo {
        title: "stack".into(),
        path: root.join("b.snxpcb"),
        project_id: None,
        kind: TabKind::LayerStack,
    });
    assert!(
        !app.branch_switch_held_paths(&root)
            .contains(&PathBuf::from("b.snxpcb"))
    );
}

/// The offer names no branch, so reopening the switcher drops it.
#[test]
fn toggling_the_switcher_drops_the_offer() {
    let (mut app, id, root) = app();
    app.ui_state.project_git.save_offer = Some(request(id, &root));
    send(&mut app, ProjectGitMsg::SwitcherToggled { project_id: id });
    assert!(!app.ui_state.project_git.offers_save_and_switch(id));
}

/// `app` with an extension whose lease hook holds its project file.
fn held(app: Signex) -> Signex {
    use crate::app::document_lease::tests::{hold, holder_host};
    let (host, book) = holder_host();
    let app = app.with_extensions(host);
    hold(&book, &app.document_state.projects[0].path);
    app
}

/// #3076: a project file an extension holds is one the switch may not
/// change, so a branch with another one refuses the switch before the tree
/// moves; a free project file reopens from the branch instead.
#[test]
fn a_held_project_file_is_one_the_switch_may_not_change() {
    let (app, _id, root) = app();
    let file = PathBuf::from(app.document_state.projects[0].path.file_name().unwrap());
    let (files, free) = app.switch_job_paths(&root);
    assert_eq!(files, std::slice::from_ref(&file));
    assert!(
        !free.contains(&file),
        "fixture: a free project file may change"
    );

    let app = held(app);
    let (_, held) = app.switch_job_paths(&root);

    assert!(held.contains(&file));
}

/// The refusal names the file; Messages says which extension holds it.
#[test]
fn a_switch_refused_for_a_held_project_file_logs_the_lease_line() {
    use crate::app::document_lease::tests::HELD_REASON;
    let (app, id, root) = app();
    let mut app = held(app);
    let path = app.document_state.projects[0].path.clone();
    let file = path.file_name().unwrap().to_string_lossy().into_owned();
    let before = crate::diagnostics::logged_count(HELD_REASON);
    app.document_state.branch_switch = Some(root);

    let _ = app.finish_branch_switch(
        SwitchSurface::ProjectTab(id),
        Err(SwitchRefusal::HeldFileDiffers(file)),
    );

    assert_eq!(crate::diagnostics::logged_count(HELD_REASON), before + 1);
    assert!(app.document_state.branch_switch.is_none());
    assert!(app.document_state.project_by_id(id).is_some());
}

/// Held after the switch began: the project stays on its old file and says
/// so, as for unsaved edits of it.
#[test]
fn a_project_held_during_the_switch_is_not_reopened() {
    let (app, id, root, done) = reopening();
    let mut app = held(app);
    let refs = app.resolve_sheet_refs_blocking().unwrap();

    let _ = app.finish_project_reopen(Box::new(done), Ok(refs));

    assert!(app.document_state.project_by_id(id).is_some());
    assert!(app.document_view.error_notice.is_some());
    assert!(app.document_state.branch_switch.is_none());
    let _ = std::fs::remove_dir_all(root);
}

/// `app` with an open clean sheet `a.snxsch` and an open board `b.snxpcb`.
fn with_sheet_and_board() -> (Signex, ProjectId, PathBuf) {
    let (mut app, id, root) = app();
    open_with(
        &mut app.document_state,
        &root.join("a.snxsch"),
        SchematicSheet::default(),
    );
    let board = root.join("b.snxpcb");
    let tab = crate::test_adapter::boardless_tab("b", &board, TabKind::Pcb);
    app.document_state.tabs.push(tab);
    (app, id, root)
}

/// #3076: a clean sheet or board reloads from the new branch, unless an
/// extension holds it: then the switch may not change it, so a branch with
/// another one refuses the switch before the tree moves, and Messages says
/// which extension holds it.
#[test]
fn a_held_clean_sheet_or_board_refuses_the_switch() {
    use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
    for file in ["a.snxsch", "b.snxpcb"] {
        let (app, id, root) = with_sheet_and_board();
        let (_, free) = app.switch_job_paths(&root);
        assert!(
            !free.contains(&PathBuf::from(file)),
            "fixture: a free clean {file} may change"
        );
        let (host, book) = holder_host();
        let mut app = app.with_extensions(host);
        hold(&book, &root.join(file));

        let (_, held) = app.switch_job_paths(&root);
        assert!(held.contains(&PathBuf::from(file)), "{file} is held");

        let before = crate::diagnostics::logged_count(HELD_REASON);
        app.document_state.branch_switch = Some(root.clone());
        let _ = app.finish_branch_switch(
            SwitchSurface::ProjectTab(id),
            Err(SwitchRefusal::HeldFileDiffers(file.to_owned())),
        );
        assert_eq!(
            crate::diagnostics::logged_count(HELD_REASON),
            before + 1,
            "{file}: the lease line"
        );
        assert!(app.document_state.branch_switch.is_none());
        assert!(app.document_state.project_by_id(id).is_some());
    }
}

/// #3174: an open block diagram is one the switch may not change, held by
/// an extension or not (the switch holds every open diagram, which has no
/// disk poll); a switch refused for a held one names the hold in Messages,
/// as for a held sheet.
#[test]
fn a_held_open_block_diagram_refuses_the_switch_with_the_lease_line() {
    use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
    let (app, id, root) = app();
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    let path = app
        .new_block_diagram_in(id, Some("Held"))
        .expect("a new diagram");
    let file = PathBuf::from("Held.snxblk");
    assert_eq!(path, root.join(&file), "fixture: under the switch root");
    let (_, held) = app.switch_job_paths(&root);
    assert!(held.contains(&file), "an open diagram, free: {held:?}");

    hold(&book, &path);
    let (_, held) = app.switch_job_paths(&root);
    assert!(held.contains(&file), "an open diagram, held: {held:?}");

    let before = crate::diagnostics::logged_count(HELD_REASON);
    app.document_state.branch_switch = Some(root.clone());
    let _ = app.finish_branch_switch(
        SwitchSurface::ProjectTab(id),
        Err(SwitchRefusal::HeldFileDiffers("Held.snxblk".to_owned())),
    );
    assert_eq!(
        crate::diagnostics::logged_count(HELD_REASON),
        before + 1,
        "the lease line"
    );
    assert!(app.document_state.branch_switch.is_none());
    assert!(
        app.document_state
            .block_diagrams
            .editors
            .contains_key(&path)
    );
}

/// #3076: a project held while the switch rewrote its file keeps the old
/// content in memory, so after the hold ends a save is refused and the new
/// branch's file stays as the checkout wrote it.
#[test]
fn a_project_held_during_the_switch_is_not_saved_over_the_new_file() {
    use crate::app::document_lease::tests::{hold, holder_host, release};
    let (app, id, root, done) = reopening();
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    let path = app.document_state.projects[0].path.clone();
    hold(&book, &path);
    let new_branch = "{ \"name\": \"ProjectA\", \"from\": \"the other branch\" }";
    std::fs::write(&path, new_branch).unwrap();
    let refs = app.resolve_sheet_refs_blocking().unwrap();
    let _ = app.finish_project_reopen(Box::new(done), Ok(refs));
    assert!(
        app.document_state.project_by_id(id).is_some(),
        "not reopened"
    );

    release(&book);
    app.document_state.mark_document_dirty(&path);
    let Err(refused) = app.begin_project_save(id) else {
        panic!("the save is refused");
    };

    assert!(refused.to_string().contains("changed on disk"), "{refused}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), new_branch);
    let _ = std::fs::remove_dir_all(root);
}

/// The new branch's project file, written as the checkout would.
const NEW_BRANCH: &str = "{ \"name\": \"ProjectA\", \"from\": \"the other branch\" }";

/// After a refused reopen, an edit and a Save leave the new branch's file
/// byte for byte as the checkout wrote it: the save is refused.
fn assert_save_refused_and_file_kept(app: &mut Signex, id: ProjectId, why: &str) {
    let path = app
        .document_state
        .project_by_id(id)
        .expect(why)
        .path
        .clone();
    app.document_state.mark_document_dirty(&path);
    let Err(refused) = app.begin_project_save(id) else {
        panic!("{why}: the save is refused");
    };
    assert!(
        refused.to_string().contains("changed on disk"),
        "{why}: {refused}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), NEW_BRANCH, "{why}");
}

/// #3076: a project edited during the switch stays open on its old content,
/// so its save is refused rather than written over the new file.
#[test]
fn a_project_edited_during_the_switch_is_not_saved_over_the_new_file() {
    let (mut app, id, root, done) = reopening();
    let path = app.document_state.projects[0].path.clone();
    app.document_state.mark_document_dirty(&path);
    std::fs::write(&path, NEW_BRANCH).unwrap();
    let refs = app.resolve_sheet_refs_blocking().unwrap();
    let _ = app.finish_project_reopen(Box::new(done), Ok(refs));

    assert_save_refused_and_file_kept(&mut app, id, "an edited project file");
    let _ = std::fs::remove_dir_all(root);
}

/// The same when an unsaved sheet only this project holds keeps it open.
#[test]
fn a_project_an_unsaved_sheet_kept_open_is_not_saved_over_the_new_file() {
    let (mut app, id, top, _outside, done) = reopening_with_an_outside_sheet();
    let path = app.document_state.projects[0].path.clone();
    std::fs::write(&path, NEW_BRANCH).unwrap();
    let refs = app.resolve_sheet_refs_blocking().unwrap();
    let _ = app.finish_project_reopen(Box::new(done), Ok(refs));

    assert_save_refused_and_file_kept(&mut app, id, "an unsaved outside sheet");
    let _ = std::fs::remove_dir_all(top);
}

/// The same when the close itself is refused (a delete under the project
/// is still running) and the project stays loaded.
#[test]
fn a_project_whose_close_was_refused_is_not_saved_over_the_new_file() {
    use crate::app::path_ops::PathOpKind;
    use crate::app::state::scope::CaseFold;
    let (mut app, id, root, done) = reopening();
    let path = app.document_state.projects[0].path.clone();
    std::fs::write(&path, NEW_BRANCH).unwrap();
    let delete = app.document_state.pending_path_ops.begin(
        PathOpKind::Delete,
        vec![root.join("gone.snxsch")],
        CaseFold::PRESERVE,
    );
    let refs = app.resolve_sheet_refs_blocking().unwrap();
    let _ = app.finish_project_reopen(Box::new(done), Ok(refs));
    assert!(
        app.document_state.project_by_id(id).is_some(),
        "kept loaded"
    );
    app.document_state.pending_path_ops.finish(delete);

    assert_save_refused_and_file_kept(&mut app, id, "a refused close");
    let _ = std::fs::remove_dir_all(root);
}

/// Default-deny: a failed read of the sheet references abandons every
/// reopen still owed and ends the switch, so the switch's save guard is off
/// too; each abandoned project keeps its landing mark and refuses a save.
#[test]
fn an_abandoned_reopen_keeps_the_project_behind_its_file() {
    let (mut app, id, root, done) = reopening();
    let path = app.document_state.projects[0].path.clone();
    std::fs::write(&path, NEW_BRANCH).unwrap();

    let _ = app.finish_project_reopen(Box::new(done), Err("unreadable".into()));

    assert!(app.document_state.project_by_id(id).is_some(), "left open");
    assert!(
        app.document_state.branch_switch.is_none(),
        "the guard is off"
    );
    assert_save_refused_and_file_kept(&mut app, id, "an abandoned reopen");
    let _ = std::fs::remove_dir_all(root);
}

/// A clean reopen reads the new file: the project that comes back carries
/// no mark, and its save goes ahead.
#[test]
fn a_reopened_project_is_no_longer_behind_its_file() {
    let (mut app, old, root, done) = reopening();
    assert!(app.document_state.projects_behind_disk.contains(&old));
    let refs = app.resolve_sheet_refs_blocking().unwrap();

    let _ = app.finish_project_reopen(Box::new(done), Ok(refs));

    let new = app.document_state.projects[0].id;
    assert_ne!(new, old, "reopened from the file");
    crate::test_adapter::saves_to_disk(&mut app);
    assert!(app.document_state.projects_behind_disk.is_empty());
    let path = app.document_state.projects[0].path.clone();
    app.document_state.mark_document_dirty(&path);
    assert!(app.begin_project_save(new).is_ok(), "the save goes ahead");
    let _ = std::fs::remove_dir_all(root);
}

/// A project under the switch root whose file the switch changed but that
/// was never scheduled to reopen (opened while the switch ran) is marked
/// when the switch lands, and its save is refused.
#[test]
fn a_project_the_switch_did_not_schedule_is_marked_when_it_lands() {
    let (mut app, id, root) = app();
    let path = app.document_state.projects[0].path.clone();
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(&path, NEW_BRANCH).unwrap();
    app.document_state.branch_switch = Some(root.clone());
    let done = SwitchDone {
        root: root.clone(),
        branch: "other".into(),
        changed: vec![PathBuf::from(path.file_name().unwrap())],
        reopen: Vec::new(),
        projects: Vec::new(),
    };

    let _ = app.finish_branch_switch(SwitchSurface::ProjectTab(id), Ok(done));

    assert!(
        app.document_state.branch_switch.is_none(),
        "nothing to reopen"
    );
    assert!(app.document_state.projects_behind_disk.contains(&id));
    assert_save_refused_and_file_kept(&mut app, id, "an unscheduled project");
    let _ = std::fs::remove_dir_all(root);
}

/// A project whose file the switch did not change is not marked.
#[test]
fn a_project_the_switch_did_not_change_is_not_marked() {
    let (mut app, id, root) = app();
    app.document_state.branch_switch = Some(root.clone());
    let done = SwitchDone {
        root,
        branch: "other".into(),
        changed: vec![PathBuf::from("a.snxsch")],
        reopen: Vec::new(),
        projects: vec![(PathBuf::from("ProjectA.snxprj"), id)],
    };

    let _ = app.finish_branch_switch(SwitchSurface::ProjectTab(id), Ok(done));

    assert!(app.document_state.projects_behind_disk.is_empty());
}

/// The per-save guard behind the modal checkout (defence in depth): while a
/// switch's checkout runs, a project, sheet or library write asks it and is
/// refused. The writes through `update` are in `app::branch_checkout`'s tests.
#[test]
fn a_save_while_the_checkout_runs_is_refused_by_its_own_guard() {
    let (mut app, id, root) = app();
    let project = app.document_state.projects[0].path.clone();
    let sheet = root.join("a.snxsch");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(&project, NEW_BRANCH).unwrap();
    std::fs::write(&sheet, "the sheet on disk").unwrap();
    open_with(&mut app.document_state, &sheet, SchematicSheet::default());
    app.document_state.mark_document_dirty(&project);
    app.document_state.mark_document_dirty(&sheet);
    // What `start_branch_switch` sets before the checkout job runs.
    app.document_state.branch_switch = Some(root.clone());

    let Err(project_refused) = app.begin_project_save(id) else {
        panic!("the project save is refused");
    };
    let Err(sheet_refused) = app.begin_schematic_save(sheet.clone(), None) else {
        panic!("the sheet save is refused");
    };

    for refused in [project_refused, sheet_refused] {
        assert!(refused.to_string().contains("branch switch"), "{refused}");
    }
    // A library table or row write: every one asks this guard first.
    let library = root.join("parts").join("parts.snxlib");
    std::fs::create_dir_all(library.parent().unwrap()).unwrap();
    std::fs::write(&library, "the library on disk").unwrap();
    assert!(
        app.refuse_read_only_write(&library),
        "the library write is refused"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// A switch whose rollback failed may leave the other branch's bytes in the
/// files it names: an open project whose file is among them is marked, and
/// its save is refused once the guard is released.
#[test]
fn a_project_a_failed_rollback_left_behind_is_marked() {
    let (mut app, id, root) = app();
    let path = app.document_state.projects[0].path.clone();
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(&path, NEW_BRANCH).unwrap();
    app.document_state.branch_switch = Some(root.clone());
    let file = path.file_name().unwrap().to_string_lossy().into_owned();

    let _ = app.finish_branch_switch(
        SwitchSurface::ProjectTab(id),
        Err(SwitchRefusal::NotRestored(vec![file])),
    );

    assert!(
        app.document_state.branch_switch.is_none(),
        "the guard is off"
    );
    assert!(app.document_state.projects_behind_disk.contains(&id));
    assert_save_refused_and_file_kept(&mut app, id, "a failed rollback");
    let _ = std::fs::remove_dir_all(root);
}

/// #4082: a failed rollback that lost only a sheet marks the project that
/// owns it, so no project-wide job mixes the branches; the open clean copy
/// of the lost sheet is dropped to be read from disk again, and the reads
/// already running count as stale.
#[test]
fn a_failed_rollback_that_lost_only_a_sheet_marks_its_project() {
    let (mut app, id, root) = app();
    let sheet = root.join("a.snxsch");
    open_with(&mut app.document_state, &sheet, SchematicSheet::default());
    app.document_state.branch_switch = Some(root.clone());
    let epoch = app.document_state.documents_epoch;

    let _ = app.finish_branch_switch(
        SwitchSurface::ProjectTab(id),
        Err(SwitchRefusal::NotRestored(vec!["a.snxsch".to_string()])),
    );

    assert!(
        app.document_state.branch_switch.is_none(),
        "the guard is off"
    );
    assert!(
        app.document_state.projects_behind_disk.contains(&id),
        "the project owning the lost sheet is behind its files"
    );
    assert!(
        !app.document_state.engines.contains_key(&sheet),
        "the clean tabless copy is dropped, to be read from disk"
    );
    assert_ne!(
        app.document_state.documents_epoch, epoch,
        "reads started before the switch are stale"
    );
}

/// #4079: a landed switch that changed files moves the documents epoch, so
/// a held read started before it (a power port rename's, say) is stale and
/// reads again.
#[test]
fn a_landed_switch_that_changed_files_makes_earlier_reads_stale() {
    let (mut app, id, root) = app();
    app.document_state.branch_switch = Some(root.clone());
    let epoch = app.document_state.documents_epoch;
    let done = SwitchDone {
        root,
        branch: "other".into(),
        changed: vec![PathBuf::from("a.snxsch")],
        reopen: Vec::new(),
        projects: Vec::new(),
    };

    let _ = app.finish_branch_switch(SwitchSurface::ProjectTab(id), Ok(done));

    assert_ne!(
        app.document_state.documents_epoch, epoch,
        "a read started before the switch is stale"
    );
}

/// #4338: a failed rollback that lost a board two open projects list marks
/// both, whichever project the board's tab is in: A lists `../b/board`,
/// B's folder holds it and lists it, and the tab is in B.
#[test]
fn a_failed_rollback_marks_every_project_listing_the_lost_board() {
    let tmp = tempfile::tempdir().expect("a temporary folder");
    let root = tmp.path().to_path_buf();
    let mut app = app_workspace(&root.join("a").to_string_lossy(), &["a.snxsch"]);
    app.document_state.projects[0].data.pcb_file = Some("../b/board.snxpcb".into());
    let a = app.document_state.projects[0].id;
    let mut second = app.document_state.projects[0].clone();
    second.id = app.document_state.mint_project_id();
    second.path = root.join("b").join("B.snxprj");
    second.data.name = "B".into();
    second.data.dir = root.join("b").to_string_lossy().into_owned();
    second.data.sheets = Vec::new();
    second.data.schematic_root = None;
    second.data.pcb_file = Some("board.snxpcb".into());
    let b = second.id;
    app.document_state.projects.push(second);
    let board = root.join("b").join("board.snxpcb");
    let empty: signex_types::pcb::PcbBoard =
        serde_json::from_value(serde_json::json!({ "uuid": uuid::Uuid::from_u128(1) })).unwrap();
    app.open_pcb_tab(board.clone(), "board".into(), empty);
    let tab = (app.document_state.tabs.iter_mut())
        .find(|tab| tab.path == board)
        .expect("the board's tab");
    tab.project_id = Some(b);
    app.document_state.branch_switch = Some(root.clone());

    let _ = app.finish_branch_switch(
        SwitchSurface::ProjectTab(b),
        Err(SwitchRefusal::NotRestored(vec![
            "b/board.snxpcb".to_string(),
        ])),
    );

    let behind = &app.document_state.projects_behind_disk;
    assert!(behind.contains(&a), "A lists the lost board");
    assert!(behind.contains(&b), "B holds and lists it");
}

/// A refusal that moved nothing marks no project.
#[test]
fn a_refusal_that_moved_nothing_marks_no_project() {
    let (mut app, id, root) = app();
    app.document_state.branch_switch = Some(root.clone());

    let _ = app.finish_branch_switch(
        SwitchSurface::ProjectTab(id),
        Err(SwitchRefusal::WouldOverwrite),
    );

    assert!(!app.document_state.projects_behind_disk.contains(&id));
}

/// The projects the switch captured when it started are marked by id: one
/// renamed while the switch ran, so its path no longer names the changed
/// file, is still marked when the switch lands.
#[test]
fn a_project_renamed_during_the_switch_is_still_marked() {
    let (mut app, id, root) = app();
    let started = PathBuf::from(app.document_state.projects[0].path.file_name().unwrap());
    app.document_state.projects[0].path = root.join("Renamed.snxprj");
    app.document_state.branch_switch = Some(root.clone());
    let done = SwitchDone {
        root,
        branch: "other".into(),
        changed: vec![started.clone()],
        reopen: Vec::new(),
        projects: vec![(started, id)],
    };

    let _ = app.finish_branch_switch(SwitchSurface::ProjectTab(id), Ok(done));

    assert!(app.document_state.projects_behind_disk.contains(&id));
}

/// The settle of the Save All that Save and switch started for `request`,
/// with `failed`; the request is held while it writes, as the press holds it.
fn switch_settle(
    app: &mut Signex,
    request: SwitchRequest,
    failed: Vec<(String, String)>,
) -> SaveAllSettle {
    let ticket = app.ui_state.project_git.hold_while_saving(request);
    settle_of(ticket, failed)
}

fn settle_of(ticket: u64, failed: Vec<(String, String)>) -> SaveAllSettle {
    SaveAllSettle {
        next: SaveAllNext::SwitchBranch(ticket),
        items: 1,
        paths: Vec::new(),
        failed,
        rows: Vec::new(),
        batch: 0,
        case_variants: Vec::new(),
        stopped: Vec::new(),
    }
}

fn settle(app: &mut Signex, settle: SaveAllSettle) {
    let _ = app.update(Message::File(FileMsg::SaveAllSettled(Box::new(settle))));
}

/// The Save All that Save and switch started landed: the switch it waited
/// for starts, reported on the surface that asked.
#[test]
fn a_landed_save_all_continues_into_the_switch() {
    let (mut app, id, root) = app();

    let landed = switch_settle(&mut app, request(id, &root), Vec::new());
    settle(&mut app, landed);

    assert_eq!(app.document_state.branch_switch, Some(root));
    let repo = app.ui_state.project_git.repo(id).unwrap();
    assert_eq!(repo.switching.as_deref(), Some("other"));
    assert_eq!(repo.block, None);
}

/// A History switch continues the same way, and closes the History switcher.
#[test]
fn a_landed_save_all_continues_a_history_switch() {
    let (mut app, id, root) = app();
    app.document_view.history.ui.switcher_open = true;
    let history = SwitchRequest {
        surface: SwitchSurface::History,
        ..request(id, &root)
    };

    let landed = switch_settle(&mut app, history, Vec::new());
    settle(&mut app, landed);

    assert_eq!(app.document_state.branch_switch, Some(root));
    assert!(!app.document_view.history.ui.switcher_open);
    assert_eq!(app.document_view.history.ui.switch_block, None);
    assert!(app.ui_state.project_git.repo(id).is_none());
}

/// A Save All that did not save everything starts no switch.
#[test]
fn a_failed_save_all_does_not_switch() {
    let (mut app, id, root) = app();
    let failed = vec![("a.snxsch".to_string(), "disk full".to_string())];

    let refused = switch_settle(&mut app, request(id, &root), failed);
    settle(&mut app, refused);

    assert!(app.document_state.branch_switch.is_none());
    assert!(app.ui_state.project_git.parked.is_none());
    assert!(app.ui_state.project_git.saving.is_empty());
    assert!(
        app.document_view.error_notice.is_some(),
        "the Save All failure notice names what did not save"
    );
    assert!(
        app.ui_state
            .project_git
            .repo(id)
            .is_none_or(|repo| repo.switching.is_none())
    );
}

/// Nothing dirty: the switch starts at once on the Project tab.
#[test]
fn a_clean_project_tab_switch_starts_at_once() {
    let (mut app, id, root) = app();

    let _ = app.request_branch_switch(request(id, &root));

    assert_eq!(app.document_state.branch_switch, Some(root));
    let repo = app.ui_state.project_git.repo(id).unwrap();
    assert_eq!(repo.switching.as_deref(), Some("other"));
    assert_eq!(repo.block, None);
    assert!(app.ui_state.project_git.parked.is_none());
}

/// Nothing dirty: the switch starts at once from the History panel.
#[test]
fn a_clean_history_switch_starts_at_once() {
    let (mut app, id, root) = app();
    app.document_view.history.ui.switcher_open = true;

    let _ = app.request_branch_switch(SwitchRequest {
        surface: SwitchSurface::History,
        ..request(id, &root)
    });

    assert_eq!(app.document_state.branch_switch, Some(root));
    assert!(!app.document_view.history.ui.switcher_open);
    assert!(app.ui_state.project_git.repo(id).is_none());
}

/// Unsaved edits stop the switch, and only the surface that asked hears why.
#[test]
fn unsaved_edits_block_the_switch_on_the_asking_surface() {
    let (mut app, id, root) = app();
    app.document_state
        .mark_document_dirty(&root.join("a.snxsch"));

    let _ = app.request_branch_switch(request(id, &root));
    assert!(app.document_state.branch_switch.is_none());
    assert_eq!(
        app.ui_state.project_git.repo(id).unwrap().block,
        Some(SwitchBlock::UnsavedEdits("a.snxsch".into()))
    );
    assert_eq!(app.document_view.history.ui.switch_block, None);

    let _ = app.request_branch_switch(SwitchRequest {
        surface: SwitchSurface::History,
        ..request(id, &root)
    });
    assert!(app.document_state.branch_switch.is_none());
    assert_eq!(
        app.document_view.history.ui.switch_block,
        Some(SwitchBlock::UnsavedEdits("a.snxsch".into()))
    );
}

/// Cancel at the unsaved prompt: closing the switcher drops the offer, and
/// a late Save and switch press neither saves nor switches.
#[test]
fn cancel_at_the_unsaved_prompt_saves_and_switches_nothing() {
    let (mut app, id, root) = app();
    let sheet = root.join("a.snxsch");
    app.document_state.mark_document_dirty(&sheet);
    send(&mut app, ProjectGitMsg::SwitcherToggled { project_id: id });
    let _ = app.request_branch_switch(request(id, &root));
    let pick = app.ui_state.project_git.pick;
    send(
        &mut app,
        ProjectGitMsg::SwitchChecked {
            request: Box::new(request(id, &root)),
            pick,
            result: Ok(true),
        },
    );
    assert!(app.ui_state.project_git.offers_save_and_switch(id));

    send(&mut app, ProjectGitMsg::SwitcherToggled { project_id: id });
    send(&mut app, ProjectGitMsg::SaveAndSwitchPressed);

    assert!(!app.ui_state.project_git.offers_save_and_switch(id));
    assert!(
        app.ui_state.project_git.saving.is_empty(),
        "no Save and switch Save All started"
    );
    assert!(!app.document_state.document_saves.is_saving(&sheet));
    assert!(app.document_state.branch_switch.is_none());
    assert!(app.ui_state.project_git.parked.is_none());
    assert!(app.document_state.is_document_dirty(&sheet));
}

/// Press Save and switch for the dirty `a.snxsch` aiming at branch "b";
/// returns the Save All's ticket and the sheet.
fn start_save_and_switch(app: &mut Signex, id: ProjectId, root: &Path) -> (u64, PathBuf) {
    let sheet = root.join("a.snxsch");
    app.document_state.mark_document_dirty(&sheet);
    let first = SwitchRequest {
        target: BranchTarget::Local("b".into()),
        ..request(id, root)
    };
    let _ = app.request_branch_switch(first.clone());
    let pick = app.ui_state.project_git.pick;
    send(
        app,
        ProjectGitMsg::SwitchChecked {
            request: Box::new(first),
            pick,
            result: Ok(true),
        },
    );
    send(app, ProjectGitMsg::SaveAndSwitchPressed);
    (app.ui_state.project_git.saving_ticket, sheet)
}

/// The latest pick wins: a branch picked while a Save and switch Save All
/// writes cancels the first target's switch, and that Save All lands
/// without switching to it (#3263).
#[test]
fn a_pick_during_save_and_switch_wins() {
    let (mut app, id, root) = app();
    let (ticket, sheet) = start_save_and_switch(&mut app, id, &root);

    let _ = app.request_branch_switch(SwitchRequest {
        target: BranchTarget::Local("c".into()),
        ..request(id, &root)
    });
    assert!(
        app.ui_state.project_git.saving.is_empty(),
        "the first target's switch is cancelled"
    );
    app.document_state.clear_document_dirty(&sheet);
    settle(&mut app, settle_of(ticket, Vec::new()));

    assert!(app.document_state.branch_switch.is_none());
    let switching = app
        .ui_state
        .project_git
        .repo(id)
        .and_then(|repo| repo.switching.clone());
    assert_ne!(switching.as_deref(), Some("b"));
}

/// The new target is not switched to behind the user's back either: while
/// the Save All writes it gets the usual block, and after the Save All
/// lands a fresh pick of it checks it out and not the first target.
#[test]
fn after_the_save_all_lands_the_new_target_is_picked_normally() {
    let (mut app, id, root) = app();
    let (ticket, sheet) = start_save_and_switch(&mut app, id, &root);
    let second = SwitchRequest {
        target: BranchTarget::Local("c".into()),
        ..request(id, &root)
    };

    let _ = app.request_branch_switch(second.clone());
    let repo = app.ui_state.project_git.repo(id).unwrap();
    assert!(repo.block.is_some(), "blocked while the save writes");
    assert!(app.document_state.branch_switch.is_none());

    app.document_state.clear_document_dirty(&sheet);
    settle(&mut app, settle_of(ticket, Vec::new()));
    assert!(app.document_state.branch_switch.is_none());

    let _ = app.request_branch_switch(second);
    assert_eq!(app.document_state.branch_switch, Some(root));
    let repo = app.ui_state.project_git.repo(id).unwrap();
    assert_eq!(repo.switching.as_deref(), Some("c"));
}

/// A pick made during the write does not revive the first target when
/// that Save All fails: nothing switches and nothing stays held.
#[test]
fn a_failed_save_all_after_a_new_pick_still_drops_the_request() {
    let (mut app, id, root) = app();
    let (ticket, _sheet) = start_save_and_switch(&mut app, id, &root);
    let _ = app.request_branch_switch(SwitchRequest {
        target: BranchTarget::Local("c".into()),
        ..request(id, &root)
    });

    let failed = vec![("a.snxsch".to_string(), "disk full".to_string())];
    settle(&mut app, settle_of(ticket, failed));

    assert!(app.document_state.branch_switch.is_none());
    assert!(app.ui_state.project_git.saving.is_empty());
    assert!(app.ui_state.project_git.parked.is_none());
}
