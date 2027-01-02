//! `recover_library` (#3013, mockup row 138): the choices of the Library
//! Missing and Git Repository Missing recoveries as one command. It answers
//! the recovery open for the library, raising it again first when the person
//! skipped it earlier, and sends the dialog's own choice through
//! `Signex::update`. A recovery open for another library is never answered
//! for it. Broken Binding's choices are not here: Re-bind picks a file in a
//! window, and Remove row is a library row write (#2944).

use std::path::Path;

use iced::Task;
use serde_json::json;
use signex_i18n::{Translatable, ids};

use super::library_dialog_operands::{needs, path, refuse, send, text};
use super::{CommandArgs, CommandOutcome};
use crate::app::agent::{AgentMsg, QueryAnswered, WaitingCommand};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::library::messages::LibraryMessage;
use crate::library::recovery::{GitMissingChoice, LibraryMissingChoice, RecoveryDialog};

use super::Ran;

/// The library a recovery is about.
fn recovery_library(dialog: &RecoveryDialog) -> &Path {
    match dialog {
        RecoveryDialog::LibraryMissing { path } | RecoveryDialog::GitMissing { path, .. } => path,
        RecoveryDialog::BrokenPrimitiveBinding { library_path, .. } => library_path,
    }
}

fn shown(path: &Path) -> String {
    path.display().to_string()
}

/// Make the Library Missing recovery of `library` the open one: it is open
/// already, or the person skipped it and it is raised again, as the status
/// bar chip raises it. Any other library's open recovery is left alone.
fn open_missing(app: &mut Signex, library: &Path) -> Result<(), Translatable> {
    if let Some(open) = &app.library.recovery {
        let is_it = matches!(open, RecoveryDialog::LibraryMissing { path } if path == library);
        if is_it && !app.library.missing.is_locating() {
            return Ok(());
        }
        return Err(Translatable::new(ids::LIBRARY_COMMAND_RECOVERY_OTHER)
            .arg("path", shown(recovery_library(open))));
    }
    let skipped = app.library.missing.skipped().iter().any(|p| p == library);
    match app.owning_project_of_library(library) {
        Some(owner) if skipped && app.library.library_at(library).is_none() => {
            app.library.raise_missing_library(library, owner);
            Ok(())
        }
        _ => Err(Translatable::new(ids::LIBRARY_COMMAND_RECOVERY_NOT_MISSING)
            .arg("path", shown(library))),
    }
}

/// `locate`, `remove` or `skip` on the Library Missing recovery of `library`.
fn answer_missing(app: &mut Signex, library: &Path, action: &str, args: &CommandArgs) -> Ran {
    // `locate` names its file before anything is raised or changed.
    let located = path(args, "located");
    if action == "locate" && located.is_none() {
        return refuse(Translatable::new(ids::LIBRARY_COMMAND_RECOVERY_LOCATED));
    }
    if let Err(reason) = open_missing(app, library) {
        return refuse(reason);
    }
    let task = match (action, located) {
        // Locate…'s pick, answered with `located` once it opened: the open
        // and the repointing run inside this `send`, so what they left is
        // read straight after it (#3275).
        ("locate", Some(located)) => {
            app.library.missing.start_locating(library.to_path_buf());
            // The open's own reason is the answer, never Messages (#4064).
            app.document_state
                .arm_command_refusal(Some(located.clone()));
            let task = send(
                app,
                LibraryMessage::RecoveryLibraryMissingLocateResult(Some(located.clone())),
            );
            let why = app.document_state.take_command_refusal();
            if app.library.library_at(&located).is_none() {
                return (
                    CommandOutcome::Disabled {
                        reason: locate_failed(&located, why),
                    },
                    task,
                );
            }
            task
        }
        ("remove", _) => send(
            app,
            LibraryMessage::RecoveryLibraryMissing(LibraryMissingChoice::RemoveFromProject),
        ),
        // Skip for now is the dialog's close.
        _ => send(
            app,
            LibraryMessage::RecoveryLibraryMissing(LibraryMissingChoice::Cancel),
        ),
    };
    (
        CommandOutcome::Answered(answer(library, action, args)),
        task,
    )
}

/// Why the picked library `located` did not open: the open's reason, or
/// that it gave none.
fn locate_failed(located: &Path, why: Option<String>) -> Translatable {
    match why {
        Some(why) => Translatable::new(ids::LIBRARY_COMMAND_RECOVERY_LOCATE_FAILED)
            .arg("located", shown(located))
            .arg("error", why),
        None => Translatable::new(ids::LIBRARY_COMMAND_RECOVERY_LOCATE_NO_REASON)
            .arg("located", shown(located)),
    }
}

/// `reinit` or `read_only` on the Git Repository Missing recovery open for
/// `library`.
fn answer_git_missing(app: &mut Signex, library: &Path, action: &str, args: &CommandArgs) -> Ran {
    let open = matches!(
        &app.library.recovery,
        Some(RecoveryDialog::GitMissing { path, .. }) if path == library
    );
    if !open {
        return refuse(
            Translatable::new(ids::LIBRARY_COMMAND_RECOVERY_NO_GIT).arg("path", shown(library)),
        );
    }
    if action != "reinit" {
        return read_only(app, library, action, args);
    }
    // What makes the dialog's Re-init do nothing is refused here, so the
    // re-init that is sent always runs and lands.
    if app.library.is_read_only_target(library) {
        return refuse(
            Translatable::new(ids::NOTICE_STOCK_LIBRARY_NOT_REINITIALISED)
                .arg("path", shown(library)),
        );
    }
    if app.library.writes.pending(library) > 0 {
        return refuse(
            Translatable::new(ids::LIBRARY_COMMAND_RECOVERY_BUSY).arg("path", shown(library)),
        );
    }
    let Ok(command) = AppCommandId::new("recover_library") else {
        return refuse(Translatable::new(ids::LIBRARY_COMMAND_RECOVERY_ACTION));
    };
    let waiting = app.wait_for_command(&command, args);
    let ticket = waiting.ticket;
    let task = send(
        app,
        LibraryMessage::RecoveryGitMissing(GitMissingChoice::ReInit),
    );
    let task = answered_when_reinit(task, waiting, answer(library, action, args));
    (CommandOutcome::Deferred { ticket }, task)
}

/// `read_only` on the Git Repository Missing recovery open for `library`:
/// answered once the library is open without its history (#3275). One
/// already open is answered at once, since no mount lands for it; one whose
/// open is already preparing is refused, since that open lands on its own
/// and this command would wait on a message it never gets.
fn read_only(app: &mut Signex, library: &Path, action: &str, args: &CommandArgs) -> Ran {
    let answered = answer(library, action, args);
    let skip = LibraryMessage::RecoveryGitMissing(GitMissingChoice::Skip);
    if app.library.library_at(library).is_some() {
        let task = send(app, skip);
        return (CommandOutcome::Answered(answered), task);
    }
    if app.library.pending_mounts.contains_key(library) {
        return refuse(
            Translatable::new(ids::LIBRARY_COMMAND_RECOVERY_MOUNTING).arg("path", shown(library)),
        );
    }
    let Ok(command) = AppCommandId::new("recover_library") else {
        return refuse(Translatable::new(ids::LIBRARY_COMMAND_RECOVERY_ACTION));
    };
    let waiting = app.wait_for_command(&command, args);
    let ticket = waiting.ticket;
    let task = send(app, skip);
    let task = answered_when_mounted(task, waiting, library.to_path_buf(), answered);
    (CommandOutcome::Deferred { ticket }, task)
}

/// `task` with `recover_library action=read_only` answered once the mount in
/// it lands (#3275): `answer`, or why the library did not open. The mount's
/// own message still runs, for its tab and its error card.
fn answered_when_mounted(
    task: Task<Message>,
    waiting: WaitingCommand,
    library: std::path::PathBuf,
    answer: serde_json::Value,
) -> Task<Message> {
    task.then(move |message| {
        let finished = match &message {
            Message::Library(LibraryMessage::MountFinished { path, prepared })
                if *path == library =>
            {
                prepared.outcome()
            }
            _ => None,
        };
        let Some(outcome) = finished else {
            return Task::done(message);
        };
        let answer = match outcome {
            Ok(()) => Ok(answer.clone()),
            Err(error) => Err(
                Translatable::new(ids::LIBRARY_COMMAND_RECOVERY_READ_ONLY_FAILED)
                    .arg("path", shown(&library))
                    .arg("error", error),
            ),
        };
        let answered = QueryAnswered {
            waiting: waiting.clone(),
            document: library.clone(),
            answer,
        };
        let answered = Message::Agent(AgentMsg::QueryAnswered(Box::new(answered)));
        Task::batch([Task::done(message), Task::done(answered)])
    })
}

/// `task` with `recover_library action=reinit` answered once the `git
/// init` in it lands (#3250): `answer`, or why the re-init failed.
fn answered_when_reinit(
    task: Task<Message>,
    waiting: WaitingCommand,
    answer: serde_json::Value,
) -> Task<Message> {
    task.then(move |message| {
        let finished = match &message {
            Message::Library(LibraryMessage::GitReinitFinished { path, result }) => {
                let answer = match result {
                    Ok(()) => Ok(answer.clone()),
                    Err(error) => Err(Translatable::new(ids::LIBRARY_RECOVERY_GIT_REINIT_FAILED)
                        .arg("error", error.clone())),
                };
                Some((path.clone(), answer))
            }
            _ => None,
        };
        let Some((document, answer)) = finished else {
            return Task::done(message);
        };
        let answered = QueryAnswered {
            waiting: waiting.clone(),
            document,
            answer,
        };
        let answered = Message::Agent(AgentMsg::QueryAnswered(Box::new(answered)));
        Task::batch([Task::done(message), Task::done(answered)])
    })
}

fn answer(library: &Path, action: &str, args: &CommandArgs) -> serde_json::Value {
    json!({
        "library": shown(library),
        "action": action,
        "located": path(args, "located").map(|located| shown(&located)),
    })
}

/// `recover_library path=<.snxlib> action=locate|remove|skip|reinit|read_only
/// [located=<.snxlib>]`: Locate… (with `located`), Remove from project and
/// Skip for now of Library Missing; Re-init and Skip for now (the library
/// opened read-only) of Git Repository Missing. A Re-init is answered once
/// its `git init` landed, or refused with why it failed (#3250). A
/// `read_only` is answered once the library mounted, or refused with why it
/// did not; one already mounted is answered at once, one whose open is
/// already preparing is refused (#3275). A `locate` is answered once the
/// picked library mounted, or refused when it did not open (#3275).
/// `remove` and `skip` are plain state changes of an open dialog.
pub(super) fn recover_library(app: &mut Signex, args: &CommandArgs) -> Ran {
    let Some(library) = path(args, "path") else {
        return needs("recover_library", "path");
    };
    match text(args, "action") {
        Some(action @ ("locate" | "remove" | "skip")) => {
            answer_missing(app, &library, action, args)
        }
        Some(action @ ("reinit" | "read_only")) => answer_git_missing(app, &library, action, args),
        _ => refuse(Translatable::new(ids::LIBRARY_COMMAND_RECOVERY_ACTION)),
    }
}
