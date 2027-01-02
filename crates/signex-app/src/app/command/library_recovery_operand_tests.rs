//! #3013 — `recover_library`: the Library Missing and Git Repository Missing
//! choices (mockup row 138) on the GUI path (`Signex::update` with the
//! dialog's buttons and its file pick) and the headless path (operands),
//! leaving the same state.

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable;
use signex_types::project::{LibraryEntry, LibraryEntryKind};

use super::{CommandArgs, CommandOutcome};
use crate::app::{Message, Signex};
use crate::io_ports::HeadlessAnswers;
use crate::keymap::AppCommandId;
use crate::library::messages::LibraryMessage;
use crate::library::recovery::{GitMissingChoice, LibraryMissingChoice, RecoveryDialog};
use crate::task_driver::TaskDriver;

fn settle(app: &mut Signex, task: iced::Task<Message>) {
    TaskDriver::new().settle(app, task).expect("settles");
}

fn send(app: &mut Signex, msg: LibraryMessage) {
    let task = app.update(Message::Library(msg));
    settle(app, task);
}

fn headless(app: &mut Signex, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new("recover_library").expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    let (outcome, task) = app.run_headless_command_in_test(&command, args);
    settle(app, task);
    outcome
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

fn arg(name: &str, path: &Path) -> String {
    format!("{name}={}", path.display())
}

/// An app with the project of `dir` open, listing the library `gone`, which
/// is not on disk, and its Library Missing recovery open, as a failed mount
/// leaves it.
fn app_missing(dir: &Path) -> (Signex, PathBuf) {
    let mut app =
        crate::app::handlers::menu::export::tests::app_workspace(&dir.to_string_lossy(), &[]);
    let gone = dir.join("gone").join("gone.snxlib");
    let project = &mut app.document_state.projects[0];
    project.data.libraries.push(LibraryEntry {
        path: gone.clone(),
        kind: LibraryEntryKind::Shared,
        library_id: None,
        unknown: Default::default(),
    });
    let owner = project.id;
    app.library.raise_missing_library(&gone, owner);
    (app, gone)
}

/// The libraries the project lists, and whether a recovery is still open.
fn left(app: &Signex) -> (Vec<PathBuf>, bool, bool) {
    let project = &app.document_state.projects[0];
    let listed = project
        .data
        .libraries
        .iter()
        .map(|entry| project.data.resolve_library_path(entry))
        .collect();
    (
        listed,
        app.library.recovery.is_some(),
        app.document_state.is_document_dirty(&project.path),
    )
}

#[test]
fn remove_from_project_by_operands_is_the_dialogs_button() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut by_dialog, _) = app_missing(dir.path());
    send(
        &mut by_dialog,
        LibraryMessage::RecoveryLibraryMissing(LibraryMissingChoice::RemoveFromProject),
    );
    let (mut by_command, gone) = app_missing(dir.path());
    let outcome = headless(&mut by_command, &[&arg("path", &gone), "action=remove"]);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert_eq!(left(&by_command), left(&by_dialog));
    assert_eq!(left(&by_command), (Vec::new(), false, true));
}

/// Skip for now leaves the library listed and skipped; the command raises a
/// skipped library's recovery again, as the status bar chip does.
#[test]
fn skip_by_operands_is_the_dialogs_close_and_a_skipped_library_is_raised_again() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut by_dialog, _) = app_missing(dir.path());
    send(
        &mut by_dialog,
        LibraryMessage::RecoveryLibraryMissing(LibraryMissingChoice::Cancel),
    );
    let (mut by_command, gone) = app_missing(dir.path());
    let outcome = headless(&mut by_command, &[&arg("path", &gone), "action=skip"]);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert_eq!(left(&by_command), left(&by_dialog));
    assert_eq!(
        by_command.library.missing.skipped(),
        std::slice::from_ref(&gone)
    );

    let outcome = headless(&mut by_command, &[&arg("path", &gone), "action=remove"]);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert_eq!(left(&by_command), (Vec::new(), false, true));
}

#[test]
fn locate_by_operands_is_the_dialogs_file_pick() {
    let dir = tempfile::tempdir().expect("tempdir");
    let found = dir.path().join("found").join("found.snxlib");
    crate::library::commands::create_library_file(&found, &Default::default()).expect("library");

    let (mut by_dialog, _) = app_missing(dir.path());
    let answers = HeadlessAnswers::default();
    by_dialog.configure_headless(answers.clone());
    answers.replace_all([("path".to_string(), found.display().to_string())]);
    send(
        &mut by_dialog,
        LibraryMessage::RecoveryLibraryMissing(LibraryMissingChoice::Locate),
    );

    let (mut by_command, gone) = app_missing(dir.path());
    let outcome = headless(
        &mut by_command,
        &[
            &arg("path", &gone),
            "action=locate",
            &arg("located", &found),
        ],
    );
    let CommandOutcome::Answered(answer) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    assert_eq!(answer["located"], found.display().to_string());
    assert_eq!(left(&by_command), left(&by_dialog));
    assert_eq!(left(&by_command), (vec![found.clone()], false, true));
    assert!(by_command.library.library_at(&found).is_some());
}

/// Skip for now on Git Repository Missing opens the library read only; the
/// command does what the button does.
#[test]
fn read_only_by_operands_is_git_missings_skip() {
    let dir = tempfile::tempdir().expect("tempdir");
    let lib = dir.path().join("lib").join("lib.snxlib");
    crate::library::commands::create_library_file(&lib, &Default::default()).expect("library");
    let git_missing = || RecoveryDialog::GitMissing {
        path: lib.clone(),
        remote: None,
        error: None,
    };
    let (mut by_dialog, _boot) = Signex::new();
    by_dialog.library.recovery = Some(git_missing());
    send(
        &mut by_dialog,
        LibraryMessage::RecoveryGitMissing(GitMissingChoice::Skip),
    );
    let (mut by_command, _boot) = Signex::new();
    by_command.library.recovery = Some(git_missing());
    let outcome = headless(&mut by_command, &[&arg("path", &lib), "action=read_only"]);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    let state = |app: &Signex| {
        (
            app.library.recovery.is_some(),
            app.library.library_at(&lib).is_some(),
            app.library.is_read_only(&lib),
        )
    };
    assert_eq!(state(&by_command), state(&by_dialog));
    assert!(!state(&by_command).0, "the recovery is answered");
}

fn git_missing_for(path: &Path) -> RecoveryDialog {
    RecoveryDialog::GitMissing {
        path: path.to_path_buf(),
        remote: None,
        error: None,
    }
}

/// #3275: `read_only` is answered only once the mount landed, so the library
/// is open by the time the agent hears.
#[test]
fn read_only_is_answered_once_the_mount_landed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let lib = dir.path().join("lib").join("lib.snxlib");
    crate::library::commands::create_library_file(&lib, &Default::default()).expect("library");
    let (mut app, _boot) = Signex::new();
    app.library.recovery = Some(git_missing_for(&lib));
    let outcome = headless(&mut app, &[&arg("path", &lib), "action=read_only"]);
    let CommandOutcome::Answered(answer) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    assert_eq!(answer["action"], "read_only");
    assert!(app.library.library_at(&lib).is_some(), "mounted");
    // The boot queue holds other libraries' opens; this one's has landed.
    assert!(
        !app.library.pending_mounts.contains_key(&lib),
        "its mount has landed"
    );
}

/// #3275: a library that does not open is refused with why, never answered.
#[test]
fn a_read_only_open_that_fails_is_refused_not_answered() {
    let dir = tempfile::tempdir().expect("tempdir");
    let lib = dir.path().join("lib").join("lib.snxlib");
    let (mut app, _boot) = Signex::new();
    app.library.recovery = Some(git_missing_for(&lib));
    let reason = refusal(headless(
        &mut app,
        &[&arg("path", &lib), "action=read_only"],
    ));
    assert!(reason.contains("did not open read only"), "{reason}");
    assert!(app.library.library_at(&lib).is_none());
}

/// #3275: no mount lands for a library that is open already, so waiting on
/// one would hang the agent; it is answered at once.
#[test]
fn read_only_of_an_already_open_library_is_answered_at_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    let lib = dir.path().join("lib").join("lib.snxlib");
    crate::library::commands::create_library_file(&lib, &Default::default()).expect("library");
    let (mut app, _boot) = Signex::new();
    crate::library::commands::open_library(&mut app.library, lib.clone()).expect("open");
    app.library.recovery = Some(git_missing_for(&lib));
    let outcome = headless(&mut app, &[&arg("path", &lib), "action=read_only"]);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
}

/// #3275: an open already preparing lands on its own; the command is refused
/// rather than left waiting, and the recovery stays open.
#[test]
fn read_only_of_a_library_whose_open_is_preparing_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let lib = dir.path().join("lib").join("lib.snxlib");
    crate::library::commands::create_library_file(&lib, &Default::default()).expect("library");
    let (mut app, _boot) = Signex::new();
    app.library.recovery = Some(git_missing_for(&lib));
    app.library
        .pending_mounts
        .insert(lib.clone(), crate::library::mount::MountIntent::Silent);
    let reason = refusal(headless(
        &mut app,
        &[&arg("path", &lib), "action=read_only"],
    ));
    assert!(reason.contains("is still being opened"), "{reason}");
    assert!(app.library.recovery.is_some(), "the recovery stays open");
}

/// #3275: a picked file that does not open is refused, not answered.
#[test]
fn a_locate_whose_file_does_not_open_is_refused_not_answered() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, gone) = app_missing(dir.path());
    let nowhere = dir.path().join("nowhere").join("nowhere.snxlib");
    let reason = refusal(headless(
        &mut app,
        &[
            &arg("path", &gone),
            "action=locate",
            &arg("located", &nowhere),
        ],
    ));
    assert!(reason.contains("did not open as a library"), "{reason}");
    assert!(app.library.library_at(&nowhere).is_none());
}

/// #4064: the refusal carries the open's own reason, not a pointer to its
/// card or recovery, and the refusal slot is empty afterwards.
#[test]
fn a_locate_whose_file_does_not_open_answers_with_the_opens_reason() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, gone) = app_missing(dir.path());
    let nowhere = dir.path().join("nowhere").join("nowhere.snxlib");
    let reason = refusal(headless(
        &mut app,
        &[
            &arg("path", &gone),
            "action=locate",
            &arg("located", &nowhere),
        ],
    ));
    assert!(reason.contains("did not open as a library: "), "{reason}");
    assert!(reason.contains("no .snxlib file at"), "{reason}");
    assert!(!reason.contains("says why"), "{reason}");
    assert!(!app.document_state.command_refusal.is_armed());
    assert!(app.library.library_at(&nowhere).is_none());
}

/// Re-init on Git Repository Missing: the command presses the dialog's
/// button, `git init` and the first commit run off the UI thread under the
/// test Git identity, and both paths leave the library with its history.
#[test]
fn reinit_by_operands_is_git_missings_reinit() {
    signex_library::git_identity::test_identity::install();
    let dir = tempfile::tempdir().expect("tempdir");
    // Each path re-inits its own library, since a re-init changes the disk.
    let without_history = |name: &str| {
        let lib = dir.path().join(name).join(format!("{name}.snxlib"));
        crate::library::commands::create_library_file(&lib, &Default::default()).expect("library");
        assert!(!lib.parent().expect("folder").join(".git").exists());
        lib
    };
    let git_missing = |path: &Path| RecoveryDialog::GitMissing {
        path: path.to_path_buf(),
        remote: None,
        error: None,
    };
    let state = |app: &Signex, lib: &Path| {
        (
            app.library.recovery.is_some(),
            lib.parent().expect("folder").join(".git").exists(),
            app.library.library_at(lib).is_some(),
            app.library.is_read_only(lib),
        )
    };

    let dialog_lib = without_history("dialog");
    let (mut by_dialog, _boot) = Signex::new();
    by_dialog.library.recovery = Some(git_missing(&dialog_lib));
    send(
        &mut by_dialog,
        LibraryMessage::RecoveryGitMissing(GitMissingChoice::ReInit),
    );

    let command_lib = without_history("command");
    let (mut by_command, _boot) = Signex::new();
    by_command.library.recovery = Some(git_missing(&command_lib));
    let outcome = headless(
        &mut by_command,
        &[&arg("path", &command_lib), "action=reinit"],
    );
    let CommandOutcome::Answered(answer) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    assert_eq!(answer["action"], "reinit");
    assert_eq!(
        state(&by_command, &command_lib),
        state(&by_dialog, &dialog_lib)
    );
    let (open, has_history, _, read_only) = state(&by_command, &command_lib);
    assert!(!open, "the recovery is answered");
    assert!(has_history, "the worker ran `git init`");
    assert!(!read_only, "a re-init library is writable");
}

/// #3250: a Re-init whose `git init` fails (the library file is gone) is
/// refused with why, never answered as done; the recovery stays open.
#[test]
fn a_reinit_that_fails_is_refused_not_answered() {
    signex_library::git_identity::test_identity::install();
    let dir = tempfile::tempdir().expect("tempdir");
    let lib = dir.path().join("lib").join("lib.snxlib");
    std::fs::create_dir_all(lib.parent().expect("folder")).expect("folder");
    let (mut app, _boot) = Signex::new();
    app.library.recovery = Some(RecoveryDialog::GitMissing {
        path: lib.clone(),
        remote: None,
        error: None,
    });
    let reason = refusal(headless(&mut app, &[&arg("path", &lib), "action=reinit"]));
    assert!(reason.contains("Re-init failed"), "{reason}");
    assert!(app.library.recovery.is_some(), "the recovery stays open");
}

#[test]
fn what_no_recovery_asks_is_refused_with_nothing_changed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, gone) = app_missing(dir.path());
    let other = dir.path().join("other.snxlib");
    let path = arg("path", &gone);
    let elsewhere = arg("path", &other);
    for (operands, needle) in [
        (vec![path.as_str(), "action=fix"], "`action` is one of"),
        (
            vec![path.as_str(), "action=locate"],
            "`locate` needs the operand `located`",
        ),
        (vec![elsewhere.as_str(), "action=remove"], "The recovery of"),
        (
            vec![path.as_str(), "action=reinit"],
            "No Git Repository Missing recovery is open",
        ),
    ] {
        let reason = refusal(headless(&mut app, &operands));
        assert!(reason.contains(needle), "{operands:?}: {reason}");
    }
    assert_eq!(left(&app), (vec![gone.clone()], true, false));

    // With no recovery open, a library nobody skipped is not a missing one.
    app.library.finish_recovery();
    let reason = refusal(headless(&mut app, &[&elsewhere, "action=remove"]));
    assert!(reason.contains("is not a missing library"), "{reason}");
}

/// #3250: what would make the dialog's Re-init do nothing is refused up
/// front, never left waiting: a library still being written, and a
/// read-only one. No `git init` runs and the recovery stays open.
#[test]
fn a_reinit_of_a_busy_or_read_only_library_is_refused_up_front() {
    signex_library::git_identity::test_identity::install();
    let dir = tempfile::tempdir().expect("tempdir");
    let lib = dir.path().join("lib").join("lib.snxlib");
    crate::library::commands::create_library_file(&lib, &Default::default()).expect("library");
    let git = lib.parent().expect("folder").join(".git");
    let (mut app, _boot) = Signex::new();
    app.library.recovery = Some(RecoveryDialog::GitMissing {
        path: lib.clone(),
        remote: None,
        error: None,
    });
    let operands = [arg("path", &lib), "action=reinit".to_string()];
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();

    let busy = app.library.writes.turn(&lib);
    let reason = refusal(headless(&mut app, &operands));
    assert!(reason.contains("is still being written"), "{reason}");
    drop(busy);
    assert!(app.library.recovery.is_some(), "the recovery stays open");
    assert!(!git.exists(), "no re-init ran");

    app.library.stock_library_root = Some(lib.clone());
    let reason = refusal(headless(&mut app, &operands));
    assert!(reason.contains("cannot be re-initialised"), "{reason}");
    assert!(app.library.recovery.is_some(), "the recovery stays open");
    assert!(!git.exists(), "no re-init ran");
}
