//! Quit waits for the rule-profile writes before any teardown (#4269), as it
//! waits for a keyboard shortcuts write (`dock/keymap_quit_wait.rs`). With
//! the main window open, a write that fails, or is still running at
//! [`PROFILE_WRITE_QUIT_LIMIT`], keeps the app open and the Exit confirm
//! lists its profile. Cancel keeps it open, and the next quit runs a failed
//! write again before it asks. Without a window, or in the flush after it
//! closed, a failed or timed-out write is logged and the quit goes on.
//!
//! The writes run on one worker and their result is handed to the wait
//! ([`ResultSlot`]), so the wait can give up while a write is stuck. A run the
//! wait gave up on reports itself when it ends: its row and its profile's
//! "not saved" mark go when it landed.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use iced::Task;

use crate::app::core::checks::profile_writes::QueuedWrite;
use crate::app::rule_profile_ui::{
    Dispatch, EndedWrite, EndedWrites, FailedWrite, FailedWrites, run_in_order,
};
use crate::app::state::{
    Collected, ProfileQuitRun, QuitProfileWrite, QuitProfileWrites, ResultSlot, WriteEnded,
};
use crate::app::{ErcMsg, Message, Signex};

/// How long a quit waits for the queued profile writes. Each is one small
/// file written in place, and none waits on a lock of its own, so a run
/// still going after this is taken as stuck.
pub(crate) const PROFILE_WRITE_QUIT_LIMIT: Duration = Duration::from_secs(5);

/// Why every write of a run counts as failed when its worker died.
const RUN_LOST: &str = "profile worker failed: it stopped before it reported";

/// With the main window open and profile writes queued (or one a quit could
/// not save before), wait for them before any quit teardown. The task ends
/// in `ErcMsg::ProfileWritesWaitedAtQuit`. `None`: the quit goes on.
pub(crate) fn wait_before_quit(app: &mut Signex) -> Option<Task<Message>> {
    wait_before_quit_within(app, PROFILE_WRITE_QUIT_LIMIT)
}

/// [`wait_before_quit`] with the limit `limit`.
pub(crate) fn wait_before_quit_within(app: &mut Signex, limit: Duration) -> Option<Task<Message>> {
    if !app.ui_state.main_window_opened {
        return None;
    }
    let state = writes_of(app);
    if state.discarded {
        return None;
    }
    if state.waiting {
        // A second quit request while the wait runs starts no other.
        return Some(Task::none());
    }
    let dir = crate::rule_profiles::profiles_dir()?;
    // A write run again has a new place in the order, so it is waited for.
    let retried = retry_failed(app);
    let mut writes = app.pending_profile_writes();
    let state = writes_of(app);
    writes.retain(|write| !state.waited.contains(&write.seq));
    if writes.is_empty() {
        return None;
    }
    state.waited.extend(writes.iter().map(|write| write.seq));
    state.waiting = true;
    app.ui_state.quit_wait_unsaved = Some(app.unsaved_with_revisions());
    let (run, wait) = run_and_wait(
        dir,
        writes,
        limit,
        |run| Message::Erc(ErcMsg::ProfileWritesWaitedAtQuit(Arc::new(run))),
        |run| Message::Erc(ErcMsg::ProfileWritesRanAtQuit(Arc::new(run))),
    );
    Some(Task::batch(retried.into_iter().chain([run, wait])))
}

/// The flush's wait, for a quit with no window to ask in: run `writes`, wait
/// at most `limit`, then `next`. A failure is reported as
/// `ErcMsg::ProfileWritesFlushed`; a write still running at the limit is
/// logged with its profile's name, and the quit goes on.
pub(crate) fn flush_then(
    dir: PathBuf,
    writes: Vec<Dispatch>,
    limit: Duration,
    next: Task<Message>,
) -> Task<Message> {
    let (run, wait) = run_and_wait(dir, writes, limit, flushed, flushed);
    Task::batch([run, wait.chain(next)])
}

/// What a quit's wait got (`ErcMsg::ProfileWritesWaitedAtQuit`): every write
/// that saved leaves the list, every one that did not is listed. All saved:
/// the quit goes on. Otherwise the app stays open and the Exit confirm asks.
pub(crate) fn handle_waited(app: &mut Signex, run: &ProfileQuitRun) -> Task<Message> {
    writes_of(app).waiting = false;
    match &run.got {
        Collected::Ran(ran) => apply_run(app, &run.writes, ran),
        Collected::Lost => apply_run(app, &run.writes, &Err(RUN_LOST.into())),
        Collected::GaveUp => {
            log_timed_out(&run.writes, PROFILE_WRITE_QUIT_LIMIT);
            writes_of(app).record_timed_out(&run.writes);
        }
    }
    if !app.ui_state.main_window_opened {
        app.ui_state.quit_wait_unsaved = None;
        return Task::none();
    }
    let state = writes_of(app);
    if state.rows.is_empty() {
        return app.resume_quit_after_wait();
    }
    state.asking = true;
    app.ui_state.quit_wait_unsaved = None;
    app.handle_app_quit_requested()
}

/// A run the quit's wait gave up on ended (`ErcMsg::ProfileWritesRanAtQuit`):
/// a write that landed leaves the Exit confirm and its profile is no longer
/// marked; one that failed is listed as failed.
pub(crate) fn handle_ran_late(app: &mut Signex, run: &ProfileQuitRun) -> Task<Message> {
    if let Collected::Ran(ran) = &run.got {
        apply_run(app, &run.writes, ran);
    }
    app.prune_settled_quit_confirm()
}

/// Whether the Exit confirm lists rule-profile writes now.
pub(crate) fn is_asking(app: &Signex) -> bool {
    (app.ui_state.quit_profile_writes.as_deref()).is_some_and(QuitProfileWrites::is_asking)
}

/// A new quit starts: an earlier Discard All no longer holds, and the
/// writes are waited for again.
pub(crate) fn start_quit(app: &mut Signex) {
    if let Some(state) = app.ui_state.quit_profile_writes.as_deref_mut() {
        state.discarded = false;
        state.waited.clear();
    }
}

/// The Exit confirm was answered with Cancel or Save All: the writes stay
/// listed, and the next pass of a quit runs the failed ones again, and
/// waits for them, before it asks.
pub(crate) fn stop_asking(app: &mut Signex) {
    if let Some(state) = app.ui_state.quit_profile_writes.as_deref_mut() {
        state.asking = false;
        state.waited.clear();
    }
}

/// Discard All: the listed writes are given up on, and this quit does not
/// wait for the profile writes again.
pub(crate) fn discard(app: &mut Signex) {
    let state = writes_of(app);
    if state.rows.is_empty() {
        return;
    }
    for (write, _) in std::mem::take(&mut state.rows) {
        crate::diagnostics::log_info(format!(
            "Exit: the unsaved change to {} was discarded",
            shown_name(&write)
        ));
    }
    state.asking = false;
    state.discarded = true;
}

/// Log the failure of `write`, met at quit, unless a runner logged it
/// already. `profile` names the profile in the line.
pub(crate) fn log_failed_at_quit(app: &Signex, write: &FailedWrite, profile: &str) {
    // The reason comes first, so the 160-byte cut keeps it.
    if app.profile_write_gate.claim_log(write.seq) {
        crate::diagnostics::log_warning(format!("{} (profile {profile}, at quit)", write.why));
    }
}

/// The name a row and a log line give `write`: the library profile's name,
/// or the machine's rules.
pub(crate) fn shown_name(write: &QuitProfileWrite) -> String {
    match write.profile_name() {
        Some(name) => format!("{name:?}"),
        None => "User Default".to_string(),
    }
}

fn writes_of(app: &mut Signex) -> &mut QuitProfileWrites {
    app.ui_state.quit_profile_writes.get_or_insert_default()
}

/// Queue again each write an earlier quit could not save, returning the
/// workers it starts. The machine's rules are written once, as they are now;
/// a library-profile edit is the same change again.
fn retry_failed(app: &mut Signex) -> Vec<Task<Message>> {
    let mut tasks = Vec::new();
    let mut machine_rules = false;
    let failed = writes_of(app).take_failed();
    for write in failed {
        match &write.write {
            QueuedWrite::UserDefault(_) if !machine_rules => {
                machine_rules = true;
                tasks.push(app.persist_machine_rules());
            }
            QueuedWrite::UserDefault(_) => {}
            QueuedWrite::ProfileEdit { name, .. } => {
                tasks.push(app.submit_profile_write(name, write.write.clone()));
            }
        }
    }
    tasks
}

/// `write` as the quit lists it.
pub(crate) fn listed(write: &Dispatch) -> QuitProfileWrite {
    QuitProfileWrite {
        key: write.key.clone(),
        seq: write.seq,
        write: write.write.clone(),
    }
}

/// Run `writes` in order on a worker, and wait for them at most `limit` on
/// another. `waited` turns what the wait got into a message; `late` turns
/// the run's result into one when the wait gave up first.
fn run_and_wait(
    dir: PathBuf,
    writes: Vec<Dispatch>,
    limit: Duration,
    waited: fn(ProfileQuitRun) -> Message,
    late: fn(ProfileQuitRun) -> Message,
) -> (Task<Message>, Task<Message>) {
    let shown: Vec<QuitProfileWrite> = writes.iter().map(listed).collect();
    let ended = WriteEnded::default();
    let slot: ResultSlot<Result<EndedWrites, String>> = ResultSlot::default();
    let (guard, worker_side, done_side) = (ended.guard(), slot.clone(), slot.clone());
    let late_writes = shown.clone();
    let run = Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let ran = run_in_order(&dir, &writes);
                if ran.failures().is_ok() {
                    guard.mark_saved();
                }
                let reported = worker_side.deliver(Ok(ran));
                drop(guard);
                reported
            })
            .await
        },
        move |joined| {
            let reported = match joined {
                Ok(reported) => reported,
                Err(why) => done_side.deliver(Err(format!("profile worker failed: {why}"))),
            };
            match reported {
                Some(ran) => late(ProfileQuitRun {
                    writes: late_writes,
                    got: Collected::Ran(ran),
                }),
                None => Message::noop(),
            }
        },
    );
    let wait = Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || slot.collect(ended.wait(limit)))
                .await
                .unwrap_or(Collected::Lost)
        },
        move |got| waited(ProfileQuitRun { writes: shown, got }),
    );
    (run, wait)
}

/// The flush's report (`ErcMsg::ProfileWritesFlushed`), or nothing when the
/// wait gave up (logged; a late run reports itself).
fn flushed(run: ProfileQuitRun) -> Message {
    if matches!(run.got, Collected::GaveUp) {
        log_timed_out(&run.writes, PROFILE_WRITE_QUIT_LIMIT);
    }
    match flush_result(run.got, &run.writes) {
        Some(result) => Message::Erc(ErcMsg::ProfileWritesFlushed(Arc::new(result))),
        None => Message::noop(),
    }
}

/// What the quit's flush reports of a run of `writes`: the failures of a run
/// that ended in time, or every write as failed when its worker died, since
/// each write's end is unknown and so each counts as not saved. `None`: the
/// wait gave up first.
pub(crate) fn flush_result(
    got: Collected<Result<EndedWrites, String>>,
    writes: &[QuitProfileWrite],
) -> Option<Result<(), FailedWrites>> {
    match got {
        Collected::Ran(Ok(ended)) => Some(ended.failures()),
        Collected::Ran(Err(why)) => Some(Err(all_failed(writes, &why))),
        Collected::Lost => Some(Err(all_failed(writes, RUN_LOST))),
        Collected::GaveUp => None,
    }
}

fn all_failed(writes: &[QuitProfileWrite], why: &str) -> FailedWrites {
    FailedWrites(
        (writes.iter())
            .map(|write| FailedWrite {
                key: write.key.clone(),
                seq: write.seq,
                target: write.target(),
                why: why.to_string(),
            })
            .collect(),
    )
}

/// A run of `writes` ended with `ran`: log each failure, end each write as
/// the queue's worker would, and list the ones that did not save.
fn apply_run(app: &mut Signex, writes: &[QuitProfileWrite], ran: &Result<EndedWrites, String>) {
    let ended = match ran {
        Ok(ended) => ended.clone(),
        Err(why) => EndedWrites(
            (writes.iter())
                .map(|write| EndedWrite {
                    key: write.key.clone(),
                    seq: write.seq,
                    target: write.target(),
                    failed: Some(why.clone()),
                    replaced: false,
                })
                .collect(),
        ),
    };
    let failed = ended.failures().err().map(|f| f.0).unwrap_or_default();
    for write in &failed {
        let shown = (writes.iter())
            .find(|listed| listed.seq == write.seq)
            .map_or_else(|| format!("{:?}", write.key), shown_name);
        log_failed_at_quit(app, write, &shown);
    }
    app.end_ran_profile_writes(&ended);
    let seqs: Vec<u64> = failed.iter().map(|write| write.seq).collect();
    writes_of(app).record_run(writes, &seqs);
}

fn log_timed_out(writes: &[QuitProfileWrite], limit: Duration) {
    for write in writes {
        crate::diagnostics::log_warning(format!(
            "The change to rule profile {} did not finish saving within {} s; it may still \
             land (at quit)",
            shown_name(write),
            limit.as_secs()
        ));
    }
}
