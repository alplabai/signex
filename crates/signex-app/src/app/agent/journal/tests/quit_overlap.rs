//! #4229 (independent review): what is taken from the quit's collecting
//! counts as running in the same step, so no quit sees the lines gone with
//! an idle gate and ends its flush; and two quit flushes on one gate (a
//! second quit request while the first runs) share one job per project.

use std::sync::mpsc;

use super::super::gate::Took;
use super::after_quit_waits::{LIMIT, quit_takes, run_quit};
use super::lock_held::lock_held_elsewhere;
use super::rebind::{Scene, scene};
use super::rename_wait::commands_in;
use crate::app::handlers::menu::export::settle;

/// Watch what is taken from the collecting of `scene`'s gate.
fn watch(scene: &Scene) -> mpsc::Receiver<Took> {
    let (taken, told) = mpsc::channel();
    (scene.app.agent.journal).watch_offers(Box::new(|_| ()), taken);
    told
}

/// The next take reported, by the quit (`by_quit`) or a close.
fn next_take(told: &mpsc::Receiver<Took>, by_quit: bool) -> Took {
    loop {
        let took = told.recv_timeout(LIMIT).expect("a take was reported");
        if took.by_quit == by_quit {
            return took;
        }
    }
}

/// The quit's loop takes a collected line with nothing else running: the
/// gate is not idle right after the take, so another quit flush cannot
/// end its collecting there.
#[test]
fn the_quits_take_counts_its_lines_running_in_the_same_step() {
    let mut scene = scene();
    let told = watch(&scene);
    let quit = quit_takes(&mut scene);
    let _never_run = scene.line("late");

    let quit = run_quit(quit);
    let took = next_take(&told, true);

    assert!(!took.idle, "the gate was idle right after the quit's take");
    assert_eq!(quit.recv_timeout(LIMIT).as_deref(), Ok(&[][..]));
    assert_eq!(commands_in(&scene.old, &["late"]), ["late"]);
}

/// A close takes a line collected for the quit with nothing else running:
/// it counted itself running before the take, so the quit cannot see the
/// line gone with an idle gate.
#[test]
fn a_close_counts_itself_running_before_it_takes_the_quits_lines() {
    let mut scene = scene();
    let told = watch(&scene);
    let quit = quit_takes(&mut scene);
    let _never_run = scene.line("late");

    let project = scene.project;
    let flush = (scene.app.agent.journal).close_flush(project, Vec::new());
    let took = next_take(&told, false);
    let closed = flush.map(|flush| flush.run_within(LIMIT));

    assert!(!took.idle, "the gate was idle right after the close's take");
    assert_eq!(closed.as_deref(), Some(&[][..]));
    assert_eq!(quit.run_within(LIMIT), Vec::<String>::new());
    assert_eq!(commands_in(&scene.old, &["late"]), ["late"]);
}

/// Two quit flushes on one gate, the lock held elsewhere: the first's job
/// waits on it with a line; a second quit request starts a second flush,
/// then a line is queued. One job per project at a time, every line
/// written once in order, and neither flush says anything.
#[test]
fn two_quit_flushes_share_one_job_per_project() {
    let mut scene = scene();
    let said = scene.said_for_old();
    let told = watch(&scene);
    let held = lock_held_elsewhere(&scene.old);
    scene.held(scene.project, "taken");
    let first = run_quit(quit_takes(&mut scene));
    next_take(&told, true);

    let second = run_quit(quit_takes(&mut scene));
    let late = scene.line("late");
    settle(&mut scene.app, late);
    drop(held);
    let first = first.recv_timeout(LIMIT * 2).expect("the first quit ended");
    let second = second
        .recv_timeout(LIMIT * 2)
        .expect("the second quit ended");

    assert!(first.is_empty(), "the first quit said nothing: {first:?}");
    assert!(
        second.is_empty(),
        "the second quit said nothing: {second:?}"
    );
    assert_eq!(scene.said_for_old(), said, "nothing was said");
    let all = ["before", "taken", "late"];
    assert_eq!(commands_in(&scene.old, &all), all);
    let most = scene.app.agent.journal.most_quit_jobs(scene.project);
    assert_eq!(most, 1, "quit jobs alive at once for the project");
}
