//! Where a test looks for the recovery copy of a document: the core's names
//! ([`crate::app::core::recovery_names`]) in a recovery folder, under the
//! case rule of the document's volume. The recovery store asks the volume by
//! itself, and its own tests hold its answer.

use std::path::{Path, PathBuf};

use crate::app::core::recovery_names::current_name;
#[cfg(test)]
use crate::app::core::recovery_names::older_names;
use crate::app::{CaseFold, probe_directory_case};
use crate::configure::native::HOST_IGNORES_CASE;

/// One way a key has been built.
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum KeyForm {
    /// The current key under a case rule (`true`: the volume ignores case).
    Keyed(bool),
    /// Builds from #1530 to #1540: the dot-segment normalised text as spelled.
    AsGiven,
    /// Builds before #1510: the raw text as spelled.
    Raw,
    /// The case-folded spelling of the path, as-given hashed (the carry of #1530).
    FoldedAsGiven,
    /// The case-folded spelling of the path, raw hashed.
    FoldedRaw,
}

/// Whether the volume of `document` ignores case, asked of the nearest folder
/// that is there. Test support only (this module is built for tests): the
/// store decides by its own rule, the native adapter's
/// `CaseRule::ignores_case`, and this is how a test finds where it filed a
/// copy.
pub(super) fn stable_ignores_case(document: &Path) -> bool {
    let here = |folder: &Path| match folder.as_os_str().is_empty() {
        true => PathBuf::from("."),
        false => folder.to_path_buf(),
    };
    let mut folders = document.ancestors().skip(1).map(here);
    folders
        .find(|folder| folder.is_dir())
        .and_then(|folder| probe_directory_case(&folder).ok().flatten())
        .unwrap_or(HOST_IGNORES_CASE)
}

/// The recovery file of `document` under the current key form.
pub(super) fn current_key(recovery_dir: &Path, document: &Path, ignores_case: bool) -> PathBuf {
    recovery_dir.join(current_name(document, CaseFold::from_probe(ignores_case)))
}

/// The recovery file of `document` under one key form.
#[cfg(test)]
pub(super) fn key_for(recovery_dir: &Path, document: &Path, form: KeyForm) -> PathBuf {
    let [as_given, raw, folded_as_given, folded_raw] =
        older_names(document, CaseFold::from_probe(true));
    let older = match form {
        KeyForm::Keyed(ignores_case) => return current_key(recovery_dir, document, ignores_case),
        KeyForm::AsGiven => as_given,
        KeyForm::Raw => raw,
        KeyForm::FoldedAsGiven => folded_as_given,
        KeyForm::FoldedRaw => folded_raw,
    };
    recovery_dir.join(older.name)
}

/// Every place a copy of `document` may sit, the current form (`ignores_case`)
/// first, without repeats, as the store is handed them. Pure text: no probe,
/// no disk.
#[cfg(test)]
pub(super) fn all_keys(recovery_dir: &Path, document: &Path, ignores_case: bool) -> Vec<PathBuf> {
    let names = crate::app::core::recovery_names::recovery_names(document, CaseFold::from_probe);
    let names = names.expect("a document's path");
    let candidates = names.candidates(ignores_case).into_iter();
    candidates
        .map(|form| recovery_dir.join(&form.name))
        .collect()
}
