//! Why a store port did not do an effect, in the words of a Messages line:
//! one wording for every caller that performs effects through a
//! `Performer` (the project tree's symbol read, a person's package run).

use signex_io::Failure;

/// The store kept its reply past the performer's deadline.
pub(super) const OVERDUE: &str = "the store did not answer in time";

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
        Failure::Io(cause) => cause.clone(),
        _ => unnamed.into(),
    }
}
