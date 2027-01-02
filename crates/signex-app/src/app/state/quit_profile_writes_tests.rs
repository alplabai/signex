use super::*;

fn machine_rules(seq: u64) -> QuitProfileWrite {
    QuitProfileWrite {
        key: "user default".into(),
        seq,
        write: QueuedWrite::UserDefault(Default::default()),
    }
}

fn seqs(writes: &QuitProfileWrites) -> Vec<(u64, NotSavedAtQuit)> {
    (writes.rows.iter())
        .map(|(write, how)| (write.seq, *how))
        .collect()
}

#[test]
fn a_result_in_time_is_the_waits_to_report() {
    let slot = ResultSlot::default();
    assert_eq!(slot.deliver(7), None, "the wait reports it");
    assert_eq!(slot.collect(true), Collected::Ran(7));
}

#[test]
fn a_result_after_the_wait_gave_up_is_the_workers_to_report() {
    let slot: ResultSlot<u32> = ResultSlot::default();
    assert_eq!(slot.collect(false), Collected::GaveUp);
    assert_eq!(slot.deliver(7), Some(7), "the worker reports it");
}

#[test]
fn a_worker_that_ended_without_a_result_is_lost() {
    let slot: ResultSlot<u32> = ResultSlot::default();
    assert_eq!(slot.collect(true), Collected::Lost);
    assert_eq!(slot.deliver(7), Some(7), "a late result is still reported");
}

#[test]
fn a_run_lists_what_failed_and_drops_what_saved() {
    let mut writes = QuitProfileWrites::default();
    writes.record_timed_out(&[machine_rules(1), machine_rules(2)]);
    assert_eq!(
        seqs(&writes),
        vec![
            (1, NotSavedAtQuit::StillRunning),
            (2, NotSavedAtQuit::StillRunning)
        ]
    );

    writes.record_run(&[machine_rules(1), machine_rules(2)], &[2]);

    assert_eq!(seqs(&writes), vec![(2, NotSavedAtQuit::Failed)]);
}

#[test]
fn a_timeout_does_not_list_a_write_twice() {
    let mut writes = QuitProfileWrites::default();
    writes.record_run(&[machine_rules(1)], &[1]);
    writes.record_timed_out(&[machine_rules(1), machine_rules(2)]);
    assert_eq!(
        seqs(&writes),
        vec![
            (1, NotSavedAtQuit::Failed),
            (2, NotSavedAtQuit::StillRunning)
        ]
    );
}

/// Discard All takes the listed rows only (#4567): a late result changes an
/// agreed row without listing it again, and the next quit lists what is left.
#[test]
fn an_agreed_row_is_listed_again_by_the_next_quit_only() {
    let mut writes = QuitProfileWrites::default();
    writes.record_timed_out(&[machine_rules(1), machine_rules(2)]);
    writes.agree_to_discard();
    assert_eq!(seqs(&writes).len(), 2, "not listed, so not agreed to go");
    writes.asking = true;
    writes.agree_to_discard();
    assert!(seqs(&writes).is_empty());

    writes.record_run(&[machine_rules(1), machine_rules(2)], &[2]);
    assert!(seqs(&writes).is_empty(), "answered in this quit");

    writes.start_quit();
    assert_eq!(seqs(&writes), vec![(2, NotSavedAtQuit::Failed)]);
}

#[test]
fn only_failed_writes_are_taken_to_run_again() {
    let mut writes = QuitProfileWrites::default();
    writes.record_run(&[machine_rules(1)], &[1]);
    writes.record_timed_out(&[machine_rules(2)]);

    let taken: Vec<u64> = (writes.take_failed(|_| true).iter())
        .map(|write| write.seq)
        .collect();

    assert_eq!(taken, vec![1]);
    assert_eq!(seqs(&writes), vec![(2, NotSavedAtQuit::StillRunning)]);
}

#[test]
fn a_failed_write_that_may_not_run_again_stays_listed() {
    let mut writes = QuitProfileWrites::default();
    writes.record_run(&[machine_rules(1), machine_rules(3)], &[1, 3]);

    let taken: Vec<u64> = (writes.take_failed(|write| write.seq == 3).iter())
        .map(|write| write.seq)
        .collect();

    assert_eq!(taken, vec![3]);
    assert_eq!(seqs(&writes), vec![(1, NotSavedAtQuit::Failed)]);
}

#[test]
fn the_confirm_asks_only_while_writes_are_listed() {
    let mut writes = QuitProfileWrites {
        asking: true,
        ..Default::default()
    };
    assert!(!writes.is_asking(), "nothing listed");
    writes.record_run(&[machine_rules(1)], &[1]);
    assert!(writes.is_asking());
}
