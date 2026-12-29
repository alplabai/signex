//! An import end to end: a fake converter writes the conformance library,
//! the app commits it, mounts it for all projects and lists its parts; a
//! re-import adds one commit; a dirty tree refuses the update.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use super::error::ImportError;
use super::events::ProgressEvent;
use super::run::{RunFailure, RunMode};
use super::run_tests::{FAST, request, sh, summary, write_report_line};
use super::snapshot::{ImportJob, ImportJobOutcome, MountScope, check_update};
use crate::app::Signex;
use crate::app::converter_port::tests::person_access;

fn fixture_library() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/fixtures/library-format/library")
}

/// Copies the conformance library on a first import; on `--update`
/// rewrites one file so the update has something to commit. Leaves a
/// marker beside the output so a test can tell it ran.
fn converter_body() -> String {
    format!(
        r#"update=no; for a in "$@"; do [ "$a" = "--update" ] && update=yes; done
: > "$out.ran"
echo '{{"event":"phase","phase":"write","total":1}}'
if [ "$update" = no ]; then mkdir -p "$out" && cp -R '{fixture}/.' "$out/"; fi
echo "run: $update" > "$out/import-report.md"
{report}{summary}
exit 0
"#,
        fixture = fixture_library().display(),
        report = write_report_line(),
        summary = summary("ok", true),
    )
}

fn job(dir: &Path, mode: RunMode) -> ImportJob {
    ImportJob {
        command: sh(dir, &converter_body()),
        converter: "example-import".into(),
        converter_version: "0.16.0".into(),
        request: request(dir.join("Conformance"), mode),
        limits: FAST,
        stage: Default::default(),
        adopt: None,
    }
}

/// `job` as the import runs it on its worker, for a person.
fn run_job(
    job: &ImportJob,
    cancel: &AtomicBool,
    on_event: &mut dyn FnMut(&ProgressEvent),
) -> Result<ImportJobOutcome, RunFailure> {
    let converter = job.converter_folder().map(|folder| person_access(&folder));
    job.run(converter, cancel, on_event)
}

fn run(job: &ImportJob) -> Result<ImportJobOutcome, RunFailure> {
    run_job(job, &AtomicBool::new(false), &mut |_| {})
}

fn commit_count(dir: &Path) -> usize {
    let repo = git2::Repository::open(dir).unwrap();
    let mut walk = repo.revwalk().unwrap();
    walk.push_head().unwrap();
    walk.count()
}

fn import_through_the_app(app: &mut Signex, job: ImportJob) {
    let task = app.start_library_import(job, MountScope::AllProjects);
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .unwrap();
}

#[test]
fn an_import_is_committed_mounted_for_all_projects_and_lists_its_parts() {
    signex_library::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("Conformance");
    let (mut app, _boot) = Signex::new();

    import_through_the_app(&mut app, job(dir.path(), RunMode::Import));

    let last = app.library.import.last.as_ref().expect("finished");
    let outcome = last.result.as_ref().expect("imported");
    let file = outcome.library_file.clone().unwrap();
    assert_eq!(file, out.join("Conformance.snxlib"));
    assert!(outcome.commit.is_some());
    assert!(app.library.import.running.is_none());
    assert_eq!(commit_count(&out), 1);
    let repo = git2::Repository::open(&out).unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    let message = head.message().unwrap().to_string();
    assert!(message.contains("Passives.lib1"), "{message}");
    assert!(
        message.contains("Signex-Import: example-import 0.16.0"),
        "{message}"
    );
    assert!(
        std::fs::read_to_string(out.join(".gitattributes"))
            .unwrap()
            .contains("*.snxfpt diff=snxfpt")
    );

    assert!(
        app.library.global_libraries.iter().any(|e| e.path == file),
        "recorded for all projects"
    );
    let mounted = app
        .library
        .open_libraries
        .iter()
        .find(|l| l.root == file)
        .expect("mounted");
    assert_eq!(mounted.cached_components.len(), 3, "its parts are listed");

    // Re-import: exactly one new commit, still mounted.
    import_through_the_app(&mut app, job(dir.path(), RunMode::Update));
    let last = app.library.import.last.as_ref().unwrap();
    let update = last.result.as_ref().expect("updated");
    assert!(update.commit.is_some());
    assert_eq!(update.local_commits, 0);
    assert_eq!(commit_count(&out), 2);
    assert!(app.library.library_at(&file).is_some());
}

#[test]
fn a_dirty_tree_refuses_the_update_before_the_converter_runs() {
    signex_library::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("Conformance");
    run(&job(dir.path(), RunMode::Import)).unwrap();
    std::fs::remove_file(dir.path().join("Conformance.ran")).unwrap();
    std::fs::write(out.join("symbols/mine.snxsym"), "x\n").unwrap();

    let failure = run(&job(dir.path(), RunMode::Update)).unwrap_err();

    assert!(
        matches!(&*failure.error, ImportError::UncommittedChanges { paths } if paths == &["symbols/mine.snxsym"]),
        "{:?}",
        failure.error
    );
    assert!(!dir.path().join("Conformance.ran").exists(), "not run");
    assert!(out.join("symbols/mine.snxsym").exists(), "the edit is kept");
    assert_eq!(commit_count(&out), 1);
}

#[test]
fn local_commits_are_counted_for_the_warning() {
    signex_library::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("Conformance");
    run(&job(dir.path(), RunMode::Import)).unwrap();
    std::fs::write(out.join("symbols/mine.snxsym"), "x\n").unwrap();
    signex_library::import_snapshot::commit_snapshot(&out, "add my symbol\n").unwrap();

    assert_eq!(check_update(&out).unwrap().local_commits, 1);
    let updated = run(&job(dir.path(), RunMode::Update)).unwrap();
    assert_eq!(updated.local_commits, 1);
    assert_eq!(commit_count(&out), 3);
}

#[test]
fn a_preview_writes_no_repository() {
    let dir = tempfile::tempdir().unwrap();
    let outcome = run(&job(dir.path(), RunMode::Preview)).unwrap();
    assert!(outcome.library_file.is_none() && outcome.commit.is_none());
    assert!(outcome.run.report.is_some());
    assert!(!dir.path().join("Conformance/.git").exists());
}

#[test]
fn an_update_of_a_folder_without_history_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("Conformance");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("Conformance.snxlib"), "").unwrap();
    let failure = run(&job(dir.path(), RunMode::Update)).unwrap_err();
    assert!(matches!(
        *failure.error,
        ImportError::NotAnImportedLibrary { .. }
    ));
    assert!(!dir.path().join("Conformance.ran").exists(), "not run");
}

/// Caner (2026-11-27): a repository Signex did not import is never
/// updated over, even when it is clean.
#[test]
fn an_update_of_a_repository_without_an_import_commit_is_refused() {
    signex_library::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("Conformance");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("Conformance.snxlib"), "").unwrap();
    signex_library::import_snapshot::prepare_snapshot_repo(&out).unwrap();
    signex_library::import_snapshot::commit_snapshot(&out, "My own library\n").unwrap();
    let failure = run(&job(dir.path(), RunMode::Update)).unwrap_err();
    assert!(matches!(
        *failure.error,
        ImportError::NoImportHistory { .. }
    ));
    assert!(!dir.path().join("Conformance.ran").exists(), "not run");
}

fn imported(dir: &Path) -> PathBuf {
    signex_library::git_identity::test_identity::install();
    run(&job(dir, RunMode::Import)).unwrap();
    dir.join("Conformance")
}

fn update_with(dir: &Path, body: &str) -> ImportJob {
    let mut update = job(dir, RunMode::Update);
    update.command = sh(dir, body);
    update
}

#[test]
fn a_failed_update_is_restored_to_the_last_import() {
    let dir = tempfile::tempdir().unwrap();
    let out = imported(dir.path());
    let before = std::fs::read(out.join("Conformance.snxlib")).unwrap();
    let body = "echo broken > \"$out/Conformance.snxlib\"\necho x > \"$out/symbols/added.snxsym\"\n\
                echo '{\"event\":\"summary\",\"ok\":false,\"error\":\"disk full\",\"exit\":\"failed\",\"library\":null,\"report\":null,\"files\":[],\"warnings\":[]}'\nexit 1\n";
    let failure = run(&update_with(dir.path(), body)).unwrap_err();
    assert_eq!(failure.restored, Some(Ok(())));
    assert_eq!(
        std::fs::read(out.join("Conformance.snxlib")).unwrap(),
        before
    );
    assert!(!out.join("symbols/added.snxsym").exists());
    assert!(check_update(&out).is_ok(), "clean again");
    assert_eq!(commit_count(&out), 1);
}

#[test]
fn a_silent_update_is_restored_too() {
    let dir = tempfile::tempdir().unwrap();
    let out = imported(dir.path());
    let body = "echo x > \"$out/symbols/added.snxsym\"\nexec sleep 30\n";
    let failure = run(&update_with(dir.path(), body)).unwrap_err();
    assert_eq!(*failure.error, ImportError::Silent { seconds: 1 });
    assert_eq!(failure.restored, Some(Ok(())));
    assert!(!out.join("symbols/added.snxsym").exists());
}

/// The converter has ended well, and a process it left behind still holds
/// its output: a cancel in that moment undoes the run all the same.
#[test]
fn a_cancel_after_the_converter_ended_undoes_an_import_and_an_update() {
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};
    for mode in [RunMode::Import, RunMode::Update] {
        let dir = tempfile::tempdir().unwrap();
        let updates = mode == RunMode::Update;
        let out = if updates {
            imported(dir.path())
        } else {
            dir.path().join("Conformance")
        };
        let last_act = dir.path().join("ended");
        let mut job = job(dir.path(), mode);
        job.limits.silence = Duration::from_secs(60);
        job.command = sh(
            dir.path(),
            &format!(
                "{}mkdir -p \"$out/symbols\"\necho x > \"$out/symbols/added.snxsym\"\n{}\n\
                 sleep 30 &\n: > '{}'\nexit 0\n",
                write_report_line(),
                summary("ok", true),
                last_act.display()
            ),
        );
        let cancel = AtomicBool::new(false);

        let failure = std::thread::scope(|scope| {
            let worker = scope.spawn(|| run_job(&job, &cancel, &mut |_| {}));
            let deadline = Instant::now() + Duration::from_secs(10);
            while !last_act.exists() {
                assert!(Instant::now() < deadline, "the converter never ended");
                std::thread::sleep(Duration::from_millis(10));
            }
            // Past its exit, well inside the 2 s its output is still read.
            std::thread::sleep(Duration::from_millis(300));
            cancel.store(true, Ordering::Relaxed);
            worker.join().unwrap().unwrap_err()
        });

        assert_eq!(*failure.error, ImportError::Cancelled);
        assert!(!out.join("symbols/added.snxsym").exists());
        if updates {
            assert_eq!(failure.restored, Some(Ok(())));
            assert!(check_update(&out).is_ok(), "clean again");
            assert_eq!(commit_count(&out), 1);
        } else {
            assert!(!out.exists(), "nothing kept");
        }
    }
}

/// #3123: quit during an update kills the converter mid-write and waits
/// for the worker, which has put the library back by the time the wait
/// ends.
#[test]
fn quit_during_an_update_waits_until_the_library_is_put_back() {
    use std::sync::Arc;
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};
    let dir = tempfile::tempdir().unwrap();
    let out = imported(dir.path());
    let before = std::fs::read(out.join("Conformance.snxlib")).unwrap();
    let started = dir.path().join("started");
    let body = format!(
        "echo broken > \"$out/Conformance.snxlib\"\necho x > \"$out/symbols/added.snxsym\"\n\
         : > '{}'\nexec sleep 30\n",
        started.display()
    );
    let job = update_with(dir.path(), &body);
    let stage = job.stage.clone();
    let cancel = Arc::new(AtomicBool::new(false));
    let worker = {
        let cancel = Arc::clone(&cancel);
        std::thread::spawn(move || run_job(&job, &cancel, &mut |_| {}))
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while !started.exists() {
        assert!(Instant::now() < deadline, "the converter never started");
        std::thread::sleep(Duration::from_millis(10));
    }
    // What `Signex::stop_library_import_at_quit` and the quit wait do.
    cancel.store(true, Ordering::Relaxed);
    assert!(stage.wait_at_quit(crate::library::writes::QUIT_WAIT));
    // Read before the worker is joined: the wait alone covers the restore.
    assert_eq!(
        std::fs::read(out.join("Conformance.snxlib")).unwrap(),
        before
    );
    assert!(!out.join("symbols/added.snxsym").exists());
    assert!(check_update(&out).is_ok(), "clean again");
    let failure = worker.join().unwrap().unwrap_err();
    assert_eq!(failure.restored, Some(Ok(())));
}

#[test]
fn an_update_holds_the_library_write_lock() {
    let dir = tempfile::tempdir().unwrap();
    let out = imported(dir.path());
    let file = out.join("Conformance.snxlib");
    let mut refused = None;
    let mut update = job(dir.path(), RunMode::Update);
    // The callback waits out the lock; the run must not count that as silence.
    update.limits.silence = std::time::Duration::from_secs(60);
    run_job(&update, &AtomicBool::new(false), &mut |_| {
        if refused.is_none() {
            refused = Some(signex_library::hold_library_write_lock(&file).is_err());
        }
    })
    .unwrap();
    assert_eq!(
        refused,
        Some(true),
        "an edit during the update waits and is refused"
    );
    assert!(
        signex_library::hold_library_write_lock(&file).is_ok(),
        "released after"
    );
}

#[test]
fn an_update_is_refused_while_the_library_has_unsaved_work() {
    let dir = tempfile::tempdir().unwrap();
    let out = imported(dir.path());
    let (mut app, _boot) = Signex::new();
    app.document_state
        .mark_document_dirty(&out.join("symbols/conformance-symbols.snxsym"));

    let task = app.start_library_import(job(dir.path(), RunMode::Update), MountScope::AllProjects);
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .unwrap();

    assert!(app.library.import.last.is_none(), "nothing ran");
    let card = app.document_view.error_notice.as_ref().expect("refused");
    use signex_i18n::RenderTranslatable as _;
    assert!(
        card.detail.render_en_us().contains("conformance-symbols"),
        "{}",
        card.detail.render_en_us()
    );
}

#[test]
fn a_library_id_already_open_elsewhere_is_not_recorded() {
    signex_library::git_identity::test_identity::install();
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let (mut app, _boot) = Signex::new();
    import_through_the_app(&mut app, job(first.path(), RunMode::Import));
    let first_file = first.path().join("Conformance/Conformance.snxlib");
    assert!(app.library.library_at(&first_file).is_some());

    import_through_the_app(&mut app, job(second.path(), RunMode::Import));

    let second_file = second.path().join("Conformance/Conformance.snxlib");
    assert!(app.library.library_at(&second_file).is_none());
    assert!(
        !app.library
            .global_libraries
            .iter()
            .any(|e| e.path == second_file),
        "no dangling global entry"
    );
    let card = app.document_view.error_notice.as_ref().expect("reported");
    use signex_i18n::RenderTranslatable as _;
    assert!(card.detail.render_en_us().contains("same library id"));
}

/// The converter writes into the project's folder: it does not start until
/// the folder is bound for writing, and counts as saving until it ended.
#[test]
fn an_import_into_an_open_project_needs_its_folder_bound() {
    use crate::app::agent::journal::tests_support::{bound_project, with_native_ports};
    signex_library::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    let mut app = crate::app::app_workspace(&dir.path().to_string_lossy(), &[]);
    with_native_ports(&mut app);

    import_through_the_app(&mut app, job(dir.path(), RunMode::Import));
    assert!(app.library.import.last.is_none(), "nothing ran");
    assert!(!dir.path().join("Conformance.ran").exists());

    bound_project(&mut app, dir.path());
    let task = app.start_library_import(job(dir.path(), RunMode::Import), MountScope::AllProjects);
    assert!(app.document_state.document_saves.is_any_saving());
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .unwrap();
    assert!(!app.document_state.document_saves.is_any_saving());
    let last = app.library.import.last.as_ref().expect("finished");
    assert!(last.result.is_ok());
}

/// #3076: an import into a project whose file an extension holds is
/// refused before the job starts: the converter never runs and no library
/// is written, and the project file is as it was.
#[test]
fn an_import_into_a_held_project_writes_nothing() {
    use crate::app::{test_hold_lease as hold, test_lease_holder_host as holder_host};
    let dir = tempfile::tempdir().unwrap();
    let (host, book) = holder_host();
    let mut app = crate::app::app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"])
        .with_extensions(host);
    let project = app.document_state.projects[0].path.clone();
    std::fs::write(&project, "the project file").unwrap();
    hold(&book, &project);
    let out = dir.path().join("Conformance");

    let task = app.start_library_import(job(dir.path(), RunMode::Import), MountScope::ThisProject);
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .unwrap();

    assert!(app.library.import.running.is_none(), "no import runs");
    assert!(!out.exists(), "no library was written");
    assert!(
        !dir.path().join("Conformance.ran").exists(),
        "the converter did not run"
    );
    assert!(app.document_state.projects[0].data.libraries.is_empty());
    assert_eq!(
        std::fs::read_to_string(&project).unwrap(),
        "the project file"
    );
}
