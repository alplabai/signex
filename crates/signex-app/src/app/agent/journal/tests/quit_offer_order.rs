//! #4229 (final review): lines taken back for a bind wait again in id
//! order across both queues, so the bind's answer offers each project's
//! lines to the quit in id order and no quit job waits for a line still
//! collected behind it. The interleaving is fixed by a hook on the offer.

use std::sync::mpsc;
use std::time::Duration;

use super::super::Journal;
use super::super::gate::Took;
use super::after_quit_waits::{LIMIT, quit_takes, run_quit};
use super::rebind::{Scene, edit_line, scene};
use super::rename_wait::commands_in;
use crate::app::handlers::menu::export::settle;

/// The close's limit here: a close that waits for a line nobody writes
/// runs into it.
const CLOSE_LIMIT: Duration = Duration::from_secs(1);

/// The edit lines `e1`, `e3` and the admission line `a2` between them,
/// queued with no task started, then taken back for a bind; the quit takes
/// the lines and runs. Before the bind answers, a hook holds the offer of
/// `a2`, when `e3` was offered first, until the quit has taken `e3`. What
/// the quit says, once it ends.
fn bind_answers_during_the_quit(scene: &mut Scene) -> mpsc::Receiver<Vec<String>> {
    let project = scene.project;
    scene.held(project, "e1");
    let file = scene.old.join("Foo.snxprj");
    let subject = scene.app.agent_subject();
    (scene.app).hold_journal_line(&file, Journal::Admission, edit_line("a2"), subject);
    scene.held(project, "e3");
    let ids = scene.app.agent.journal.open_line_ids(project);
    let [_, a2, e3] = ids[..] else {
        panic!("three lines open: {ids:?}");
    };
    scene.app.journal_bind_started(project);
    let quit = run_quit(quit_takes(scene));
    let (taken, told) = mpsc::channel::<Took>();
    let mut e3_offered = false;
    let hook = move |id: u64| {
        if id == e3 {
            e3_offered = true;
        } else if id == a2 && e3_offered {
            while let Ok(took) = told.recv_timeout(LIMIT) {
                if took.by_quit && took.ids.contains(&e3) {
                    break;
                }
            }
        }
    };
    (scene.app.agent.journal).watch_offers(Box::new(hook), taken);
    let answered = scene.app.journal_bind_finished(project, true);
    settle(&mut scene.app, answered);
    quit
}

/// Whether the admission journal of `scene` holds the line `a2`.
fn admission_written(scene: &Scene) -> bool {
    let path = scene
        .old
        .join(".signex")
        .join(Journal::Admission.file_name());
    std::fs::read_to_string(path).is_ok_and(|text| text.contains("\"command\":\"a2\""))
}

/// a. The bind answers while the quit runs: every line is written, in
/// order, and nothing is said.
#[test]
fn lines_taken_back_for_a_bind_reach_the_quit_in_id_order() {
    let mut scene = scene();
    let said = scene.said_for_old();

    let quit = bind_answers_during_the_quit(&mut scene);
    let quitted = quit.recv_timeout(LIMIT * 2).expect("the quit ended");

    assert!(quitted.is_empty(), "the quit said nothing: {quitted:?}");
    assert_eq!(scene.said_for_old(), said, "nothing was said");
    let all = ["before", "e1", "e3"];
    assert_eq!(commands_in(&scene.old, &all), all);
    assert!(admission_written(&scene), "a2 was written");
}

/// b. The same, then the project closes while the quit still runs: the
/// close takes what is collected and waits for no line only it could
/// write; nothing is said and every line is written.
#[test]
fn a_close_after_the_bind_answers_during_the_quit_writes_every_line() {
    let mut scene = scene();
    let said = scene.said_for_old();

    let quit = bind_answers_during_the_quit(&mut scene);
    let project = scene.project;
    let mut taken = scene.app.agent.journal.take_project(project);
    taken.extend(scene.app.agent.admission_journal.take_project(project));
    let flush = (scene.app.agent.journal).close_flush(project, taken);
    let closed = flush
        .map(|flush| flush.run_within(CLOSE_LIMIT))
        .unwrap_or_default();
    let quitted = quit.recv_timeout(LIMIT * 2).expect("the quit ended");

    assert!(closed.is_empty(), "the close said nothing: {closed:?}");
    assert!(quitted.is_empty(), "the quit said nothing: {quitted:?}");
    assert_eq!(scene.said_for_old(), said, "nothing was said");
    let all = ["before", "e1", "e3"];
    assert_eq!(commands_in(&scene.old, &all), all);
    assert!(admission_written(&scene), "a2 was written");
}
