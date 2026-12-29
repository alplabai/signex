//! #3971: the board job lands only on the board revision it was started
//! for, one job per board runs at a time, and it computes what the inline
//! refresh computes. Pure: the jobs run on this thread.

use std::path::PathBuf;
use std::sync::Arc;

use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::Landed;
use crate::app::state::{PcbRatsnest, RatsnestKey};

/// U1 with a net-1 pad at (8, 10) and a net-2 pad at (12, 10), a net-1
/// pad far off at (40, 10); a net-1 pour over the top and a net-2 pour of
/// a higher priority it clears. The app-level board job tests use it too.
pub(crate) fn poured_board() -> PcbBoard {
    let pad = |n: u128, x: f64, net: u32| {
        serde_json::json!({
            "uuid": Uuid::from_u128(n), "number": n.to_string(), "pad_type": "smd",
            "shape": "rect", "position": {"x": x, "y": 0.0}, "size": {"x": 1.0, "y": 1.0},
            "drill": null, "layers": ["TopCopper"], "net": {"number": net, "name": net.to_string()}
        })
    };
    let pour = |n: u128, net: u32, priority: u32, [x0, y0, x1, y1]: [f64; 4]| {
        serde_json::json!({
            "uuid": Uuid::from_u128(n), "net": net, "net_name": net.to_string(),
            "layer": "TopCopper", "fill_type": "pour", "priority": priority, "clearance": 0.3,
            "outline": [{"x": x0, "y": y0}, {"x": x1, "y": y0}, {"x": x1, "y": y1}, {"x": x0, "y": y1}]
        })
    };
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "thickness": 1.6,
        "layers": [{"id": 0, "name": "TopCopper", "layer_type": "signal"}],
        "nets": [{"number": 1, "name": "1"}, {"number": 2, "name": "2"}],
        "footprints": [{
            "uuid": Uuid::from_u128(0x10), "reference": "U1", "position": {"x": 10.0, "y": 10.0},
            "rotation": 0.0, "layer": "TopCopper",
            "pads": [pad(0x11, -2.0, 1), pad(0x12, 2.0, 2), pad(0x13, 30.0, 1)]
        }],
        "zones": [
            pour(0x21, 1, 0, [0.0, 0.0, 50.0, 20.0]),
            pour(0x22, 2, 5, [20.0, 5.0, 30.0, 15.0]),
        ],
    }))
    .unwrap()
}

fn key(name: &str, revision: u64) -> RatsnestKey {
    (PathBuf::from(name), revision)
}

/// A ratsnest that runs its work as jobs.
fn jobs() -> PcbRatsnest {
    let mut ratsnest = PcbRatsnest::default();
    ratsnest.run_jobs();
    ratsnest
}

type Worked = (u64, Result<Arc<super::BoardWorked>, String>);

/// Start the job of `at` on `board` and run it here: its id and result.
fn worked(ratsnest: &mut PcbRatsnest, at: &RatsnestKey, board: &PcbBoard) -> Worked {
    let job = ratsnest.start_job(at, board).expect("a job starts");
    (job.id(), Ok(Arc::new(job.run())))
}

/// Land `worked`, started for `at`, with `active` in view.
fn land(
    ratsnest: &mut PcbRatsnest,
    active: Option<&RatsnestKey>,
    at: &RatsnestKey,
    (job, result): Worked,
) -> Landed {
    ratsnest.land_job(active, at.clone(), job, result)
}

#[test]
fn a_result_for_the_board_in_view_is_installed() {
    let board = poured_board();
    let mut ratsnest = jobs();
    let a1 = key("a.snxpcb", 1);
    assert!(ratsnest.is_pending(&a1));
    let result = worked(&mut ratsnest, &a1, &board);
    assert!(ratsnest.job_in_flight(&a1.0));
    assert_eq!(
        land(&mut ratsnest, Some(&a1), &a1, result),
        Landed::Installed
    );
    assert!(!ratsnest.job_in_flight(&a1.0));
    assert!(!ratsnest.is_pending(&a1));
    assert!(ratsnest.fills_for(&a1).is_some_and(|f| !f.is_empty()));
    assert!(ratsnest.counts_for(&a1.0, 1).is_some());
    assert!(ratsnest.holds(&a1.0));
}

/// #4299: a job keeps the pours' board-edge gaps, refills only from fills
/// made with the same gaps, and what it installs is held with its gaps for
/// the check of the same board.
#[test]
fn a_job_keeps_the_edge_gaps_and_refills_only_from_fills_with_the_same() {
    let mut board = poured_board();
    let corners = [(0.0, 0.0), (50.0, 0.0), (50.0, 20.0), (0.0, 20.0)];
    board.outline = corners.map(|(x, y)| Point::new(x, y)).to_vec();
    let gaps = pcb_geom::EdgeGaps::of_pours(&board, |_, _| 500_000);
    let mut ratsnest = jobs();
    let (a1, a2) = (key("a.snxpcb", 1), key("a.snxpcb", 2));
    let plain = worked(&mut ratsnest, &a1, &board);
    land(&mut ratsnest, Some(&a1), &a1, plain);
    assert_eq!(ratsnest.edge_gaps_of(&a1.0), pcb_geom::EdgeGaps::none());

    let job = (ratsnest.start_job(&a2, &board))
        .expect("a job starts")
        .keeping_edges(gaps.clone());
    let id = job.id();
    let kept = job.run();
    assert_eq!(
        *kept.fills,
        pcb_geom::zone_fills_keeping_edges(&board, &gaps),
        "the base without gaps is not refilled from"
    );
    assert_ne!(*kept.fills, pcb_geom::zone_fills(&board));
    land(&mut ratsnest, Some(&a2), &a2, (id, Ok(Arc::new(kept))));
    assert_eq!(ratsnest.edge_gaps_of(&a2.0), gaps);
    let drawn = ratsnest.drawn().expect("the board is drawn");
    assert_eq!(drawn.of(&board).expect("this board").gaps, &gaps);
}

#[test]
fn a_result_for_an_older_revision_is_dropped_but_its_counts_kept() {
    let board = poured_board();
    let mut ratsnest = jobs();
    let (a1, a2) = (key("a.snxpcb", 1), key("a.snxpcb", 2));
    let result = worked(&mut ratsnest, &a1, &board);
    assert_eq!(land(&mut ratsnest, Some(&a2), &a1, result), Landed::Dropped);
    assert!(ratsnest.fills_for(&a1).is_none());
    assert!(ratsnest.fills_of(&a1.0).is_none(), "nothing drawn for it");
    assert!(ratsnest.lines().is_empty());
    assert!(
        ratsnest.counts_for(&a1.0, 1).is_some(),
        "the counts land per board"
    );
    assert!(ratsnest.is_pending(&a2));
    assert!(!ratsnest.job_in_flight(&a1.0), "the next job may start");
}

#[test]
fn a_result_for_another_board_or_with_no_board_in_view_is_dropped() {
    let board = poured_board();
    let a1 = key("a.snxpcb", 1);
    for active in [Some(key("b.snxpcb", 1)), None] {
        let mut ratsnest = jobs();
        let result = worked(&mut ratsnest, &a1, &board);
        let landed = land(&mut ratsnest, active.as_ref(), &a1, result);
        assert_eq!(landed, Landed::Dropped, "{active:?}");
        assert!(!ratsnest.holds(&a1.0));
        assert!(ratsnest.counts_for(&a1.0, 1).is_some());
    }
}

#[test]
fn an_older_result_does_not_replace_newer_counts() {
    let board = poured_board();
    let mut ratsnest = jobs();
    let (a1, a2) = (key("a.snxpcb", 1), key("a.snxpcb", 2));
    let old = worked(&mut ratsnest, &a1, &board);
    land(&mut ratsnest, Some(&a2), &a1, old);
    let new = worked(&mut ratsnest, &a2, &board);
    land(&mut ratsnest, Some(&a2), &a2, new);
    let stale = Ok(Arc::new(super::BoardJob::new(board.clone(), None).run()));
    land(&mut ratsnest, Some(&a2), &a1, (0, stale));
    assert!(ratsnest.counts_for(&a1.0, 2).is_some());
}

#[test]
fn a_failed_job_clears_pending_keeps_the_last_fills_and_waits_for_a_repour() {
    let board = poured_board();
    let mut ratsnest = jobs();
    let (a1, a2) = (key("a.snxpcb", 1), key("a.snxpcb", 2));
    let result = worked(&mut ratsnest, &a1, &board);
    land(&mut ratsnest, Some(&a1), &a1, result);
    let kept = ratsnest.fills_of(&a1.0).cloned().expect("filled");
    let job = ratsnest.start_job(&a2, &board).expect("a job starts");
    let failed = (job.id(), Err("worker panicked".into()));
    let landed = land(&mut ratsnest, Some(&a2), &a2, failed);
    assert_eq!(landed, Landed::Failed("worker panicked".into()));
    assert!(
        !ratsnest.is_pending(&a2),
        "no pending state outlives its job"
    );
    assert!(!ratsnest.job_in_flight(&a2.0));
    assert_eq!(
        ratsnest.fills_of(&a2.0),
        Some(&kept),
        "the last good fills stay"
    );
    assert!(
        ratsnest.start_job(&a2, &board).is_none(),
        "not started again by itself"
    );
    ratsnest.invalidate(&a2.0);
    assert!(
        ratsnest.start_job(&a2, &board).is_some(),
        "Repour tries again"
    );
}

/// A stale job's failure (B, out of view) leaves the failure recorded for
/// the revision in view (A) alone.
#[test]
fn a_stale_failure_does_not_replace_the_one_in_view() {
    let board = poured_board();
    let mut ratsnest = jobs();
    let (a1, b1) = (key("a.snxpcb", 1), key("b.snxpcb", 2));
    let a_job = ratsnest.start_job(&a1, &board).expect("A's job").id();
    let b_job = ratsnest.start_job(&b1, &board).expect("B's job").id();
    let failed = |job: u64| (job, Err("worker panicked".to_string()));
    land(&mut ratsnest, Some(&a1), &a1, failed(a_job));
    assert!(ratsnest.job_failed(&a1));
    land(&mut ratsnest, Some(&a1), &b1, failed(b_job));
    assert!(ratsnest.job_failed(&a1), "A's failure stays recorded");
    assert!(!ratsnest.job_failed(&b1), "a stale one is not recorded");
    assert!(
        ratsnest.start_job(&a1, &board).is_none(),
        "A waits for Repour"
    );
}

/// An undocked window's panels say "updating" only while a job runs for
/// its board's revision: jobs run for the main window's board alone.
#[test]
fn a_board_with_no_job_running_is_not_said_to_be_updating_elsewhere() {
    let board = poured_board();
    let mut ratsnest = jobs();
    let (a1, b1) = (key("a.snxpcb", 1), key("b.snxpcb", 2));
    let job = worked(&mut ratsnest, &a1, &board);
    assert!(ratsnest.job_runs_for(&a1));
    assert!(ratsnest.is_pending(&b1) && !ratsnest.job_runs_for(&b1));
    assert!(
        !ratsnest.job_runs_for(&key("a.snxpcb", 3)),
        "another revision"
    );
    land(&mut ratsnest, Some(&a1), &a1, job);
    assert!(!ratsnest.job_runs_for(&a1));
}

#[test]
fn one_job_per_board_runs_at_a_time() {
    let board = poured_board();
    let mut ratsnest = jobs();
    let (a1, a2, b1) = (key("a.snxpcb", 1), key("a.snxpcb", 2), key("b.snxpcb", 3));
    let first = worked(&mut ratsnest, &a1, &board);
    assert!(
        ratsnest.start_job(&a2, &board).is_none(),
        "a waits for its job"
    );
    assert!(
        ratsnest.start_job(&b1, &board).is_some(),
        "another board does not"
    );
    land(&mut ratsnest, Some(&a2), &a1, first);
    assert!(
        ratsnest.start_job(&a2, &board).is_some(),
        "the newer revision starts"
    );
    assert_eq!(ratsnest.jobs_started(), 3);
}

/// A Repour of a board not held (not in view) leaves the held board's key
/// and refill base alone: the board in view is not refilled for it.
#[test]
fn invalidating_another_board_keeps_the_held_one() {
    let board = poured_board();
    let mut ratsnest = jobs();
    let a1 = key("a.snxpcb", 1);
    let first = worked(&mut ratsnest, &a1, &board);
    land(&mut ratsnest, Some(&a1), &a1, first);
    let held = ratsnest.fills_for(&a1).cloned();
    ratsnest.invalidate(&PathBuf::from("b.snxpcb"));
    assert_eq!(ratsnest.fills_for(&a1).cloned(), held, "the key stays");
    assert!(!ratsnest.is_pending(&a1), "nothing to update");
    assert!(ratsnest.refill_base().is_some(), "the base stays");
    ratsnest.invalidate(&a1.0);
    assert!(ratsnest.fills_for(&a1).is_none() && ratsnest.refill_base().is_none());
}

/// A Repour of a board whose copper is not the one held fills that board
/// whole: its job takes no refill base from the held board. Its fills
/// after that refill from its own, as an edit's do.
#[test]
fn a_repour_of_a_board_not_held_fills_it_whole() {
    let board = poured_board();
    let mut ratsnest = jobs();
    let (a1, b2, b3) = (key("a.snxpcb", 1), key("b.snxpcb", 2), key("b.snxpcb", 3));
    let first = worked(&mut ratsnest, &a1, &board);
    land(&mut ratsnest, Some(&a1), &a1, first);

    ratsnest.invalidate(&b2.0);
    assert!(ratsnest.refill_base().is_some(), "A's base stays for A");
    let repour = ratsnest.start_job(&b2, &board).expect("B's job");
    assert!(repour.base.is_none(), "not refilled from A's copper");
    let repour = (repour.id(), Ok(Arc::new(repour.run())));
    assert_eq!(
        land(&mut ratsnest, Some(&b2), &b2, repour),
        Landed::Installed
    );

    let edit = ratsnest.start_job(&b3, &board).expect("B's next job");
    assert!(edit.base.is_some(), "an edit refills from B's own fills");
}

/// A Repour's whole fill whose task was dropped before it landed is owed
/// by its restart: the job started in its place takes no refill base.
#[test]
fn a_dropped_whole_fill_restarts_whole() {
    let board = poured_board();
    let mut ratsnest = jobs();
    let (a1, b2) = (key("a.snxpcb", 1), key("b.snxpcb", 2));
    let first = worked(&mut ratsnest, &a1, &board);
    land(&mut ratsnest, Some(&a1), &a1, first);

    ratsnest.invalidate(&b2.0);
    let repour = ratsnest.start_job(&b2, &board).expect("B's Repour job");
    assert!(repour.base.is_none());
    let dropped = repour.id();
    drop(ratsnest.job_ticket(&b2.0).expect("its task's ticket"));
    drop(repour);

    let again = ratsnest.start_job(&b2, &board).expect("started again");
    assert_ne!(again.id(), dropped, "a new job, not the dropped one");
    assert!(again.base.is_none(), "still a whole fill");
    assert!(ratsnest.refill_base().is_some(), "A's base is there");
}

/// A Repour while a job runs: that job's result is never installed, even
/// for the same revision. The board's full fill starts only once the voided
/// job landed: one running job per board.
#[test]
fn a_repour_voids_the_job_in_flight_and_its_full_fill_follows_it() {
    let board = poured_board();
    let mut ratsnest = jobs();
    let (a1, a2) = (key("a.snxpcb", 1), key("a.snxpcb", 2));
    let first = worked(&mut ratsnest, &a1, &board);
    land(&mut ratsnest, Some(&a1), &a1, first);
    let refill = ratsnest.start_job(&a2, &board).expect("a job starts");
    assert!(refill.base.is_some(), "an edit refills from the last fills");
    let old = (refill.id(), Ok(Arc::new(refill.run())));

    ratsnest.invalidate(&a2.0);
    assert!(ratsnest.is_pending(&a2));
    assert!(
        ratsnest.start_job(&a2, &board).is_none(),
        "the voided job still runs"
    );
    assert_eq!(land(&mut ratsnest, Some(&a2), &a2, old), Landed::Dropped);
    assert!(
        ratsnest.fills_for(&a2).is_none(),
        "the voided job is unused"
    );
    let started = ratsnest.jobs_started();
    let fresh = ratsnest.start_job(&a2, &board).expect("now it starts");
    assert!(fresh.base.is_none(), "a Repour fills whole");
    assert!(ratsnest.start_job(&a2, &board).is_none(), "and only one");
    assert_eq!(ratsnest.jobs_started(), started + 1);
    let fresh = (fresh.id(), Ok(Arc::new(fresh.run())));
    assert_eq!(
        land(&mut ratsnest, Some(&a2), &a2, fresh),
        Landed::Installed
    );
    assert!(!ratsnest.job_in_flight(&a2.0));
}

/// Three Repours in a row while a job runs keep that one job running and
/// start one full fill after it; a Repour of A leaves B's job alone.
#[test]
fn repeated_repours_keep_one_job_per_board_and_leave_other_boards_alone() {
    let board = poured_board();
    let mut ratsnest = jobs();
    let (a1, b1) = (key("a.snxpcb", 1), key("b.snxpcb", 2));
    let a_job = worked(&mut ratsnest, &a1, &board);
    let b_job = worked(&mut ratsnest, &b1, &board);
    for _ in 0..3 {
        ratsnest.invalidate(&a1.0);
        assert!(
            ratsnest.start_job(&a1, &board).is_none(),
            "one job per board"
        );
    }
    assert_eq!(ratsnest.jobs_started(), 2);

    // B's job was not voided: it lands, its counts kept.
    assert_eq!(land(&mut ratsnest, Some(&a1), &b1, b_job), Landed::Dropped);
    assert!(ratsnest.counts_for(&b1.0, b1.1).is_some(), "B's job counts");

    assert_eq!(land(&mut ratsnest, Some(&a1), &a1, a_job), Landed::Dropped);
    assert!(ratsnest.counts_for(&a1.0, a1.1).is_none(), "A's was voided");
    let fresh = ratsnest.start_job(&a1, &board).expect("one full fill");
    assert!(fresh.base.is_none());
    assert!(ratsnest.start_job(&a1, &board).is_none());
    assert_eq!(ratsnest.jobs_started(), 3);
}

/// The fills, lines and counts held after a job equal those of the inline
/// refresh: from nothing, and refilled from the last board after a move.
#[test]
fn the_job_computes_what_the_inline_refresh_computes() {
    let board = poured_board();
    let mut moved = board.clone();
    moved.footprints[0].position = Point::new(22.0, 10.0);
    let mut inline = PcbRatsnest::default();
    let mut job = jobs();
    for (at, board) in [(key("a.snxpcb", 1), &board), (key("a.snxpcb", 2), &moved)] {
        inline.refresh(Some(at.clone()), board);
        let result = worked(&mut job, &at, board);
        assert_eq!(land(&mut job, Some(&at), &at, result), Landed::Installed);
        assert_eq!(job.fills_for(&at), inline.fills_for(&at), "{at:?}");
        assert_eq!(job.lines(), inline.lines(), "{at:?}");
        assert_eq!(job.counts_for(&at.0, at.1), inline.counts_for(&at.0, at.1));
        let full = pcb_geom::fills_and_rats(board, None);
        assert_eq!(
            job.fills_for(&at),
            Some(&full.fills),
            "a refill equals a full fill"
        );
        assert_eq!(job.lines(), full.lines.as_slice());
    }
}
