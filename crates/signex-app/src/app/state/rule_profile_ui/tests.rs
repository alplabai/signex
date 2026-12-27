use super::*;
use crate::rule_profiles::RuleEdit;
use signex_types::project::ErcRules;

fn erc(rule: &str) -> ErcRules {
    let mut erc = ErcRules::default();
    erc.severity.insert(rule.into(), "error".into());
    erc
}

#[test]
fn writes_run_one_at_a_time_in_the_order_they_were_made() {
    let mut queue = ProfileWriteQueue::default();
    assert!(
        queue
            .submit("A", QueuedWrite::UserDefault(erc("a")))
            .is_some()
    );
    assert!(
        queue
            .submit("A", QueuedWrite::UserDefault(erc("b")))
            .is_none()
    );
    let edit = RuleEdit::PinCell(1, 1, signex_erc::Severity::Off);
    let other = QueuedWrite::ProfileEdit {
        name: "Other".into(),
        edit,
    };
    assert!(queue.submit("Other", other).is_none());
    assert_eq!(queue.pending().len(), 3);

    let second = queue.finished().expect("next");
    assert!(
        matches!(second.write, QueuedWrite::UserDefault(ref e) if e.severity.contains_key("b"))
    );
    let third = queue.finished().expect("next");
    assert!(matches!(third.write, QueuedWrite::ProfileEdit { .. }));
    assert!(queue.finished().is_none());
    assert!(queue.is_idle());
}

#[test]
fn a_dispatch_runs_once_even_if_run_twice() {
    let dir = tempfile::tempdir().unwrap();
    crate::rule_profiles::save_named_profile(dir.path(), "P", "1.0", ErcRules::default(), false)
        .unwrap();
    let mut queue = ProfileWriteQueue::default();
    let edit = QueuedWrite::ProfileEdit {
        name: "P".into(),
        edit: RuleEdit::PinCell(1, 1, signex_erc::Severity::Off),
    };
    let first = queue.submit("P", edit).unwrap();
    // Cycling a cell twice would undo it: a second run must not happen.
    assert!(matches!(
        first.run(dir.path()).unwrap(),
        WriteOutcome::Done(Some(_))
    ));
    assert_eq!(first.run(dir.path()).unwrap(), WriteOutcome::Skipped);
    let bytes = std::fs::read(dir.path().join("p.snxrules")).unwrap();
    let stored = RuleProfile::from_json_bytes(&bytes).unwrap();
    assert_eq!(stored.erc.pin_matrix.len(), 1);
}

// ---- pins for the move to the application core (ADR-0006) ----

/// The machine's rules with `unused_pin` at `severity`.
fn machine(severity: &str) -> ErcRules {
    let mut erc = ErcRules::default();
    erc.severity.insert("unused_pin".into(), severity.into());
    erc
}

/// A library holding the profile "P" with no rules of its own.
fn library_with_p() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    crate::rule_profiles::save_named_profile(dir.path(), "P", "1.0", ErcRules::default(), false)
        .unwrap();
    dir
}

fn cell_edit(name: &str) -> QueuedWrite {
    QueuedWrite::ProfileEdit {
        name: name.into(),
        edit: RuleEdit::PinCell(1, 1, signex_erc::Severity::Off),
    }
}

fn stored_p(dir: &Path) -> RuleProfile {
    RuleProfile::from_json_bytes(&std::fs::read(dir.join("p.snxrules")).unwrap()).unwrap()
}

/// The quit path or New Project can run a newer write of a profile before
/// the queue's worker reaches an older one; the older one is then skipped
/// and never lands over the newer one.
#[test]
fn an_older_write_of_a_profile_is_skipped_once_a_newer_one_of_it_ran() {
    let dir = tempfile::tempdir().unwrap();
    let mut queue = ProfileWriteQueue::default();
    let older = queue
        .submit("User Default", QueuedWrite::UserDefault(machine("error")))
        .unwrap();
    assert!(
        queue
            .submit("User Default", QueuedWrite::UserDefault(machine("off")))
            .is_none()
    );
    let newer = queue.finished().expect("the newer write starts");
    assert!(newer.seq > older.seq, "sequence numbers grow");

    assert_eq!(newer.run(dir.path()).unwrap(), WriteOutcome::Done(None));
    assert_eq!(older.run(dir.path()).unwrap(), WriteOutcome::Skipped);
    let stored = crate::rule_profiles::load_user_default(dir.path())
        .unwrap()
        .expect("written");
    assert_eq!(stored.erc.severity["unused_pin"], "off", "the newer one");
}

/// The skip is kept per profile, keyed by the lower-cased name: a newer
/// write of another profile skips nothing, a newer write under another
/// spelling of the same name does.
#[test]
fn the_skip_is_per_profile_and_ignores_the_case_of_the_name() {
    let dir = library_with_p();
    let mut queue = ProfileWriteQueue::default();
    let edit = queue.submit("P", cell_edit("P")).unwrap();
    let _ = queue.submit("User Default", QueuedWrite::UserDefault(machine("off")));
    let machine_write = queue.finished().unwrap();
    assert_eq!(
        machine_write.run(dir.path()).unwrap(),
        WriteOutcome::Done(None)
    );
    assert!(
        matches!(edit.run(dir.path()).unwrap(), WriteOutcome::Done(Some(_))),
        "a newer write of another profile does not skip this one"
    );

    let mut queue = ProfileWriteQueue::default();
    let first = queue
        .submit("User Default", QueuedWrite::UserDefault(machine("error")))
        .unwrap();
    let _ = queue.submit("USER default", QueuedWrite::UserDefault(machine("info")));
    let second = queue.finished().unwrap();
    assert_eq!(
        (first.key.as_str(), second.key.as_str()),
        ("user default", "user default")
    );
    let other = tempfile::tempdir().unwrap();
    assert_eq!(second.run(other.path()).unwrap(), WriteOutcome::Done(None));
    assert_eq!(first.run(other.path()).unwrap(), WriteOutcome::Skipped);
}

/// `pending` is the running write, then the waiting ones oldest first;
/// `finished` hands them out in that order. Nothing is merged: two writes
/// of one profile both stay queued.
#[test]
fn pending_is_the_running_write_then_the_waiting_ones_oldest_first() {
    let mut queue = ProfileWriteQueue::default();
    let _ = queue.submit("A", cell_edit("A"));
    let _ = queue.submit("B", cell_edit("B"));
    let _ = queue.submit("A", cell_edit("A"));
    let order: Vec<(String, u64)> = queue
        .pending()
        .iter()
        .map(|d| (d.key.clone(), d.seq))
        .collect();
    assert_eq!(
        order,
        [
            ("a".to_string(), 1),
            ("b".to_string(), 2),
            ("a".to_string(), 3)
        ],
        "running first, then by sequence"
    );
    assert_eq!(queue.running().map(|d| d.seq), Some(1));
    assert_eq!(queue.finished().map(|d| d.seq), Some(2));
    assert_eq!(queue.running().map(|d| d.seq), Some(2));
    assert_eq!(queue.pending().len(), 2, "the ended write left the queue");
}

/// The quit path's `drain` and the queue's own worker can hold the same
/// write at the same moment; it is applied once (a cell cycled twice
/// would undo the edit).
#[test]
fn two_runners_of_one_write_at_the_same_time_apply_it_once() {
    let dir = library_with_p();
    let mut queue = ProfileWriteQueue::default();
    let write = queue.submit("P", cell_edit("P")).unwrap();
    let barrier = std::sync::Barrier::new(2);
    let outcomes: Vec<WriteOutcome> = std::thread::scope(|scope| {
        let runners: Vec<_> = (0..2)
            .map(|_| {
                let (write, barrier, dir) = (write.clone(), &barrier, dir.path());
                scope.spawn(move || {
                    barrier.wait();
                    write.run(dir).unwrap()
                })
            })
            .collect();
        runners.into_iter().map(|r| r.join().unwrap()).collect()
    });
    let skipped = outcomes
        .iter()
        .filter(|o| **o == WriteOutcome::Skipped)
        .count();
    let done = outcomes
        .iter()
        .filter(|o| matches!(o, WriteOutcome::Done(Some(_))))
        .count();
    assert_eq!((done, skipped), (1, 1), "{outcomes:?}");
    assert_eq!(stored_p(dir.path()).erc.pin_matrix.len(), 1);
}

/// `drain` (quit, New Project) tries every write in order and reports every
/// failure, in order. A write that failed there counts as run: the queue's
/// worker is not let try it again and gets the drain's failure, even once
/// the write could land.
#[test]
fn drain_tries_every_write_reports_every_failure_in_order_and_a_failed_one_is_not_tried_again() {
    let dir = library_with_p();
    let mut queue = ProfileWriteQueue::default();
    let gone = queue.submit("Gone", cell_edit("Gone")).unwrap();
    let _ = queue.submit("P", cell_edit("P"));
    let _ = queue.submit("Lost", cell_edit("Lost"));

    let failed = drain(dir.path(), &queue.pending()).unwrap_err();
    let reported: Vec<(&str, u64)> = failed
        .0
        .iter()
        .map(|write| (write.key.as_str(), write.seq))
        .collect();
    assert_eq!(reported, [("gone", 1), ("lost", 3)], "{failed:?}");
    assert!(failed.0[0].why.contains("\"Gone\""), "{failed:?}");
    assert!(failed.0[1].why.contains("\"Lost\""), "{failed:?}");
    assert_eq!(
        stored_p(dir.path()).erc.pin_matrix.len(),
        1,
        "the write after the failure ran"
    );
    crate::rule_profiles::save_named_profile(dir.path(), "Gone", "1.0", ErcRules::default(), false)
        .unwrap();
    assert_eq!(gone.run(dir.path()), Err(failed.0[0].why.clone()));
    let stored = std::fs::read(dir.path().join("gone.snxrules")).unwrap();
    let stored = RuleProfile::from_json_bytes(&stored).unwrap();
    assert!(stored.erc.pin_matrix.is_empty(), "not tried again");
}

// ---- #4197 "Done when" ----

use signex_erc::Severity;

/// Set pin-matrix cell `(cell, cell)` of the profile `name`.
fn pin_cell(name: &str, cell: u8, severity: Severity) -> QueuedWrite {
    QueuedWrite::ProfileEdit {
        name: name.into(),
        edit: RuleEdit::PinCell(cell, cell, severity),
    }
}

/// The pin matrix a profile with no rules holds after only this edit.
fn matrix_after(cell: u8, severity: Severity) -> std::collections::BTreeMap<String, String> {
    let mut erc = ErcRules::default();
    RuleEdit::PinCell(cell, cell, severity).apply(&mut erc);
    erc.pin_matrix
}

/// Each write's outcome, by sequence number, as one runner saw it.
type Seen = Vec<(u64, Result<WriteOutcome, String>)>;

/// The queue's own worker: the running write, then each one `finished`
/// hands out.
fn work_off(dir: &Path, mut queue: ProfileWriteQueue) -> Seen {
    let mut seen = Vec::new();
    let mut next = queue.running();
    while let Some(write) = next {
        seen.push((write.seq, write.run(dir)));
        next = queue.finished();
    }
    seen
}

/// The worker, New Project and quit drain the same writes at the same
/// time, the two drains through `drain` as the app runs them
/// (`new_project.rs` seed, `wait_for_profile_writes_then`). Every write
/// is taken by exactly one runner, so nothing is owed afterwards, and
/// the newest write of each profile lands last.
///
/// `drain` reports only failures, so "applied at most once" is not
/// visible here for the drains; the gate's half of it is pinned by
/// `two_runners_of_one_write_at_the_same_time_apply_it_once`.
#[test]
fn worker_new_project_and_quit_drains_leave_nothing_owed_and_the_newest_write_last() {
    for round in 0..32 {
        let dir = library_with_p();
        let mut queue = ProfileWriteQueue::default();
        let _ = queue.submit("P", pin_cell("P", 1, Severity::Off)); // 1
        let _ = queue.submit("User Default", QueuedWrite::UserDefault(machine("error"))); // 2
        // New Project took its snapshot here.
        let new_project = queue.pending();
        let _ = queue.submit("p", pin_cell("P", 1, Severity::Error)); // 3
        let _ = queue.submit("USER DEFAULT", QueuedWrite::UserDefault(machine("off"))); // 4
        let quit = queue.pending();

        let barrier = std::sync::Barrier::new(3);
        let (b, d) = (&barrier, dir.path());
        let (np, qt) = (&new_project, &quit);
        let (worker, drains) = std::thread::scope(|scope| {
            let worker = scope.spawn(move || {
                b.wait();
                work_off(d, queue)
            });
            let new_project = scope.spawn(move || {
                b.wait();
                drain(d, np)
            });
            let quit = scope.spawn(move || {
                b.wait();
                drain(d, qt)
            });
            (
                worker.join().unwrap(),
                [new_project.join().unwrap(), quit.join().unwrap()],
            )
        });

        assert_eq!(drains, [Ok(()), Ok(())], "round {round}");
        let seqs: Vec<u64> = worker.iter().map(|(seq, _)| *seq).collect();
        assert_eq!(seqs, [1, 2, 3, 4], "round {round}: the worker ran in order");
        assert!(
            worker.iter().all(|(_, o)| o.is_ok()),
            "round {round}: {worker:?}"
        );
        for write in &quit {
            assert_eq!(
                write.run(dir.path()),
                Ok(WriteOutcome::Skipped),
                "round {round}: write {} is still owed",
                write.seq
            );
        }

        assert_ne!(
            matrix_after(1, Severity::Off),
            matrix_after(1, Severity::Error)
        );
        assert_eq!(
            stored_p(dir.path()).erc.pin_matrix,
            matrix_after(1, Severity::Error),
            "round {round}: the newest edit of P lands last"
        );
        let stored = crate::rule_profiles::load_user_default(dir.path())
            .unwrap()
            .expect("written");
        assert_eq!(stored.erc.severity["unused_pin"], "off", "round {round}");
    }
}

/// Two queued writes fail. The quit drain runs first, then New Project's,
/// then the queue's worker, each the way the app runs it. Every failure
/// must be reported by some runner; a skipped duplicate must not hide it.
#[test]
fn every_failed_write_is_reported_by_some_drain_or_the_worker() {
    let dir = library_with_p();
    let mut queue = ProfileWriteQueue::default();
    let _ = queue.submit("Gone", cell_edit("Gone"));
    let _ = queue.submit("P", cell_edit("P"));
    let _ = queue.submit("Lost", cell_edit("Lost"));
    let snapshot = queue.pending();

    let quit = drain(dir.path(), &snapshot);
    let new_project = drain(dir.path(), &snapshot);
    let worker = work_off(dir.path(), queue);
    assert!(
        matches!(&quit, Err(why) if why.contains("\"Gone\"")),
        "setup: the quit drain ran the writes: {quit:?}"
    );

    let reports: Vec<&String> = [&quit, &new_project]
        .into_iter()
        .filter_map(|r| r.as_ref().err())
        .flat_map(|failed| failed.0.iter().map(|write| &write.why))
        .chain(worker.iter().filter_map(|(_, o)| o.as_ref().err()))
        .collect();
    for name in ["\"Gone\"", "\"Lost\""] {
        assert!(
            reports.iter().any(|why| why.contains(name)),
            "the failure of {name} is reported: {reports:?}, worker {worker:?}"
        );
    }
}

/// One headless sequence: rapid edits of one profile, a case variant of
/// its name, a second profile and the machine's rules, interleaved, with
/// a drain in the middle. The queue keeps the order they were made in,
/// the newest edit of each profile wins, and the second profile holds
/// only its own edit.
#[test]
fn mixed_edits_keep_their_order_the_newest_per_profile_wins_and_profiles_stay_apart() {
    let dir = library_with_p();
    crate::rule_profiles::save_named_profile(dir.path(), "Q", "1.0", ErcRules::default(), false)
        .unwrap();
    assert_ne!(
        matrix_after(2, Severity::Warning),
        Default::default(),
        "setup: Q's edit changes its file"
    );
    let mut queue = ProfileWriteQueue::default();
    let _ = queue.submit("P", pin_cell("P", 1, Severity::Off)); // 1
    let _ = queue.submit("User Default", QueuedWrite::UserDefault(machine("error"))); // 2
    let _ = queue.submit("p", pin_cell("P", 1, Severity::Error)); // 3
    let _ = queue.submit("Q", pin_cell("Q", 2, Severity::Warning)); // 4
    let order: Vec<(String, u64)> = queue
        .pending()
        .iter()
        .map(|d| (d.key.clone(), d.seq))
        .collect();
    assert_eq!(
        order,
        [
            ("p".to_string(), 1),
            ("user default".to_string(), 2),
            ("p".to_string(), 3),
            ("q".to_string(), 4)
        ],
        "the order they were made in, keys lower-cased"
    );

    // A drain (quit, New Project) runs them all now.
    drain(dir.path(), &queue.pending()).unwrap();

    let _ = queue.submit("P", pin_cell("P", 1, Severity::Info)); // 5
    let _ = queue.submit("user default", QueuedWrite::UserDefault(machine("off"))); // 6

    let seen = work_off(dir.path(), queue);
    let outcomes: Vec<(u64, bool)> = seen
        .iter()
        .map(|(seq, o)| (*seq, *o == Ok(WriteOutcome::Skipped)))
        .collect();
    assert_eq!(
        outcomes,
        [
            (1, true),
            (2, true),
            (3, true),
            (4, true),
            (5, false),
            (6, false)
        ],
        "the worker skips what the drain ran and runs the rest in order: {seen:?}"
    );
    assert!(seen.iter().all(|(_, o)| o.is_ok()), "{seen:?}");

    let newest_p = matrix_after(1, Severity::Info);
    assert_ne!(newest_p, matrix_after(1, Severity::Off));
    assert_ne!(newest_p, matrix_after(1, Severity::Error));
    assert_eq!(
        stored_p(dir.path()).erc.pin_matrix,
        newest_p,
        "the newest edit of P wins"
    );
    let q = RuleProfile::from_json_bytes(&std::fs::read(dir.path().join("q.snxrules")).unwrap())
        .unwrap();
    assert_eq!(
        q.erc.pin_matrix,
        matrix_after(2, Severity::Warning),
        "Q holds its own edit and none of P's"
    );
    let stored = crate::rule_profiles::load_user_default(dir.path())
        .unwrap()
        .expect("written");
    assert_eq!(
        stored.erc.severity["unused_pin"], "off",
        "the newest machine rules win"
    );
}

// ---- a write that already ran comes back as it ended ----

/// The worker runs write 1 of P and it fails, through the gate's hook: the
/// hook fails one run only, so a second run would land the edit. A drain
/// (New Project, quit) then meets the write before the queue has ended it.
/// The drain reports the worker's failure with its reason and does not run
/// the edit again. Once the queue ends the write, the gate lets go of its
/// end, but a dispatch joined before still gets the failure.
#[test]
fn a_drain_after_the_worker_failed_a_write_reports_that_failure_and_never_runs_it_again() {
    let dir = library_with_p();
    let mut queue = ProfileWriteQueue::default();
    let worker = queue.submit("P", cell_edit("P")).unwrap();
    queue.gate.fail_write(worker.seq, "disk full");
    assert_eq!(worker.run(dir.path()), Err("disk full".to_string()));

    let drained = drain(dir.path(), &queue.pending());

    let failed = FailedWrite {
        key: "p".into(),
        seq: worker.seq,
        target: ProfileWriteTarget::LibraryProfile,
        why: "disk full".into(),
    };
    assert_eq!(drained, Err(FailedWrites(vec![failed])));
    assert_eq!(
        worker.run(dir.path()),
        Err("disk full".to_string()),
        "every runner gets the same failure"
    );
    assert!(
        stored_p(dir.path()).erc.pin_matrix.is_empty(),
        "the file is unchanged: the edit was not run again"
    );

    assert_eq!(queue.gate.kept_failures(), 1);
    assert!(queue.finished().is_none(), "the queue ended the write");
    assert_eq!(queue.gate.kept_failures(), 0, "the gate let go of it");
    assert_eq!(
        worker.run(dir.path()),
        Err("disk full".to_string()),
        "a copy joined before still holds the failure"
    );
    assert!(stored_p(dir.path()).erc.pin_matrix.is_empty());
}

/// The worker fails the write of profile "A", which no library holds, so
/// the file write itself fails. A drain over A's write and P's then reports
/// A's failure only, and lands P's: one profile's failure neither blocks
/// nor fails another's.
#[test]
fn a_failed_write_of_one_profile_neither_blocks_nor_fails_another_profiles_write() {
    let dir = library_with_p();
    let mut queue = ProfileWriteQueue::default();
    let a = queue.submit("A", cell_edit("A")).unwrap();
    let _ = queue.submit("P", cell_edit("P"));
    let why = a.run(dir.path()).unwrap_err();
    assert!(why.contains("\"A\""), "setup: A's file write failed: {why}");

    let drained = drain(dir.path(), &queue.pending());

    let failed = drained.expect_err("A's failure is reported");
    let reported: Vec<(&str, u64, &str)> = failed
        .0
        .iter()
        .map(|w| (w.key.as_str(), w.seq, w.why.as_str()))
        .collect();
    assert_eq!(reported, [("a", a.seq, why.as_str())], "only A");
    assert_eq!(
        stored_p(dir.path()).erc.pin_matrix,
        matrix_after(1, Severity::Off),
        "P's write landed in the same drain"
    );
}

/// A snapshot (New Project) holds write 1 of P. The worker fails it, logs
/// it and the queue ends it; then more logged failures end than the gate
/// remembers, so the gate alone would log write 1 again. The snapshot's
/// copy reads the logged mark from its own end and does not.
#[test]
fn a_late_copy_keeps_the_logged_mark_after_the_gate_forgot_it() {
    let dir = library_with_p();
    let mut queue = ProfileWriteQueue::default();
    let worker = queue.submit("P", cell_edit("P")).unwrap();
    let snapshot = queue.pending();
    queue.gate.fail_write(worker.seq, "disk full");
    assert_eq!(worker.run(dir.path()), Err("disk full".to_string()));
    assert!(worker.claim_log(), "setup: the worker logs it");
    assert!(queue.finished().is_none(), "setup: the queue ended it");

    for _ in 0..=LOGGED_ENDED_KEPT {
        let gone = queue.submit("Gone", cell_edit("Gone")).unwrap();
        assert!(gone.run(dir.path()).is_err(), "setup: no such profile");
        assert!(gone.claim_log(), "setup");
        assert!(queue.finished().is_none(), "setup");
    }
    assert!(
        queue.gate.claim_log(worker.seq),
        "setup: the gate no longer remembers write 1 as logged"
    );

    assert_eq!(snapshot[0].run(dir.path()), Err("disk full".to_string()));
    assert!(!snapshot[0].claim_log(), "logged once, by the worker");
    assert!(
        stored_p(dir.path()).erc.pin_matrix.is_empty(),
        "not run again"
    );
}
