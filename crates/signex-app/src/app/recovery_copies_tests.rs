//! What the app does when the recovery store loses a request or is slow, and
//! that it is there before the boot's recovery pass.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, SystemTime};

use futures::StreamExt as _;
use iced::Task;
use signex_commands::admission::ConfineRule;

use crate::app::core::ports::effect::recovery_tests::LostRecovery;
use crate::app::core::ports::effect::{InstalledPorts, PortSet};
use crate::app::recovery_copies::RecoveryJob;
use crate::app::recovery_copies::support::CaseProbe;
use crate::app::{FileMsg, Message, Signex};
use crate::autosave::recovery::LoadError;
use crate::autosave::{AutosaveMsg, DocStamp};
use crate::ignore::IgnoreResult as _;

/// Ports whose recovery store runs `on_request` and never answers.
fn losing(on_request: impl Fn() + Send + Sync + 'static) -> PortSet {
    crate::configure::native::headless_ports()
        .with_recovery_store(Box::new(LostRecovery(on_request)))
}

/// An app over the test build's own recovery folder and `ports`.
fn app_over(ports: PortSet) -> Signex {
    let (mut app, _boot) = Signex::new();
    assert!(app.document_state.autosave.dir().is_some());
    app.configure_ports(ports)
        .expect("every required port is given");
    app
}

/// Run `task` and hand the app each message it gives; the follow-ups of
/// those are dropped.
fn land(app: &mut Signex, task: Task<Message>) -> Vec<String> {
    let mut stream = iced_runtime::task::into_stream(task).expect("a real task");
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let mut landed = Vec::new();
    while let Some(action) = runtime.block_on(stream.next()) {
        if let iced_runtime::Action::Output(message) = action {
            landed.push(format!("{message:?}"));
            let _follow_up = app.update(message);
        }
    }
    landed
}

#[test]
fn every_request_whose_answer_is_lost_fails_with_a_reason() {
    let dir = Path::new("/recovery-copies-tests");
    let (from, to) = (dir.join("a.snxsch"), dir.join("b.snxsch"));
    let ports = InstalledPorts::install(losing(|| {})).expect("every required port is given");
    let job = RecoveryJob::through(Arc::new(ports), dir, &[&from, &to]);
    let now = SystemTime::UNIX_EPOCH;

    let failures = [
        job.write(&from, b"edits".to_vec()).err(),
        job.remove(&from).err(),
        job.move_copy(&from, &to).err(),
        job.forget_move(&from, std::slice::from_ref(&to)).err(),
        job.check(&from, true, now).err(),
        job.check(&from, false, now).err(),
        job.check_row(&from, b"{}".to_vec(), now).err(),
        job.sweep(Duration::ZERO, now).err(),
    ];

    for (at, failure) in failures.into_iter().enumerate() {
        let why = failure.unwrap_or_else(|| panic!("request {at} passed for a success"));
        assert!(why.contains(&dir.display().to_string()), "{at}: {why}");
    }
    assert!(matches!(job.load(&from), Err(LoadError::Unreadable(_))));
    assert_eq!(job.finish_moves(), Default::default());
}

/// On a volume with another case rule than this host usually has, too.
#[test]
fn a_copy_that_does_not_parse_is_named_by_the_file_it_was_read_from() {
    let tmp = tempfile::tempdir().expect("a temp folder");
    let (dir, sheet) = (tmp.path().join("recovery"), tmp.path().join("Main.snxsch"));
    let either_rule: [CaseProbe; 2] = [|_| Ok(Some(true)), |_| Ok(Some(false))];
    for probe in either_rule {
        let job = RecoveryJob::in_folder_probed(&dir, &[&sheet], probe);
        job.write(&sheet, b"no sheet".to_vec()).expect("kept");
        let mut files = std::fs::read_dir(&dir).expect("the folder").flatten();
        let copy = files.next().expect("one copy").path();
        match job.load(&sheet) {
            Err(LoadError::Invalid(why)) => {
                assert!(why.ends_with(&copy.display().to_string()), "{why}");
            }
            other => panic!("it does not parse: {other:?}"),
        }
        job.remove(&sheet).expect("removed");
    }
}

/// Where a volume does not say whether it ignores case, the copy is filed as
/// on the volumes this host usually has.
#[test]
fn an_undecided_volume_is_taken_for_the_usual_one_of_the_host() {
    let tmp = tempfile::tempdir().expect("a temp folder");
    let (dir, sheet) = (tmp.path().join("recovery"), tmp.path().join("Main.snxsch"));
    let job = RecoveryJob::in_folder_probed(&dir, &[&sheet], |_| Ok(None));
    job.write(&sheet, b"edits".to_vec()).expect("kept");
    let names = job.names(&sheet).expect("a document");
    let usual = cfg!(any(windows, target_os = "macos"));
    assert!(dir.join(&names.current(usual).name).is_file());
    assert!(!dir.join(&names.current(!usual).name).exists());
}

/// A run confined to its project gets no job over the whole store, and each
/// of its requests says why.
#[test]
fn a_run_confined_to_its_project_does_not_tidy_the_store() {
    let tmp = tempfile::tempdir().expect("a temp folder");
    let dir = tmp.path().join("recovery");
    std::fs::create_dir_all(&dir).expect("the folder");
    let temp_file = dir.join("a.recovery.1-0.tmp");
    std::fs::write(&temp_file, b"x").expect("a temp file");
    let (mut app, _boot) = Signex::new();
    app.document_state.autosave.set_dir(Some(dir));
    (app.document_state.admission).narrow_confine(&ConfineRule::project_only());

    let swept = RecoveryJob::tidying(&app).sweep(Duration::ZERO, SystemTime::now());

    assert!(swept.is_err(), "{swept:?}");
    assert!(temp_file.exists());
}

#[test]
fn a_check_whose_answer_is_lost_keeps_autosave_off_for_the_document() {
    let mut app = app_over(losing(|| {}));
    let sheet = PathBuf::from("/recovery-copies-tests/lost-check.snxsch");
    let stamp = DocStamp::of_bytes(b"edits");

    let check = app.autosave_check_recovery(&sheet);
    let landed = land(&mut app, check);

    assert_eq!(landed.len(), 1, "{landed:?}");
    let autosave = &app.document_state.autosave;
    assert_eq!(autosave.checking_paths().count(), 0, "the check ended");
    assert!(
        !autosave.needs_write(&sheet, stamp),
        "no write may replace a copy nobody could judge"
    );
}

#[test]
fn a_write_whose_answer_is_lost_is_due_again() {
    let mut app = app_over(losing(|| {}));
    let sheet = PathBuf::from("/recovery-copies-tests/lost-write.snxsch");
    let bytes = b"edits".to_vec();
    let stamp = DocStamp::of_bytes(&bytes);

    let write = app.autosave_bytes_task(&sheet, Ok(bytes)).expect("due");
    let landed = land(&mut app, write);

    assert_eq!(landed.len(), 1, "{landed:?}");
    assert!(
        app.document_state.autosave.needs_write(&sheet, stamp),
        "a write nobody confirmed is not taken for a kept copy"
    );
}

#[test]
fn a_move_whose_answer_is_lost_stays_owed() {
    let mut app = app_over(losing(|| {}));
    let folder = Path::new("/recovery-copies-tests");
    let (old, new) = (folder.join("old.snxsch"), folder.join("new.snxsch"));
    let autosave = &mut app.document_state.autosave;
    autosave.begin(&old);
    autosave.finish(&old, DocStamp::of_bytes(b"edits"), true);
    autosave.rekey(&old, &new);

    let moves = app.autosave_flush_moves();
    let landed = land(&mut app, moves);

    assert_eq!(landed.len(), 1, "{landed:?}");
    assert!(app.document_state.autosave.has_owed_moves());
}

/// The recovery pass of the boot runs before the event loop, so the ports
/// must be in by then: without them it would leave every owed move.
#[test]
fn the_boot_asks_the_installed_store_for_the_owed_moves_before_it_returns() {
    let asked = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&asked);
    let ports = losing(move || {
        counted.fetch_add(1, Ordering::SeqCst);
    });
    let ports = InstalledPorts::install(ports).expect("every required port is given");

    let (_app, _task) = Signex::boot_boxed(Vec::new(), Some(Arc::new(ports)));

    assert_eq!(asked.load(Ordering::SeqCst), 1);
}

/// The quit goes on only once a write the store is still working on ended.
#[test]
fn the_quit_waits_for_a_write_the_store_is_slow_with() {
    let (release, held) = mpsc::channel::<()>();
    let held = Mutex::new(held);
    let mut app = app_over(losing(move || {
        let released = held.lock().expect("lock").recv();
        released.ignore("the test ended first");
    }));
    let sheet = Path::new("/recovery-copies-tests/slow.snxsch");
    let write = app
        .autosave_bytes_task(sheet, Ok(b"edits".to_vec()))
        .expect("due");
    let marker = Message::File(FileMsg::DocumentSaveWaitFailed("marker".to_string()));
    let quit = app.wait_for_autosave_then(Task::done(marker));

    let (arrive, arrived) = mpsc::channel();
    let both = Task::batch([write, quit]);
    let mut stream = iced_runtime::task::into_stream(both).expect("a real task");
    let runner = std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().expect("runtime");
        while let Some(action) = runtime.block_on(stream.next()) {
            if let iced_runtime::Action::Output(message) = action
                && arrive.send(message).is_err()
            {
                break;
            }
        }
    });

    assert!(
        arrived.recv_timeout(Duration::from_millis(300)).is_err(),
        "the quit went on while the store was still writing"
    );
    release.send(()).expect("the store is waiting");
    let rest: Vec<Message> = arrived.iter().collect();
    runner.join().expect("the tasks ended");
    let is_marker = |m: &Message| matches!(m, Message::File(FileMsg::DocumentSaveWaitFailed(t)) if t == "marker");
    assert!(rest.iter().any(is_marker), "{rest:?}");
    let is_failed_write =
        |m: &Message| matches!(m, Message::Autosave(AutosaveMsg::Written(w)) if w.result.is_err());
    assert!(rest.iter().any(is_failed_write), "{rest:?}");
}

/// The in-memory store, whose listing of the owed moves answers `listing`
/// instead (#4427): every copy stays readable.
struct ListingRefused {
    inner: signex_io_memory::MemoryRecoveryStore,
    listing: fn() -> signex_io::RecoveryNoted<Vec<signex_io::OwedMove>>,
}

mod listing_refused {
    use std::time::{Duration, SystemTime};

    use signex_io::{
        CompareWith, CopyMove, CopyState, EffectScope, FinishedMoves, FolderMoves, OwedMove,
        OwedMoveNames, ReadCopy, RecordedMove, RecoveryNames, RecoveryNoted, RecoveryStore, Reply,
        StoreKey, SweptTempFiles,
    };

    use super::ListingRefused;

    impl RecoveryStore for ListingRefused {
        fn write(
            &self,
            scope: &EffectScope,
            names: RecoveryNames,
            bytes: Vec<u8>,
            reply: Reply<RecoveryNoted<()>>,
        ) {
            self.inner.write(scope, names, bytes, reply);
        }
        fn remove(
            &self,
            scope: &EffectScope,
            names: RecoveryNames,
            reply: Reply<RecoveryNoted<()>>,
        ) {
            self.inner.remove(scope, names, reply);
        }
        fn move_copy(
            &self,
            scope: &EffectScope,
            from: RecoveryNames,
            to: RecoveryNames,
            reply: Reply<RecoveryNoted<CopyMove>>,
        ) {
            self.inner.move_copy(scope, from, to, reply);
        }
        fn forget_move(
            &self,
            scope: &EffectScope,
            from: RecoveryNames,
            targets: Vec<StoreKey>,
            reply: Reply<RecoveryNoted<()>>,
        ) {
            self.inner.forget_move(scope, from, targets, reply);
        }
        fn owed_moves(&self, _: &EffectScope, reply: Reply<RecoveryNoted<Vec<OwedMove>>>) {
            reply.send((self.listing)());
        }
        fn finish_moves(
            &self,
            scope: &EffectScope,
            moves: Vec<OwedMoveNames>,
            into: Option<StoreKey>,
            reply: Reply<RecoveryNoted<FinishedMoves>>,
        ) {
            self.inner.finish_moves(scope, moves, into, reply);
        }
        fn check(
            &self,
            scope: &EffectScope,
            names: RecoveryNames,
            with: CompareWith,
            reply: Reply<RecoveryNoted<CopyState>>,
        ) {
            self.inner.check(scope, names, with, reply);
        }
        fn read(
            &self,
            scope: &EffectScope,
            names: RecoveryNames,
            reply: Reply<RecoveryNoted<ReadCopy>>,
        ) {
            self.inner.read(scope, names, reply);
        }
        fn sweep_temp_files(
            &self,
            scope: &EffectScope,
            min_age: Duration,
            now: SystemTime,
            reply: Reply<RecoveryNoted<SweptTempFiles>>,
        ) {
            self.inner.sweep_temp_files(scope, min_age, now, reply);
        }
        fn record_folder_moves(
            &self,
            scope: &EffectScope,
            moves: FolderMoves,
            reply: Reply<RecoveryNoted<Vec<RecordedMove>>>,
        ) {
            self.inner.record_folder_moves(scope, moves, reply);
        }
        fn take_back_folder_moves(
            &self,
            scope: &EffectScope,
            recorded: Vec<RecordedMove>,
            reply: Reply<RecoveryNoted<()>>,
        ) {
            self.inner.take_back_folder_moves(scope, recorded, reply);
        }
        fn carry_folder_moves(
            &self,
            scope: &EffectScope,
            moves: FolderMoves,
            reply: Reply<RecoveryNoted<()>>,
        ) {
            self.inner.carry_folder_moves(scope, moves, reply);
        }
    }
}

/// The lines a check of `sheet` logs, with finishing owed moves on, over a
/// store whose listing answers `listing`; the check itself finds no copy.
fn check_logs(listing: fn() -> signex_io::RecoveryNoted<Vec<signex_io::OwedMove>>) -> Vec<String> {
    let _ = crate::diagnostics::init_logging();
    let dir = Path::new("/recovery-copies-tests");
    let sheet = dir.join("a.snxsch");
    let store = ListingRefused {
        inner: signex_io_memory::MemoryRecoveryStore::new(|_| None),
        listing,
    };
    let ports = crate::configure::native::headless_ports().with_recovery_store(Box::new(store));
    let ports = InstalledPorts::install(ports).expect("every required port is given");
    let job = RecoveryJob::through(Arc::new(ports), dir, &[&sheet]);
    let caught = crate::diagnostics::Capture::begin();
    let checked = job.check(&sheet, true, SystemTime::UNIX_EPOCH);
    let lines = caught.finish();
    assert!(
        matches!(checked, Ok(None)),
        "the copy is still judged: {:?}",
        checked.err()
    );
    lines.into_iter().map(|line| line.message).collect()
}

/// A listing of the owed moves that is refused, or that brings notes, is said
/// in Messages, and the check of the copy goes on (#4427).
#[test]
fn a_refused_listing_of_owed_moves_is_said_and_the_check_goes_on() {
    let refused = check_logs(|| signex_io::RecoveryNoted {
        outcome: Err(signex_io::RecoveryRefusal::FolderUnusable {
            why: "listing refused".into(),
        }),
        notes: Vec::new(),
    });
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].contains("listing refused"), "{refused:?}");
    assert!(
        refused[0].contains("pending recovery copy moves"),
        "{refused:?}"
    );

    let noted = check_logs(|| signex_io::RecoveryNoted {
        outcome: Ok(Vec::new()),
        notes: vec![signex_io::RecoveryNote::RecordUnreadable {
            record: "a.move".into(),
            why: "garbled".into(),
        }],
    });
    assert_eq!(noted.len(), 1, "{noted:?}");
    assert!(noted[0].contains("garbled"), "{noted:?}");
}
