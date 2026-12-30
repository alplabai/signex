//! A branch switch starts while a query reads. The checkout holds or drops
//! the landing of its work, and what it read never counts: the query gets
//! one outcome once the switch is over, whether that work lands or not. Only
//! the closed sheet differs between the branches here, so no reload runs and
//! nothing waits for time.

use std::time::Duration;

use iced::Task;

use super::{
    AFTER, CLOSED, PROJECT, Scene, WHOLE_READS, answered, brought_by, closed_sheet, refused,
    without_run, write_sheet,
};
use crate::app::Message;
use crate::app::command::CommandOutcome;

/// A running check blocks a switch, so its run is refused, not held.
const CHECKS: [&str; 2] = ["check_erc", "check_requirements"];

impl Scene {
    /// The checkout wrote the closed sheet and reports back.
    fn land_closed_sheet_switch(&mut self) -> Task<Message> {
        write_sheet(&self.folder, CLOSED, closed_sheet(AFTER));
        self.land_switch(&[CLOSED])
    }

    /// The one outcome of the request on `ticket`.
    fn only_outcome(&mut self, query: &str, mut ticket: u64) -> CommandOutcome {
        let outcome = self.finished(&mut ticket);
        let left = &self.app.document_state.agent_edits.finished;
        assert!(left.is_empty(), "`{query}` has one outcome: {left:?}");
        outcome.unwrap_or_else(|| panic!("`{query}` has no outcome"))
    }
}

#[test]
fn every_query_whose_work_lands_during_a_checkout_gets_one_outcome() {
    for (query, document) in WHOLE_READS {
        let mut scene = Scene::with_board();
        let (asked, work) = scene.ask(query, &scene.folder.join(document));
        let CommandOutcome::Deferred { ticket } = asked else {
            // It read all in one step and is answered.
            answered(query, asked);
            continue;
        };
        scene.begin_switch();
        let left = scene.step(work);
        let landed = scene.land_closed_sheet_switch();
        scene.settle(landed);
        scene.settle(left);

        let outcome = scene.only_outcome(query, ticket);
        assert!(scene.app.agent.readings.is_empty(), "{query}");
        if CHECKS.contains(&query) {
            let text = refused(query, outcome);
            assert!(text.contains("a branch switch was running"), "{text}");
            continue;
        }
        let read_again = without_run(answered(query, outcome));
        assert_eq!(read_again, scene.answer(query, document), "{query}");
    }
}

#[test]
fn every_query_whose_work_is_lost_in_a_checkout_gets_one_outcome() {
    for (query, document) in WHOLE_READS {
        let mut scene = Scene::with_board();
        let (asked, work) = scene.ask(query, &scene.folder.join(document));
        let CommandOutcome::Deferred { ticket } = asked else {
            continue;
        };
        if CHECKS.contains(&query) {
            continue;
        }
        scene.begin_switch();
        drop(work);
        let landed = scene.land_closed_sheet_switch();
        scene.settle(landed);

        let outcome = scene.only_outcome(query, ticket);
        let read_again = without_run(answered(query, outcome));
        assert_eq!(read_again, scene.answer(query, document), "{query}");
    }
}

/// Every file is as it was, so no open document is behind and none is read
/// again: with no time to wait, a query that waited would be refused.
#[test]
fn after_a_refused_switch_no_query_waits() {
    let mut scene = Scene::with_board();
    scene.app.agent.read_wait = Duration::ZERO;
    scene.begin_switch();
    let polls = scene.refuse_switch();
    scene.settle(polls);

    for (query, document) in WHOLE_READS {
        let asked = scene.ask(query, &scene.folder.join(document));
        assert!(!scene.is_waiting(), "{query}");
        let outcome = scene.outcome(asked, Task::none());

        answered(query, outcome);
    }
}

/// The query does not wait for work that no longer counts, and that work
/// does not answer it a second time.
#[test]
fn work_that_lands_after_the_query_was_answered_is_dropped() {
    let query = "query_power_tree";
    let mut scene = Scene::new();
    let (asked, work) = scene.ask(query, &scene.folder.join(PROJECT));
    let CommandOutcome::Deferred { ticket } = asked else {
        panic!("the read has not run: {asked:?}");
    };
    let late = brought_by(work);
    scene.begin_switch();
    let landed = scene.land_closed_sheet_switch();
    scene.settle(landed);
    answered(query, scene.only_outcome(query, ticket));

    let left = scene.report(late);
    scene.settle(left);

    assert!(scene.app.document_state.agent_edits.finished.is_empty());
    assert!(scene.app.agent.readings.is_empty());
}

/// Refused at the end of the switch, not when its work lands: that may be
/// never. The work does not take the place of the refusal.
#[test]
fn a_query_with_no_time_left_is_refused_without_its_work() {
    let query = "query_power_tree";
    let mut scene = Scene::new();
    scene.app.agent.read_wait = Duration::ZERO;
    let (asked, work) = scene.ask(query, &scene.folder.join(PROJECT));
    let CommandOutcome::Deferred { ticket } = asked else {
        panic!("the read has not run: {asked:?}");
    };
    let late = brought_by(work);
    scene.begin_switch();
    let landed = scene.land_closed_sheet_switch();
    scene.settle(landed);
    let left = scene.report(late);
    scene.settle(left);

    let text = refused(query, scene.only_outcome(query, ticket));
    assert!(text.contains("is still being read again"), "{text}");
}

/// With the open sheet to be read again too, the query waits with a timer of
/// its own, though its work is lost.
#[test]
fn a_query_whose_work_is_lost_waits_with_a_timer_for_the_reload() {
    let mut scene = Scene::new();
    let (_, work) = scene.ask("query_power_tree", &scene.folder.join(PROJECT));
    drop(work);
    assert!(!scene.is_waiting(), "its work runs");

    let _reloads = scene.switch();

    assert!(scene.is_waiting());
}
