//! `query_unrouted_connections`, pinned before and after it moved into the
//! core: the whole answer, the words and the order of its refusals, and that
//! a refused query starts no board job.

use serde_json::json;
use signex_i18n::{RenderTranslatable, ids};

use super::unrouted_tests::{answered, board, deferred, open_board, run_held};
use crate::app::command::CommandOutcome;
use crate::app::state::JobTicket;
use crate::app::{Message, PcbMsg, Signex};

/// The board jobs started, and the queries that wait for one.
fn jobs_and_waits(app: &Signex) -> (u64, usize) {
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    (ratsnest.jobs_started(), ratsnest.waiting_counts())
}

#[test]
fn the_whole_answer_of_one_net() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, path) = open_board(&dir, board(true));

    let answer = answered(&mut app, &path, &["net= vcc "]);

    assert_eq!(
        answer,
        json!({
            "document": "board.snxpcb",
            "count": 1,
            "connections": [{
                "net": "VCC",
                "net_number": 2,
                "from": {"designator": "R1", "pad": "2", "at_mm": [10.0, 69.0]},
                "to": {"designator": "R2", "pad": "2", "at_mm": [20.0, 69.0]},
                "length_mm": 10.0,
                "pour_will_connect": false,
                "failed_pours": [],
            }],
            "coverage_complete": true,
            "failed_pours": [],
        })
    );
}

/// The net is looked up before the counts: a wrong name is refused at once,
/// also while no counts are kept, and starts no job.
#[test]
fn a_net_the_board_does_not_have_is_refused_before_any_job() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, path) = open_board(&dir, board(true));
    let before = jobs_and_waits(&app);

    let (outcome, _) = run_held(&mut app, &path, &["net=NOPE"]);

    let CommandOutcome::Disabled { reason } = outcome else {
        panic!("an unknown net is refused at once: {outcome:?}");
    };
    assert_eq!(reason.render_en_us(), "board.snxpcb has no net named NOPE");
    assert_eq!(jobs_and_waits(&app), before);
}

/// The job of a revision failed: the next query of that revision is refused
/// at once and starts no second job.
#[test]
fn a_revision_whose_job_failed_is_refused_without_another_job() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, path) = open_board(&dir, board(true));
    let (_, _held) = deferred(&mut app, &path, &[]);
    let (failed, revision, job) = (app.interaction_state.pcb_ratsnest.jobs_in_flight())
        .into_iter()
        .find(|(at, ..)| *at == path)
        .expect("the job the query waits for");
    let _ = app.update(Message::Pcb(PcbMsg::BoardWorkDone {
        key: (failed, revision),
        job,
        result: Err("the worker stopped".into()),
        ticket: JobTicket::default(),
    }));
    let before = jobs_and_waits(&app);

    let (outcome, _) = run_held(&mut app, &path, &[]);

    let CommandOutcome::Disabled { reason } = outcome else {
        panic!("no counts can come for this revision: {outcome:?}");
    };
    assert_eq!(reason.id(), Some(ids::BOARD_STATUS_UNROUTED_NOT_WORKED_OUT));
    assert!(
        reason.render_en_us().contains(&path.display().to_string()),
        "it names the board"
    );
    assert_eq!(jobs_and_waits(&app), before);
}

/// A run with no window works the counts out in the call and keeps them.
#[test]
fn a_run_with_no_window_answers_at_once_and_keeps_the_counts() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, path) = open_board(&dir, board(true));
    app.interaction_state.pcb_ratsnest.run_inline();
    let before = jobs_and_waits(&app);

    let (outcome, _) = run_held(&mut app, &path, &[]);

    let CommandOutcome::Answered(answer) = outcome else {
        panic!("answered in the call: {outcome:?}");
    };
    assert_eq!(answer["count"], 3, "{answer}");
    assert_eq!(jobs_and_waits(&app), before);
    let revision = app.board_revision(&path);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(ratsnest.counts_for(&path, revision).is_some(), "kept");
}
