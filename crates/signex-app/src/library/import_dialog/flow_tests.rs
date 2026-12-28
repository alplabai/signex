//! The Import Library dialog end to end, headless: a fake converter on a
//! temp PATH is discovered, previewed into a staging folder beside the
//! target (#3171), its parts drawn, then moved into place, committed and
//! mounted with no second run. The converter is run as `/bin/sh <script>`,
//! so no test execs a file it has just written.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::{ImportDialogMsg, PreviewState, Step};
use crate::app::converter_port::tests::person_access;
use crate::app::{Message, Signex};
use crate::library_import::ConverterCommand;
use crate::library_import::discovery::{DiscoveryEnv, discover_cached};
use crate::library_import::run::DESCRIBE_FOLDER;
use crate::library_import::run_tests::{PREAMBLE, summary, write_report_line};
use crate::task_driver::TaskDriver;

const DESCRIBE: &str = r#"{"contract":"1.0","converter":"fake-import","version":"1.2.3","inputs":[{"label":"Fake library","extensions":["fakelib"],"kind":"library"}]}"#;

fn fixture_library() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/fixtures/library-format/library")
}

/// Answers `describe`; a dry run writes only the report, any other run
/// copies the conformance library too. Each `library` run adds a line to
/// `counter`.
fn script(counter: &Path) -> String {
    format!(
        r#"{PREAMBLE}if [ "$1" = describe ]; then echo '{DESCRIBE}'; exit 0; fi
echo "$*" >> '{counter}'
dry=no; for a in "$@"; do [ "$a" = "--dry-run" ] && dry=yes; done
echo '{{"event":"phase","phase":"read","total":1}}'
echo '{{"event":"progress","done":1,"total":1,"item":"Fake:R1"}}'
if [ "$dry" = no ]; then mkdir -p "$out" && cp -R '{fixture}/.' "$out/"; fi
{report}{summary}
exit 0
"#,
        fixture = fixture_library().display(),
        counter = counter.display(),
        report = write_report_line(),
        summary = summary("ok", true),
    )
}

/// A converter named `signex-fake-import` in `bin`, found as discovery
/// finds one on PATH.
fn install_fake(bin: &Path) -> crate::library_import::DiscoveryCache {
    use std::os::unix::fs::PermissionsExt;
    let program = bin.join("signex-fake-import");
    std::fs::write(&program, script(&runs_log(bin))).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let env = DiscoveryEnv {
        path: Some(bin.as_os_str().to_owned()),
        list: None,
        singles: Vec::new(),
    };
    let access = person_access(DESCRIBE_FOLDER.as_ref());
    discover_cached(&access, None, &env, Duration::from_secs(10), |path| {
        ConverterCommand {
            program: PathBuf::from("/bin/sh"),
            leading_args: vec![path.into()],
        }
    })
}

/// Where the fake converter of `bin` counts its `library` runs.
fn runs_log(bin: &Path) -> PathBuf {
    bin.join("runs.log")
}

/// The `library` runs the fake converter of `bin` made, one line each.
fn runs(bin: &Path) -> Vec<String> {
    std::fs::read_to_string(runs_log(bin))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

fn d(m: ImportDialogMsg) -> Message {
    Message::Library(super::msg(m))
}

fn settle(app: &mut Signex, message: Message) {
    let task = app.update(message);
    TaskDriver::new().settle(app, task).unwrap();
}

#[test]
fn discover_preview_and_import_through_the_dialog() {
    signex_library::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let cache = install_fake(&bin);
    assert_eq!(cache.discovery.converters.len(), 1, "{:?}", cache.discovery);
    let source = dir.path().join("Passives.fakelib");
    std::fs::write(&source, "source").unwrap();
    let out = dir.path().join("libs").join("Passives");

    let (mut app, _boot) = Signex::new();
    // The open's own search reads this process's PATH; the test answers
    // with the temp PATH's instead.
    drop(app.update(super::requested_message()));
    drop(app.update(d(ImportDialogMsg::DiscoveryFinished(Some(Box::new(cache))))));
    drop(app.update(d(ImportDialogMsg::SourcesPicked(Some(vec![
        source.clone(),
    ])))));
    drop(app.update(d(ImportDialogMsg::LocationEdited(
        out.display().to_string(),
    ))));
    let state = app.library.import_dialog.as_deref().unwrap();
    assert_eq!(state.name, "Passives");
    assert_eq!(state.blocker(), None);

    // Step 2: the converter writes the library into a staging folder
    // beside the target, and its parts are drawn from there.
    settle(&mut app, d(ImportDialogMsg::NextPressed));
    let state = app.library.import_dialog.as_deref().unwrap();
    assert_eq!(state.step, Step::Preview);
    assert!(
        matches!(state.preview, Some(PreviewState::Ready(_))),
        "{:?}",
        state.preview
    );
    assert_eq!(state.parts_to_import(), 3);
    assert_eq!(state.report_items().len(), 3);
    assert_eq!(state.preview_dir, None, "no dry run");
    let staged = state.staged.as_deref().expect("a staged preview");
    let preview_dir = staged.dir().to_path_buf();
    assert_eq!(preview_dir.parent(), out.parent(), "beside the target");
    assert!(preview_dir.join("Conformance.snxlib").exists());
    assert_eq!(state.preview_parts().len(), 3, "{:?}", state.parts);
    assert!(
        !out.exists(),
        "nothing is in the library folder before Import"
    );
    assert!(app.library.import.last.as_ref().is_some());
    let previewed = runs(&bin);
    assert_eq!(previewed.len(), 1, "{previewed:?}");
    assert!(!previewed[0].contains("--dry-run"), "a real run");

    // Step 3: Import moves the preview into place, commits and mounts with
    // no second converter run; the dialog ends on the result card.
    settle(&mut app, d(ImportDialogMsg::ImportPressed));
    assert_eq!(runs(&bin).len(), 1, "the converter ran once");
    let state = app.library.import_dialog.as_deref().expect("the result");
    let result = state.finished().expect("finished");
    let facts = result.run.as_ref().expect("a run's result");
    assert_eq!(facts.mounted, Some(super::result::Mounted::AllProjects));
    assert!(facts.commit.is_some(), "the import is the first commit");
    assert_eq!(state.report_items().len(), 3);
    assert!(!preview_dir.exists(), "the staging folder was moved");
    assert!(state.staged.is_none());
    let last = app.library.import.last.as_ref().unwrap();
    let outcome = last.result.as_ref().expect("imported");
    assert_eq!(outcome.run.summary.counts.parts, 3);
    let file = outcome.library_file.clone().unwrap();
    assert!(file.starts_with(&out));
    assert!(outcome.commit.is_some());
    assert!(app.library.library_at(&file).is_some(), "mounted");
    assert!(app.library.import.running.is_none());
    // Open in Library Browser closes the dialog on the library's tab.
    settle(&mut app, d(ImportDialogMsg::OpenInBrowserPressed));
    assert!(app.library.import_dialog.is_none());
}

/// The dialog through Import into `out` from `source`, ending on the
/// result.
fn import_through_the_dialog(app: &mut Signex, bin: &Path, source: &Path, out: &Path) {
    drop(app.update(super::requested_message()));
    let cache = install_fake(bin);
    drop(app.update(d(ImportDialogMsg::DiscoveryFinished(Some(Box::new(cache))))));
    drop(app.update(d(ImportDialogMsg::SourcesPicked(Some(vec![
        source.to_path_buf(),
    ])))));
    drop(app.update(d(ImportDialogMsg::LocationEdited(
        out.display().to_string(),
    ))));
    settle(app, d(ImportDialogMsg::NextPressed));
}

/// #3123: Import into a folder that holds an imported library offers an
/// update; once taken, the preview's button runs `--update` and the result
/// says it was updated, with no new commit when nothing changed.
#[test]
fn an_import_into_an_imported_library_offers_an_update_and_runs_it() {
    use crate::library_import::RunMode;
    signex_library::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let source = dir.path().join("Passives.fakelib");
    std::fs::write(&source, "source").unwrap();
    let out = dir.path().join("libs").join("Passives");
    let (mut app, _boot) = Signex::new();
    import_through_the_dialog(&mut app, &bin, &source, &out);
    settle(&mut app, d(ImportDialogMsg::ImportPressed));
    drop(app.update(d(ImportDialogMsg::Closed)));

    // The same source into the same folder: offered, not run.
    import_through_the_dialog(&mut app, &bin, &source, &out);
    let state = app.library.import_dialog.as_deref().unwrap();
    assert_eq!(state.step, Step::Source);
    let offer = state.update_offer.expect("an update is offered");
    assert!(!offer.accepted);
    assert_eq!(offer.local_commits, 0);
    assert_eq!(state.blocker(), Some(super::source::Blocker::UpdateOffered));
    assert!(app.library.import.running.is_none(), "nothing ran");

    // Taken: the preview, still a dry run into a temp folder (#3171
    // stages only a new import), then the update.
    assert_eq!(runs(&bin).len(), 1, "the first import ran once");
    settle(&mut app, d(ImportDialogMsg::UpdateAccepted));
    let state = app.library.import_dialog.as_deref().unwrap();
    assert_eq!(state.step, Step::Preview);
    assert!(state.is_update());
    assert!(state.staged.is_none() && state.preview_dir.is_some());
    let previewed = runs(&bin);
    assert!(previewed[1].contains("--dry-run"), "{previewed:?}");
    settle(&mut app, d(ImportDialogMsg::ImportPressed));
    let ran = runs(&bin);
    assert_eq!(ran.len(), 3, "{ran:?}");
    assert!(ran[2].contains("--update"), "{ran:?}");
    let state = app.library.import_dialog.as_deref().unwrap();
    let facts = state
        .finished()
        .and_then(|r| r.run.as_ref())
        .expect("the update's result");
    assert_eq!(facts.mode, RunMode::Update);
    assert_eq!(facts.commit, None, "an unchanged re-import adds no commit");
    assert!(out.join("import-report.json").exists());
}

#[test]
fn a_folder_that_holds_files_sends_the_import_back_to_step_one() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let cache = install_fake(&bin);
    let out = dir.path().join("taken");
    std::fs::create_dir(&out).unwrap();
    std::fs::write(out.join("mine.txt"), "keep").unwrap();

    let (mut app, _boot) = Signex::new();
    drop(app.update(super::requested_message()));
    drop(app.update(d(ImportDialogMsg::DiscoveryFinished(Some(Box::new(cache))))));
    drop(app.update(d(ImportDialogMsg::SourcesPicked(Some(vec![
        dir.path().join("P.fakelib"),
    ])))));
    drop(app.update(d(ImportDialogMsg::LocationEdited(
        out.display().to_string(),
    ))));
    settle(&mut app, d(ImportDialogMsg::NextPressed));
    let state = app.library.import_dialog.as_deref().unwrap();
    assert_eq!(state.step, Step::Source);
    assert!(state.target_problem.is_some());
    assert!(app.library.import.running.is_none(), "no run started");
    assert_eq!(
        std::fs::read_to_string(out.join("mine.txt")).unwrap(),
        "keep"
    );
}

/// Cancel always gives the window back, whatever the converter does: it
/// repeats its progress on one item forever, says nothing, or ignores
/// termination and never exits. The run is started through the engine and
/// the dialog's own Cancel (pressed twice while an item is in flight).
#[test]
fn cancel_gives_the_window_back_whatever_the_converter_does() {
    use crate::library_import::run_tests::{request, sh};
    use crate::library_import::{ImportJob, MountScope, ProgressEvent, RunLimits, RunMode};
    let heartbeat = "while :; do echo '{\"event\":\"progress\",\"done\":1,\"total\":3,\"item\":\"A\"}'; sleep 0.05; done\n";
    let silent = "sleep 30\n";
    let stubborn = "trap '' TERM INT HUP; while :; do sleep 0.1; done\n";
    for (body, in_flight) in [(heartbeat, true), (silent, false), (stubborn, false)] {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("P");
        let job = ImportJob {
            command: sh(dir.path(), body),
            converter: "fake-import".into(),
            converter_version: "1".into(),
            request: request(out.clone(), RunMode::Import),
            limits: RunLimits {
                silence: Duration::from_secs(60),
                poll: Duration::from_millis(10),
            },
            stage: Default::default(),
            adopt: None,
        };
        let (mut app, _boot) = Signex::new();
        let task = app.start_library_import(job, MountScope::AllProjects);
        app.library.import_dialog = Some(Box::new(super::ImportDialogState {
            step: Step::Import,
            awaiting: Some(RunMode::Import),
            location: out.display().to_string(),
            ..super::ImportDialogState::new()
        }));
        if in_flight {
            app.library.import.running.as_mut().unwrap().progress = Some(ProgressEvent::Progress {
                done: 1,
                total: Some(3),
                item: Some("A".into()),
            });
        }
        drop(app.update(d(ImportDialogMsg::CancelPressed)));
        if in_flight {
            // Waiting for A; the second press stops it now.
            drop(app.update(d(ImportDialogMsg::CancelPressed)));
        }
        let started = std::time::Instant::now();
        TaskDriver::new().settle(&mut app, task).unwrap();
        assert!(started.elapsed() < Duration::from_secs(10), "{body}");
        let state = app.library.import_dialog.as_deref().expect("open");
        assert_eq!(
            state.import_end,
            Some(super::ImportEnd::Cancelled {
                folder: super::FolderAfter::Removed
            }),
            "{body}"
        );
        assert!(!out.exists(), "{body}: nothing kept");
        drop(app.update(d(ImportDialogMsg::Closed)));
        assert!(app.library.import_dialog.is_none(), "{body}: closes");
    }
}

/// #3124: a converter that dies without a result, and one that exits 1
/// with its own error, each end step 3 on their own words with the end of
/// their error output, and the folder they wrote removed.
#[test]
fn a_crash_and_a_fatal_exit_show_the_end_of_the_error_output() {
    use crate::library_import::run_tests::{request, sh, summary};
    use crate::library_import::{ImportJob, MountScope, RunLimits, RunMode};
    let crash = "echo 'reading R1' >&2\nmkdir -p \"$out\"; : > \"$out/half.snxsym\"\nkill -9 $$\n";
    let fatal = format!(
        "echo 'bad record at 12' >&2\n{}\nexit 1\n",
        summary("failed", false)
    );
    for (body, id, tail) in [
        (
            crash.to_string(),
            signex_i18n::ids::LIBRARY_IMPORT_DIALOG_CRASHED,
            "reading R1",
        ),
        (
            fatal,
            signex_i18n::ids::LIBRARY_IMPORT_DIALOG_FATAL,
            "bad record at 12",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("P");
        let job = ImportJob {
            command: sh(dir.path(), &body),
            converter: "fake-import".into(),
            converter_version: "1".into(),
            request: request(out.clone(), RunMode::Import),
            limits: RunLimits {
                silence: Duration::from_secs(30),
                poll: Duration::from_millis(10),
            },
            stage: Default::default(),
            adopt: None,
        };
        let (mut app, _boot) = Signex::new();
        let task = app.start_library_import(job, MountScope::AllProjects);
        app.library.import_dialog = Some(Box::new(super::ImportDialogState {
            step: Step::Import,
            awaiting: Some(RunMode::Import),
            location: out.display().to_string(),
            ..super::ImportDialogState::new()
        }));
        TaskDriver::new().settle(&mut app, task).unwrap();
        let state = app.library.import_dialog.as_deref().expect("open");
        let Some(super::ImportEnd::Failed {
            reason,
            folder,
            stderr_tail,
        }) = &state.import_end
        else {
            panic!("{body}: {:?}", state.import_end);
        };
        assert_eq!(reason.id(), Some(id), "{body}");
        assert_eq!(folder, &super::FolderAfter::Removed, "{body}");
        assert!(stderr_tail.contains(tail), "{body}: {stderr_tail}");
        assert!(!out.exists(), "{body}: what it wrote is gone");
    }
}

/// #3171: a library folder that appears after the preview refuses the
/// move, both at the dialog's folder check (it holds a file) and at the
/// engine's own check just before the move (an empty folder that was not
/// there); the preview stays on step 2 for another try, which then moves
/// it in with still one converter run. Back removes a preview.
#[test]
fn a_folder_that_appeared_after_the_preview_keeps_it_for_another_try() {
    signex_library::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let source = dir.path().join("Passives.fakelib");
    std::fs::write(&source, "source").unwrap();
    let out = dir.path().join("libs").join("Passives");
    let (mut app, _boot) = Signex::new();
    import_through_the_dialog(&mut app, &bin, &source, &out);
    let staged_dir = |app: &Signex| {
        let state = app.library.import_dialog.as_deref().unwrap();
        state.staged.as_deref().map(|s| s.dir().to_path_buf())
    };
    let preview = staged_dir(&app).expect("staged");

    std::fs::create_dir(&out).unwrap();
    std::fs::write(out.join("mine.txt"), "keep").unwrap();
    settle(&mut app, d(ImportDialogMsg::ImportPressed));
    let state = app.library.import_dialog.as_deref().unwrap();
    assert_eq!(state.step, Step::Preview);
    assert!(state.move_problem.is_some());
    assert_eq!(staged_dir(&app), Some(preview.clone()));
    assert!(preview.join("Conformance.snxlib").exists());
    assert_eq!(
        std::fs::read_to_string(out.join("mine.txt")).unwrap(),
        "keep"
    );

    // Empty now, but it was not there when the preview ran.
    std::fs::remove_file(out.join("mine.txt")).unwrap();
    settle(&mut app, d(ImportDialogMsg::ImportPressed));
    let state = app.library.import_dialog.as_deref().unwrap();
    assert_eq!(state.step, Step::Preview, "{:?}", state.import_end);
    let problem = state.move_problem.as_ref().expect("refused");
    assert_eq!(
        problem.id(),
        Some(signex_i18n::ids::LIBRARY_IMPORT_TARGET_CHANGED)
    );
    assert!(preview.join("Conformance.snxlib").exists(), "kept");

    std::fs::remove_dir(&out).unwrap();
    settle(&mut app, d(ImportDialogMsg::ImportPressed));
    let state = app.library.import_dialog.as_deref().unwrap();
    assert!(state.finished().is_some(), "{:?}", state.import_end);
    assert!(out.join("Conformance.snxlib").exists());
    assert!(!preview.exists());
    assert_eq!(runs(&bin).len(), 1, "never converted again");

    // A second preview, left by Back: its folder goes.
    drop(app.update(d(ImportDialogMsg::Closed)));
    let other = dir.path().join("libs").join("Other");
    import_through_the_dialog(&mut app, &bin, &source, &other);
    let preview = staged_dir(&app).expect("staged");
    settle(&mut app, d(ImportDialogMsg::BackPressed));
    assert!(!preview.exists(), "Back removes the preview");
    assert!(staged_dir(&app).is_none());
    assert!(!other.exists());
}

/// #3351: a target that gained a file after the dialog's own folder check,
/// with the preview folder gone too, is refused with nothing touched. The
/// dialog ends as Refused (the "nothing was changed" words), not Failed.
#[test]
fn a_changed_target_with_the_preview_gone_ends_refused_not_failed() {
    signex_library::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let source = dir.path().join("Passives.fakelib");
    std::fs::write(&source, "source").unwrap();
    let out = dir.path().join("libs").join("Passives");
    let (mut app, _boot) = Signex::new();
    import_through_the_dialog(&mut app, &bin, &source, &out);
    let preview = {
        let state = app.library.import_dialog.as_deref().unwrap();
        state.staged.as_deref().unwrap().dir().to_path_buf()
    };

    std::fs::remove_dir_all(&preview).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("mine.txt"), "keep").unwrap();
    // The folder check passed a moment before the file appeared.
    let state = app.library.import_dialog.as_deref_mut().unwrap();
    state.pending_run = Some(crate::library_import::RunMode::Import);
    settle(
        &mut app,
        d(ImportDialogMsg::TargetChecked {
            location: out.clone(),
            check: super::TargetCheck::Free,
        }),
    );
    let state = app.library.import_dialog.as_deref().unwrap();
    assert!(
        matches!(state.import_end, Some(super::ImportEnd::Refused { .. })),
        "{:?}",
        state.import_end
    );
    assert!(state.staged.is_none(), "no preview is left to try again");
    assert_eq!(
        std::fs::read_to_string(out.join("mine.txt")).unwrap(),
        "keep"
    );
}
