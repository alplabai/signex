//! What the quit's flush of the queued profile writes reports when its worker
//! died, and when it answered (`flush_result`, #4197, #4269). These cover the
//! function only: no test drives a real quit whose worker dies.

use super::super::profile_quit_wait::{flush_result, listed};
use super::*;
use crate::app::core::checks::profile_writes::ProfileWriteTarget;
use crate::app::state::Collected;
use crate::app::state::rule_profile_ui::{EndedWrite, EndedWrites, FailedWrite};
use crate::persist::run_task::outputs;
use crate::rule_profiles::RuleEdit;

fn app() -> Signex {
    let (mut app, _) = Signex::new();
    app.document_state.machine_rules.severity.clear();
    app.document_state.machine_rules.pin_matrix.clear();
    app
}

/// A profile name no library holds, unique to the calling test. Short, so the
/// Messages line keeps it after the reason within its 160-byte cut.
fn missing_profile(tag: &str) -> String {
    // The random tail of the id; its head is the time.
    let id = uuid::Uuid::now_v7().simple().to_string();
    format!("{tag} {}", &id[20..])
}

fn cell_edit(name: &str) -> QueuedWrite {
    QueuedWrite::ProfileEdit {
        name: name.into(),
        edit: RuleEdit::PinCell(1, 1, signex_erc::Severity::Off),
    }
}

/// Three library profile writes and one of the machine's rules, queued and
/// not run. Returns the writes as the quit's flush holds them.
fn four_waiting_writes(app: &mut Signex, names: &[String; 3]) -> Vec<Dispatch> {
    for name in names {
        let _ = app.submit_profile_write(name, cell_edit(name));
    }
    let erc = signex_erc::project_rules::seed_from_overrides(
        &app.document_state.machine_rules.severity,
        &app.document_state.machine_rules.pin_matrix,
    );
    let _ = app.submit_profile_write(USER_DEFAULT_PROFILE_NAME, QueuedWrite::UserDefault(erc));
    app.pending_profile_writes()
}

/// The flush's worker really dies (its job panics), and its result goes
/// through `flush_result` as the quit's flush sends it. The panic text is
/// short, so each Messages line keeps its profile within the 160-byte cut.
fn flushed_by_a_dead_worker(ran: Vec<Dispatch>) -> Message {
    let listed: Vec<_> = ran.iter().map(listed).collect();
    let task = blocking(
        || -> EndedWrites { panic!("died") },
        move |joined| {
            let flushed = flush_result(Collected::Ran(joined), &listed)
                .expect("a run that ended is reported");
            Message::Erc(ErcMsg::ProfileWritesFlushed(Arc::new(flushed)))
        },
    );
    let mut messages = outputs(task);
    assert_eq!(messages.len(), 1, "one report: {messages:?}");
    messages.remove(0)
}

#[test]
fn a_dead_quit_worker_reports_every_waiting_write_by_name_as_not_saved() {
    let _ = crate::diagnostics::init_logging();
    let mut app = app();
    let names = ["alpha", "beta", "gamma"].map(missing_profile);
    let ran = four_waiting_writes(&mut app, &names);
    assert_eq!(ran.len(), 4, "setup: four writes wait");

    let message = flushed_by_a_dead_worker(ran.clone());
    let Message::Erc(ErcMsg::ProfileWritesFlushed(flushed)) = &message else {
        panic!("not the flush's report: {message:?}");
    };
    let Err(failed) = flushed.as_ref() else {
        panic!("a dead worker is not a success: {flushed:?}");
    };
    let reported: Vec<(&str, u64)> = failed.0.iter().map(|f| (f.key.as_str(), f.seq)).collect();
    let waiting: Vec<(&str, u64)> = ran.iter().map(|w| (w.key.as_str(), w.seq)).collect();
    assert_eq!(reported, waiting, "every waiting write, in order");
    assert!(
        failed
            .0
            .iter()
            .any(|f| f.target == ProfileWriteTarget::MachineRules),
        "the machine's rules are among them: {failed:?}"
    );
    let why = failed.0[0].why.clone();
    assert!(
        why.contains("profile worker failed"),
        "the worker's reason: {why}"
    );
    assert!(failed.0.iter().all(|f| f.why == why), "{failed:?}");

    let _ = app.update(message);
    // Each write ends failed: the machine's rules and the library profiles
    // are marked not saved, with the worker's reason (the last library
    // profile holds the page's mark).
    assert_eq!(app.ui_state.machine_rules_problem, Some(why.clone()));
    let manager = &app.ui_state.profile_manager;
    assert_eq!(manager.status, Some((true, why.clone())));
    assert_eq!(manager.failed_write, Some(names[2].to_lowercase()));
    let lines: Vec<String> = crate::diagnostics::recent_entries()
        .into_iter()
        .map(|entry| entry.message)
        .collect();
    // Every waiting write, the machine's rules included.
    for name in names
        .iter()
        .map(String::as_str)
        .chain([USER_DEFAULT_PROFILE_NAME])
    {
        let at_quit = format!("(profile {:?}, at quit)", name.to_lowercase());
        assert!(
            lines
                .iter()
                .any(|l| l.contains(&at_quit) && l.contains(why.as_str())),
            "{name} is logged as not saved with the reason"
        );
    }
}

#[test]
fn a_quit_worker_that_answered_passes_its_own_result_through() {
    let mut app = app();
    let names = ["alpha", "beta", "gamma"].map(missing_profile);
    let ran = four_waiting_writes(&mut app, &names);
    let listed: Vec<_> = ran.iter().map(listed).collect();
    let ended = |failed: Option<&str>| {
        let write = &ran[1];
        EndedWrites(vec![EndedWrite {
            key: write.key.clone(),
            seq: write.seq,
            target: write.target(),
            failed: failed.map(str::to_string),
            replaced: false,
        }])
    };
    let one = FailedWrite {
        key: ran[1].key.clone(),
        seq: ran[1].seq,
        target: ran[1].target(),
        why: "disk full".into(),
    };

    let landed = flush_result(Collected::Ran(Ok(ended(None))), &listed);
    assert_eq!(landed, Some(Ok(())));
    let failed = flush_result(Collected::Ran(Ok(ended(Some("disk full")))), &listed);
    assert_eq!(failed, Some(Err(FailedWrites(vec![one]))));
}

/// A wait that gave up reports nothing (the run reports itself when it
/// ends); one whose worker ended without a result reports every write.
#[test]
fn a_quit_wait_that_gave_up_reports_nothing_and_a_lost_run_every_write() {
    let mut app = app();
    let names = ["alpha", "beta", "gamma"].map(missing_profile);
    let ran = four_waiting_writes(&mut app, &names);
    let listed: Vec<_> = ran.iter().map(listed).collect();

    assert_eq!(flush_result(Collected::GaveUp, &listed), None);
    let Some(Err(lost)) = flush_result(Collected::Lost, &listed) else {
        panic!("a lost run is not a success");
    };
    let reported: Vec<u64> = lost.0.iter().map(|f| f.seq).collect();
    let waiting: Vec<u64> = ran.iter().map(|w| w.seq).collect();
    assert_eq!(reported, waiting, "every waiting write, in order");
}
