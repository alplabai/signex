//! Quit waits for the rule-profile writes before any teardown (#4269), as it
//! waits for a keyboard shortcuts write (`dock/keymap_quit_wait.rs`). With
//! the main window open, a write that fails, or is still running at
//! [`PROFILE_WRITE_QUIT_LIMIT`], keeps the app open and the Exit confirm
//! lists its profile. Cancel keeps it open, and the next quit runs a failed
//! write again before it asks, unless a newer write of its profile was made
//! since: then it stays listed. Without a window, or in the flush after it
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
use signex_i18n::{RenderTranslatable, Translatable, ids};

use crate::app::core::checks::profile_writes::QueuedWrite;
use crate::app::rule_profile_ui::{
    Dispatch, EndedWrite, EndedWrites, FailedWrite, FailedWrites, run_in_order,
};
use crate::app::state::{
    Collected, ProfileQuitRun, QuitProfileWrite, QuitProfileWrites, ResultSlot, WriteEnded,
};
use crate::app::{ErcMsg, Message, Signex};
use crate::rule_profiles::{RuleEdit, USER_DEFAULT_PROFILE_NAME};

/// How long a quit waits for the queued profile writes. Each is one small
/// file written in place, and none waits on a lock of its own, so a run
/// still going after this is taken as stuck.
pub(crate) const PROFILE_WRITE_QUIT_LIMIT: Duration = Duration::from_secs(5);

/// Why every write of a run counts as failed when its worker died.
const RUN_LOST: &str = "profile worker failed: it stopped before it reported";

/// With the main window open and profile writes queued (or one a quit could
/// not save before), wait for them before any quit teardown. The task ends
/// in `ErcMsg::ProfileWritesWaitedAtQuit`, or opens the Exit confirm when
/// only failed writes that may not run again are left. `None`: the quit
/// goes on.
pub(crate) fn wait_before_quit(app: &mut Signex) -> Option<Task<Message>> {
    wait_before_quit_within(app, PROFILE_WRITE_QUIT_LIMIT)
}

/// [`wait_before_quit`] with the limit `limit`.
pub(crate) fn wait_before_quit_within(app: &mut Signex, limit: Duration) -> Option<Task<Message>> {
    if !app.ui_state.main_window_opened {
        return None;
    }
    if writes_of(app).waiting {
        // A second quit request while the wait runs starts no other. What is
        // unsaved now was answered, so the wait's end compares with it.
        app.ui_state.quit_wait_unsaved = Some(app.unsaved_with_revisions());
        return Some(Task::none());
    }
    let dir = crate::rule_profiles::profiles_dir()?;
    // A write run again has a new place in the order, so it is waited for.
    let retried = retry_failed(app);
    // The changes a profile's file lacks live only in memory: each is asked
    // about, unless it was just queued again (#4220).
    let queued = app.document_state.queued_profile_writes();
    let missing = app.document_state.missing_profile_changes();
    (app.ui_state.quit_profile_writes.get_or_insert_default()).list_missing(missing, &queued);
    let mut writes = app.pending_profile_writes();
    let state = writes_of(app);
    writes.retain(|write| {
        !state.waited.contains(&write.seq) && !state.discarded.contains(&write.seq)
    });
    if writes.is_empty() {
        // Every write run again is queued, so none was: only a failed write
        // that may not run again can be left. It is asked about.
        if state.rows.is_empty() {
            return None;
        }
        state.asking = true;
        let ask = app.handle_app_quit_requested();
        return Some(Task::batch(retried.into_iter().chain([ask])));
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
            // Only the writes not ended by the limit are still running.
            let running = run.still_running();
            log_still_running(&running, run.limit);
            let done: Vec<_> = (run.writes.iter())
                .filter(|write| !running.iter().any(|still| still.seq == write.seq))
                .cloned()
                .collect();
            apply_run(app, &done, &Ok(run.ended_by_limit.clone()));
            writes_of(app).record_timed_out(&running);
        }
    }
    if !app.ui_state.main_window_opened {
        app.ui_state.quit_wait_unsaved = None;
        return Task::none();
    }
    // The quit was called off (#4567): a write that did not save stays
    // listed, and the next quit runs it again and asks.
    if app.ui_state.quit_end.is_superseded() && app.ui_state.app_quit_confirm.is_none() {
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
        state.start_quit();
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

/// Discard All: the listed writes are agreed to go, and this quit does not
/// wait for them again. A write made behind the prompt is still waited for.
pub(crate) fn agree_to_discard(app: &mut Signex) {
    writes_of(app).agree_to_discard();
}

/// The quit can no longer be called off: give up the writes its Discard All
/// was answered for (#4567).
pub(crate) fn drop_agreed(app: &mut Signex) {
    let Some(state) = app.ui_state.quit_profile_writes.as_deref_mut() else {
        return;
    };
    for (write, _) in std::mem::take(&mut state.agreed) {
        let line = Translatable::new(ids::DIALOG_QUIT_PROFILE_WRITE_DISCARDED_LOG)
            .arg("profile", log_name(&write).to_string())
            .render_en_us();
        crate::diagnostics::log_info(line);
        // A missing change given up here leaves the page's list too (#4220).
        app.document_state.drop_missing_profile_change(write.seq);
    }
}

/// Log the failure of `write`, met at quit, unless a runner logged it
/// already. `profile` names the profile in the line.
pub(crate) fn log_failed_at_quit(app: &Signex, write: &FailedWrite, profile: &str) {
    // The reason comes first, so the 160-byte cut keeps it.
    if app.profile_write_gate.claim_log(write.seq) {
        crate::diagnostics::log_warning(format!("{} (profile {profile}, at quit)", write.why));
    }
}

/// The Messages line of `write`, still saving when a quit stopped waiting
/// for it after `limit`.
pub(crate) fn timed_out_line(write: &QuitProfileWrite, limit: Duration) -> String {
    Translatable::new(ids::DIALOG_QUIT_PROFILE_WRITE_TIMED_OUT_LOG)
        .arg("profile", log_name(write).to_string())
        .arg("seconds", limit.as_secs().to_string())
        .render_en_us()
}

fn log_still_running(writes: &[QuitProfileWrite], limit: Duration) {
    for write in writes {
        crate::diagnostics::log_warning(timed_out_line(write, limit));
    }
}

/// The profile's name a log line gives `write`: the library profile's, or
/// the machine's rules' profile.
fn log_name(write: &QuitProfileWrite) -> &str {
    write.profile_name().unwrap_or(USER_DEFAULT_PROFILE_NAME)
}

fn writes_of(app: &mut Signex) -> &mut QuitProfileWrites {
    app.ui_state.quit_profile_writes.get_or_insert_default()
}

/// Queue again each write an earlier quit could not save, returning the
/// workers it starts. The machine's rules are written once, as they are now.
/// A library-profile edit is the same change again, so it runs again only
/// while no newer change of the same rule or cell was saved or is queued
/// (#4220): else it would put the older value back over the newer one, and
/// it stays listed instead. A failed reset never runs again here: it is
/// only listed, and applied again from the page through the Reset confirm.
fn retry_failed(app: &mut Signex) -> Vec<Task<Message>> {
    let queued = app.document_state.queued_profile_writes().into_iter();
    let pending: Vec<(String, u64, RuleEdit)> = queued
        .filter_map(|write| match write.write {
            QueuedWrite::ProfileEdit { edit, .. } => Some((write.key, write.seq, edit)),
            QueuedWrite::UserDefault(_) => None,
        })
        .collect();
    let docs = &app.document_state;
    let queued_after = |key: &str, seq: u64, edit: RuleEdit| {
        (pending.iter()).any(|(k, s, e)| k == key && *s > seq && e.same_target(edit))
    };
    let state = app.ui_state.quit_profile_writes.get_or_insert_default();
    let failed = state.take_failed(|write| match write.write {
        QueuedWrite::UserDefault(_) => true,
        QueuedWrite::ProfileEdit {
            edit: RuleEdit::ResetToShipped,
            ..
        } => false,
        QueuedWrite::ProfileEdit { edit, .. } => {
            match docs.missing_profile_changes().get(write.seq) {
                Some(change) => !change.overtaken && !queued_after(&write.key, write.seq, edit),
                None => docs.may_run_profile_write_again(&write.key, write.seq),
            }
        }
    });
    let mut tasks = Vec::new();
    let mut machine_rules = false;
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
    let (late_writes, watched) = (shown.clone(), writes.clone());
    let run = Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let reported = worker_side.deliver(Ok(run_in_order(&dir, &writes)));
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
                    ended_by_limit: EndedWrites::default(),
                    limit,
                }),
                None => Message::noop(),
            }
        },
    );
    let wait = Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let got = slot.collect(ended.wait(limit));
                // The writes a stuck run had ended by the limit, read from
                // their shared ends without waiting on the stuck one.
                let ended_by_limit = match got {
                    Collected::GaveUp => watched.iter().filter_map(Dispatch::ended).collect(),
                    _ => Vec::new(),
                };
                (got, EndedWrites(ended_by_limit))
            })
            .await
            .unwrap_or((Collected::Lost, EndedWrites::default()))
        },
        move |(got, ended_by_limit)| {
            waited(ProfileQuitRun {
                writes: shown,
                got,
                ended_by_limit,
                limit,
            })
        },
    );
    (run, wait)
}

/// The flush's report (`ErcMsg::ProfileWritesFlushed`). When the wait gave
/// up it reports the writes that had failed by then, and the ones still
/// running are logged; nothing when none had failed.
fn flushed(run: ProfileQuitRun) -> Message {
    log_still_running(&run.still_running(), run.limit);
    let result = match run.got {
        // A write that failed before the limit is reported now: the late
        // run may never report, since the app exits.
        Collected::GaveUp => run.ended_by_limit.failures().err().map(Err),
        got => flush_result(got, &run.writes),
    };
    match result {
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
        Collected::Ran(Err(why)) => Some(all_failed(writes, &why).failures()),
        Collected::Lost => Some(all_failed(writes, RUN_LOST).failures()),
        Collected::GaveUp => None,
    }
}

/// Every one of `writes` ended failed for `why`.
fn all_failed(writes: &[QuitProfileWrite], why: &str) -> EndedWrites {
    EndedWrites(
        (writes.iter())
            .map(|write| EndedWrite {
                key: write.key.clone(),
                seq: write.seq,
                target: write.target(),
                failed: Some(why.to_string()),
                replaced: false,
            })
            .collect(),
    )
}

/// A run of `writes` ended with `ran`: log each failure, end each write as
/// the queue's worker would, and list the ones that did not save.
fn apply_run(app: &mut Signex, writes: &[QuitProfileWrite], ran: &Result<EndedWrites, String>) {
    let ended = match ran {
        Ok(ended) => ended.clone(),
        Err(why) => all_failed(writes, why),
    };
    let failed = ended.failures().err().map(|f| f.0).unwrap_or_default();
    for write in &failed {
        let shown = (writes.iter())
            .find(|listed| listed.seq == write.seq)
            .map_or_else(|| write.key.clone(), |listed| log_name(listed).to_string());
        log_failed_at_quit(app, write, &format!("{shown:?}"));
    }
    app.end_ran_profile_writes(&ended);
    let seqs: Vec<u64> = failed.iter().map(|write| write.seq).collect();
    writes_of(app).record_run(writes, &seqs);
}
