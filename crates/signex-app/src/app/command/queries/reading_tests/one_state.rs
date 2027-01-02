//! An answer is of one state of the project: a query waits while a branch
//! switch or a reload of an open sheet runs, starts again when either landed
//! after its walk began, and is refused when the time for that is over.

use std::time::Duration;

use signex_vcs::change::SwitchRefusal;

use super::*;
use crate::app::agent::journal::tests_support::another_bound_project;
use crate::app::project_git::{ProjectGitMsg, SwitchDone};
use crate::app::{FileMsg, TabKind};

/// Open `sheet` as `name` in a tab of the project, as its file has it.
pub(super) fn open_in_tab(scene: &mut Scene, name: &str, sheet: SchematicSheet) {
    scene.save(name, sheet.clone());
    scene.open(name, sheet);
    let path = scene.folder.join(name);
    let mut tab = crate::test_adapter::boardless_tab(name, &path, TabKind::Schematic);
    tab.project_id = Some(scene.project);
    scene.app.document_state.tabs.push(tab);
    // As every open does: a sheet with no id gets one now, not while a reload
    // of it runs, which would count as an edit.
    scene.app.reconcile_document_ids();
}

/// Start the checkout of another branch over the project folder.
pub(super) fn start_checkout(scene: &mut Scene) {
    let root = scene.folder.clone();
    scene.app.document_state.begin_branch_switch(root);
    scene.app.begin_checkout("other".to_string());
}

/// The checkout that changed the files `changed`, as it reports back.
pub(super) fn switch_done(scene: &Scene, changed: &[&str]) -> SwitchDone {
    SwitchDone {
        root: scene.folder.clone(),
        branch: "other".to_string(),
        changed: changed.iter().map(PathBuf::from).collect(),
        reopen: Vec::new(),
        projects: Vec::new(),
    }
}

pub(super) fn report_checkout(
    scene: &mut Scene,
    result: Result<SwitchDone, SwitchRefusal>,
) -> Task<Message> {
    let project_id = scene.project;
    let switched = ProjectGitMsg::BranchSwitched { project_id, result };
    scene.app.update(switched.into())
}

/// The messages `task` brings, not handled yet.
pub(super) fn landed(task: Task<Message>) -> Vec<Message> {
    TaskDriver::new().outputs(task).expect("the step landed")
}

/// Handle `messages`; the tasks they start.
pub(super) fn handle(scene: &mut Scene, messages: Vec<Message>) -> Task<Message> {
    Task::batch(
        messages
            .into_iter()
            .map(|message| scene.app.update(message)),
    )
}

#[test]
fn a_query_asked_while_an_open_sheet_reloads_after_a_checkout_waits_for_it() {
    let mut scene = scene(&["a.snxsch", "b.snxsch"]);
    open_in_tab(&mut scene, "a.snxsch", pair("OLD_A"));
    scene.save("b.snxsch", pair("OLD_B"));
    start_checkout(&mut scene);
    scene.save("a.snxsch", pair("NEW_A"));
    scene.save("b.snxsch", pair("NEW_B"));
    let done = switch_done(&scene, &["a.snxsch", "b.snxsch"]);
    let reload = report_checkout(&mut scene, Ok(done));

    let asked = scene.start();
    assert!(scene.read().is_empty(), "it waits");
    let answer = answered(scene.settle_beside(asked, reload));

    assert_eq!(pairs(&answer), ["NEW_A", "NEW_B"], "{answer}");
    assert_eq!(scene.read(), ["b.snxsch"]);
}

/// The other branch has the page `c` where the old one has `b`.
#[test]
fn a_query_asked_before_a_changed_project_reopened_answers_for_the_new_one() {
    let mut scene = scene(&["a.snxsch", "b.snxsch"]);
    open_in_tab(&mut scene, "a.snxsch", pair("OLD_A"));
    scene.save("b.snxsch", pair("OLD_B"));
    start_checkout(&mut scene);
    scene.save("a.snxsch", pair("NEW_A"));
    scene.save("c.snxsch", pair("NEW_C"));
    let mut data = scene.app.document_state.projects[0].data.clone();
    data.sheets[1].name = "c.snxsch".to_string();
    data.sheets[1].filename = "c.snxsch".to_string();
    signex_types::project::write_project(&scene.folder.join("ProjectA.snxprj"), &data)
        .expect("the project file");
    let done = reopening(&scene, &["a.snxsch", "ProjectA.snxprj"]);
    // The references it reads are resolved below.
    drop(report_checkout(&mut scene, Ok(done.clone())));

    let asked = scene.start();
    assert!(scene.read().is_empty(), "it waits");
    let refs = scene.app.resolve_sheet_refs_blocking().expect("references");
    let reopened = scene.app.finish_project_reopen(Box::new(done), Ok(refs));
    let answer = answered(scene.settle_beside(asked, reopened));

    let project = scene.app.document_state.projects[0].id;
    assert_ne!(project, scene.project, "it was reopened");
    assert_eq!(pairs(&answer), ["NEW_A", "NEW_C"], "{answer}");
}

/// [`switch_done`] with the project's own file among `changed`.
pub(super) fn reopening(scene: &Scene, changed: &[&str]) -> SwitchDone {
    let file = PathBuf::from("ProjectA.snxprj");
    SwitchDone {
        reopen: vec![file.clone()],
        projects: vec![(file, scene.project)],
        ..switch_done(scene, changed)
    }
}

/// The project stays open on its old file: the wait ends and the query is
/// refused, although its only sheet is open.
#[test]
fn a_query_about_a_project_that_could_not_reopen_is_refused() {
    let mut scene = scene(&["a.snxsch"]);
    open_in_tab(&mut scene, "a.snxsch", pair("A"));
    start_checkout(&mut scene);
    let done = reopening(&scene, &["ProjectA.snxprj"]);
    drop(report_checkout(&mut scene, Ok(done.clone())));

    let asked = scene.start();
    let failed = ProjectGitMsg::ReopenRefsResolved {
        done: Box::new(done),
        result: Err("the references were not read".to_string()),
    };
    let after = scene.app.update(failed.into());
    let text = refused(scene.settle_beside(asked, after));

    assert!(
        text.contains("close the project and open it again"),
        "{text}"
    );
    assert!(scene.read().is_empty());
}

/// Every file changes after the first round read `b`; the reload of `a`
/// lands before that read does, or after it.
#[test]
fn a_reload_that_lands_between_two_rounds_starts_the_query_again() {
    for is_reload_first in [true, false] {
        let mut scene = scene(&["a.snxsch", "b.snxsch"]);
        open_in_tab(&mut scene, "a.snxsch", pair("OLD_A"));
        scene.save("b.snxsch", parent("OLD_B", &["low.snxsch"]));
        scene.save("low.snxsch", pair("OLD_LOW"));
        let Asked { ticket, task } = scene.start();
        let read = landed(task);
        assert_eq!(scene.read(), ["b.snxsch"]);

        scene.save("a.snxsch", pair("NEW_A"));
        scene.save("b.snxsch", parent("NEW_B", &["low.snxsch"]));
        scene.save("low.snxsch", pair("NEW_LOW"));
        let open = scene.folder.join("a.snxsch");
        let reload = scene.app.start_disk_reload(open);
        let reload = landed(reload);
        let (first, second) = if is_reload_first {
            (reload, read)
        } else {
            (read, reload)
        };
        let first = handle(&mut scene, first);
        let second = handle(&mut scene, second);
        let task = Task::batch([first, second]);
        let answer = answered(scene.settle(Asked { ticket, task }));

        assert_eq!(pairs(&answer), ["NEW_A", "NEW_B", "NEW_LOW"], "{answer}");
        assert_eq!(scene.read(), ["b.snxsch", "b.snxsch", "low.snxsch"]);
    }
}

/// With no time to start again, an edit in every round still ends in an
/// answer, which has the last one.
#[test]
fn edits_during_the_rounds_do_not_start_the_query_again() {
    let mut scene = scene(&["a.snxsch", "b.snxsch"]);
    scene.app.agent.read_wait = Duration::ZERO;
    scene.open("a.snxsch", pair("BEFORE"));
    scene.save("b.snxsch", parent("B", &["low.snxsch"]));
    scene.save("low.snxsch", pair("LOW"));

    let Asked { ticket, mut task } = scene.start();
    for name in ["FIRST", "SECOND"] {
        let read = landed(task);
        scene.open("a.snxsch", pair(name));
        scene.app.document_state.note_sheet_edit();
        task = handle(&mut scene, read);
    }
    let answer = answered(scene.settle(Asked { ticket, task }));

    assert_eq!(pairs(&answer), ["B", "LOW", "SECOND"], "{answer}");
    assert_eq!(scene.read(), ["b.snxsch", "low.snxsch"]);
}

/// The branch was put back, but `b` was read before that was known.
#[test]
fn a_checkout_that_was_refused_starts_a_reading_query_again() {
    let mut scene = scene(&["b.snxsch"]);
    scene.save("b.snxsch", pair("OTHER"));
    let Asked { ticket, task } = scene.start();
    let read = landed(task);
    start_checkout(&mut scene);
    let held = handle(&mut scene, read);
    scene.save("b.snxsch", pair("B"));

    let refusal = SwitchRefusal::WouldOverwrite;
    let ended = report_checkout(&mut scene, Err(refusal));
    let task = Task::batch([held, ended]);
    let answer = answered(scene.settle(Asked { ticket, task }));

    assert_eq!(pairs(&answer), ["B"], "{answer}");
    assert_eq!(scene.read(), ["b.snxsch", "b.snxsch"]);
}

/// Ask while `a` holds the branch before the switch: refused, naming it.
fn assert_refused_for_a(scene: &mut Scene) {
    let text = scene.refusal();
    let sheet = scene.folder.join("a.snxsch");
    assert!(text.contains(&format!("`{}`", sheet.display())), "{text}");
    assert!(text.contains("before the branch switch"), "{text}");
}

/// A scene after a checkout that removed the open `a` and changed `b`; the
/// read of `a` failed.
fn scene_with_a_gone() -> Scene {
    let mut scene = scene(&["a.snxsch", "b.snxsch"]);
    open_in_tab(&mut scene, "a.snxsch", pair("OLD_A"));
    start_checkout(&mut scene);
    std::fs::remove_file(scene.folder.join("a.snxsch")).expect("removed");
    scene.save("b.snxsch", pair("NEW_B"));
    let done = switch_done(&scene, &["a.snxsch", "b.snxsch"]);
    let reload = report_checkout(&mut scene, Ok(done));
    run(&mut scene, reload);
    scene
}

fn run(scene: &mut Scene, task: Task<Message>) {
    let ran = TaskDriver::new().settle(&mut scene.app, task);
    ran.expect("the task ran");
}

#[test]
fn an_open_sheet_the_new_branch_does_not_have_refuses_until_it_is_closed() {
    let mut scene = scene_with_a_gone();
    assert_refused_for_a(&mut scene);

    let closed = scene.app.close_tab_now(0);
    run(&mut scene, closed);
    let answer = scene.answer();

    let sheet = scene.folder.join("a.snxsch");
    assert_eq!(pairs(&answer), ["NEW_B"], "{answer}");
    assert_eq!(answer["unread_sheets"], json!([unread(&sheet, "missing")]));
}

#[test]
fn a_save_of_the_sheet_the_new_branch_does_not_have_lets_the_query_answer() {
    let mut scene = scene_with_a_gone();
    assert_refused_for_a(&mut scene);

    let sheet = scene.folder.join("a.snxsch");
    let docs = &mut scene.app.document_state;
    docs.active_project = Some(scene.project);
    docs.active_path = Some(sheet.clone());
    docs.mark_document_dirty(&sheet);
    let saved = scene.app.update(Message::File(FileMsg::Save));
    run(&mut scene, saved);
    assert!(sheet.is_file(), "it was saved");

    assert_eq!(pairs(&scene.answer()), ["NEW_B", "OLD_A"]);
}

#[test]
fn a_sheet_edited_while_a_switch_reloaded_it_refuses_until_a_reload_lands() {
    let mut scene = scene(&["a.snxsch"]);
    open_in_tab(&mut scene, "a.snxsch", pair("OLD_A"));
    start_checkout(&mut scene);
    scene.save("a.snxsch", pair("NEW_A"));
    let done = switch_done(&scene, &["a.snxsch"]);
    let reload = report_checkout(&mut scene, Ok(done));
    scene.open("a.snxsch", pair("EDITED"));
    let sheet = scene.folder.join("a.snxsch");
    scene.app.document_state.mark_document_dirty(&sheet);
    run(&mut scene, reload);
    assert_refused_for_a(&mut scene);

    let reload = scene.app.start_disk_reload(sheet);
    run(&mut scene, reload);

    assert_eq!(pairs(&scene.answer()), ["NEW_A"]);
}

/// Two projects in one repository. The switch changed the file of the other
/// one, and `a` of this one is edited before that one reopened: `a` is not
/// read again, and its project is not behind its file.
#[test]
fn a_sheet_edited_while_another_project_reopens_refuses_until_a_reload_lands() {
    let mut scene = scene(&["a.snxsch", "b.snxsch"]);
    open_in_tab(&mut scene, "a.snxsch", pair("OLD_A"));
    scene.save("b.snxsch", pair("OLD_B"));
    let root = scene.base.path().to_path_buf();
    let other = root.join("other");
    std::fs::create_dir(&other).expect("the other project's folder");
    let file = other.join("Other.snxprj");
    let id = another_bound_project(&mut scene.app, &file);
    let data = scene.app.document_state.project_by_id(id).expect("open");
    signex_types::project::write_project(&file, &data.data).expect("the project file");

    (scene.app.document_state).begin_branch_switch(root.clone());
    scene.app.begin_checkout("other".to_string());
    scene.save("a.snxsch", pair("NEW_A"));
    scene.save("b.snxsch", pair("NEW_B"));
    let rel = PathBuf::from("other/Other.snxprj");
    let done = SwitchDone {
        root,
        reopen: vec![rel.clone()],
        projects: vec![(rel, id), ("proj/ProjectA.snxprj".into(), scene.project)],
        ..switch_done(
            &scene,
            &["other/Other.snxprj", "proj/a.snxsch", "proj/b.snxsch"],
        )
    };
    // The references it reads are resolved below.
    drop(report_checkout(&mut scene, Ok(done.clone())));
    scene.open("a.snxsch", pair("EDITED"));
    let sheet = scene.folder.join("a.snxsch");
    scene.app.document_state.mark_document_dirty(&sheet);
    let refs = scene.app.resolve_sheet_refs_blocking();
    let resolved = ProjectGitMsg::ReopenRefsResolved {
        done: Box::new(done),
        result: refs,
    };
    let reopened = scene.app.update(resolved.into());
    run(&mut scene, reopened);
    assert!(scene.app.document_state.project_by_id(id).is_none());
    assert_refused_for_a(&mut scene);

    let reload = scene.app.start_disk_reload(sheet);
    run(&mut scene, reload);

    assert_eq!(pairs(&scene.answer()), ["NEW_A", "NEW_B"]);
}

/// With no switch, the open sheet counts as it is held.
#[test]
fn an_ordinary_reload_that_fails_does_not_refuse() {
    let mut scene = scene(&["a.snxsch"]);
    open_in_tab(&mut scene, "a.snxsch", pair("HELD"));
    let sheet = scene.folder.join("a.snxsch");
    std::fs::remove_file(&sheet).expect("removed");
    let reload = scene.app.start_disk_reload(sheet);
    run(&mut scene, reload);

    assert_eq!(pairs(&scene.answer()), ["HELD"]);
}

#[test]
fn a_renamed_sheet_is_still_behind_the_switch() {
    let mut saves = crate::persist::DocumentSaves::default();
    let (old, new) = (Path::new("/w/a.snxsch"), Path::new("/w/c.snxsch"));
    saves.note_behind_switch(old.to_path_buf());

    saves.rekey_disk_records(old, new, None);
    assert_eq!(saves.behind_switch().collect::<Vec<_>>(), [new]);

    saves.forget_disk_records(new);
    assert_eq!(saves.behind_switch().count(), 0);
}

#[test]
fn a_reload_that_never_lands_ends_in_a_refusal() {
    let mut scene = scene(&["a.snxsch", "b.snxsch"]);
    open_in_tab(&mut scene, "a.snxsch", pair("A"));
    scene.save("b.snxsch", pair("B"));
    scene.app.agent.read_wait = Duration::ZERO;
    let open = scene.folder.join("a.snxsch");
    drop(scene.app.start_disk_reload(open));

    let text = scene.refusal();

    assert!(text.contains("is still being read again"), "{text}");
    assert!(scene.read().is_empty());
}

/// A repository may hold the project folder or lie in it.
#[test]
fn only_a_switch_over_the_project_folder_holds_the_query() {
    let mut scene = scene(&["a.snxsch"]);
    scene.open("a.snxsch", pair("A"));
    scene.app.agent.read_wait = Duration::ZERO;
    let (base, folder) = (scene.base.path().to_path_buf(), scene.folder.clone());

    for root in [base.clone(), folder.clone(), folder.join("parts")] {
        scene.app.document_state.begin_branch_switch(root);
        let text = scene.refusal();
        assert!(text.contains("is still being read again"), "{text}");
    }
    let other = base.join("other");
    scene.app.document_state.begin_branch_switch(other);
    assert_eq!(pairs(&scene.answer()), ["A"]);
}
