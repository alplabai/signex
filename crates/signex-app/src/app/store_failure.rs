//! Why a store port did not do an effect, in the words of a Messages line:
//! one wording for every caller that performs effects through a
//! `Performer` (the project tree's symbol read, a person's package run, an
//! export's files).

use signex_io::Failure;
use signex_vcs::VersionFailure;

use crate::app::core::ports::effect::{EffectResult, NotPerformed};

/// What a history failure this version cannot name says.
const VERSION_UNREAD: &str = "the version could not be read";

/// The store kept its reply past the performer's deadline.
pub(super) const OVERDUE: &str = "the store did not answer in time";

/// Why an export's effect brought back no answer of its own kind.
pub(super) fn unanswered(answer: Result<EffectResult, NotPerformed>) -> String {
    match answer {
        Ok(EffectResult::Unsupported(_)) => "no output store is installed".into(),
        Ok(_) => "the store answered something else".into(),
        Err(NotPerformed::Refused(refused)) => refused.to_string(),
        Err(NotPerformed::Lost) => "the store lost the write".into(),
        Err(NotPerformed::Overdue) => OVERDUE.into(),
    }
}

/// Why the version history could not be read.
pub(super) fn no_version(failure: &VersionFailure) -> String {
    match failure {
        VersionFailure::NoHistory(why) => {
            format!("the project folder has no version history that opens ({why})")
        }
        VersionFailure::UnknownRevision(why) => format!("there is no such version ({why})"),
        VersionFailure::NotInRevision => "the file is not in that version".into(),
        VersionFailure::Store(failure) => {
            failure_text(failure, "the project folder", VERSION_UNREAD)
        }
        _ => VERSION_UNREAD.into(),
    }
}

/// `failure` as a Messages line says it. `reach` names what the effect may
/// reach, for a refused reference ("the folders this open may reach");
/// `unnamed` is what a failure this version cannot name says.
pub(super) fn failure_text(failure: &Failure, reach: &str, unnamed: &str) -> String {
    match failure {
        Failure::NotFound => "it is not there".into(),
        Failure::MissingParentDir => "its folder is not there".into(),
        Failure::PermissionNeeded(cause) => format!("permission is needed ({cause})"),
        Failure::ReadOnly(cause) => format!("it is read-only ({cause})"),
        Failure::UnsupportedKey => "this platform cannot name it".into(),
        Failure::RefusedReference => format!("it lies outside {reach} (refused reference)"),
        Failure::LinkAtName => "a link sits at its name, so the output was not written there \
                                and the file the link leads to is untouched"
            .into(),
        Failure::NotBound => "no folder bound for it is held open".into(),
        Failure::TimedOut => OVERDUE.into(),
        Failure::NoBin => "its folder has no recycle bin".into(),
        Failure::Io(cause) => cause.clone(),
        _ => unnamed.into(),
    }
}
