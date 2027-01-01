//! #4300: a check gives up at its next step once its workers say stop, and
//! then gives no report; with no stop it runs whole.

use std::sync::atomic::{AtomicUsize, Ordering};

use signex_types::pcb::PcbBoard;

use super::run_after_tests::{Numbers, crowded_board};
use super::*;

/// One worker that says stop from its `from`th question on (none: never),
/// counting the questions.
struct StopAt {
    from: Option<usize>,
    asked: AtomicUsize,
}

impl StopAt {
    fn new(from: Option<usize>) -> Self {
        Self {
            from,
            asked: AtomicUsize::new(0),
        }
    }
}

impl Workers for StopAt {
    fn run(&self, count: usize, job: &(dyn Fn(usize) + Sync)) {
        OneWorker.run(count, job);
    }

    fn stopped(&self) -> bool {
        let asked = self.asked.fetch_add(1, Ordering::Relaxed);
        self.from.is_some_and(|from| asked >= from)
    }
}

fn check(board: &PcbBoard, workers: &dyn Workers) -> Result<DrcReport, RunError> {
    run_on(board, &DrcRules::new(200_000), &BodyModels::new(), workers)
}

#[test]
fn a_check_stops_at_any_of_its_steps_and_gives_no_report() {
    let board = crowded_board(&mut Numbers(1));
    let whole = StopAt::new(None);
    let report = check(&board, &whole).expect("runs whole");
    assert!(
        report == check(&board, &OneWorker).expect("a report"),
        "same"
    );
    let steps = whole.asked.into_inner();
    assert!(steps > 2, "it asks between its steps: {steps}");

    for from in 0..steps {
        let stop = StopAt::new(Some(from));
        let stopped = check(&board, &stop).err();
        assert_eq!(stopped, Some(RunError::Stopped), "at step {from}");
        assert_eq!(stop.asked.into_inner(), from + 1, "none after step {from}");
    }
}
