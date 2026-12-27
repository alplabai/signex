//! #4230: a commit's mark waits for the very lines queued by then, not for
//! a count of lines: a line queued after the mark, written first, cannot
//! stand in for one queued before it that is still being written.

use std::time::Duration;

use super::super::Journal;
use super::super::tests_support::queue_line_for;
use super::rebind::{edit_line, scene};
use super::rename_wait::{deliver, run_later};

/// Long enough to tell a wait that ended from one that did not; no test
/// waits for it to pass.
const LIMIT: Duration = Duration::from_secs(5);

/// How long a wait that must not end yet is given.
const NOT_YET: Duration = Duration::from_millis(100);

#[test]
fn an_admission_line_queued_after_the_mark_does_not_end_the_wait_for_an_edit() {
    let mut scene = scene();
    let in_flight = scene.line("in-flight");
    let mark = scene.app.agent.journal.mark(&scene.old);
    let admission = queue_line_for(
        &mut scene.app,
        scene.project,
        Journal::Admission,
        edit_line("after-the-mark"),
    );
    deliver(&mut scene, run_later(admission));

    let ended_early = mark.wait(NOT_YET);

    deliver(&mut scene, run_later(in_flight));
    assert!(
        !ended_early,
        "the edit line queued before the mark was not written yet"
    );
    assert!(mark.wait(LIMIT), "the edit line is written now");
}
