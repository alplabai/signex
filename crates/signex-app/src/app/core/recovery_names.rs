//! The file names a recovery copy of one document may sit under (ADR-0006:
//! "The core computes every recovery key, legacy forms included"). Names, not
//! paths: the folder is the store's. Pure text, no probe and no host read;
//! the two case rules of the host come in as [`CaseRules`].
//!
//! The current name is keyed by the app-wide path comparison key under the
//! case rule of the document's volume. A probe can change its mind and older
//! builds keyed otherwise, so [`copy_names`] lists every form a copy may have
//! been filed under. A name that is not UTF-8 is hashed by its replacement
//! text, as every build so far did.

use std::path::{Path, PathBuf};

use signex_io::{RecoveryName, RecoveryNames, StoreKey, StoreKeyError};
use signex_types::lexical_path::normalize_clamped;
use signex_types::path_key::CaseFold;

use crate::app::core::project::paths::path_key_with;

/// Extension that marks a file as a recovery copy.
pub const SIDECAR_EXTENSION: &str = "recovery";

/// The name of a document whose path ends in no file name.
const NAMELESS_DOCUMENT: &str = "document";

/// How this host compares paths on a volume of either kind.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct CaseRules {
    /// On a volume that keeps `A` and `a` apart.
    pub(crate) keeping: CaseFold,
    /// On a volume that reads them as one name.
    pub(crate) merging: CaseFold,
}

/// One way a key has been built.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum KeyForm {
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

impl KeyForm {
    /// Whether a copy under this form may belong to a spelling other than the
    /// one asked about, because the key merges spellings that differ in case.
    pub(crate) fn merges_spellings(self) -> bool {
        matches!(
            self,
            Self::Keyed(true) | Self::FoldedAsGiven | Self::FoldedRaw
        )
    }
}

/// FNV-1a over `bytes`; also the stamp of a draft without a revision counter.
pub fn bytes_hash(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn file_name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| NAMELESS_DOCUMENT.to_string())
}

fn named(name: &str, hash: u64) -> String {
    format!("{name}-{hash:016x}.{SIDECAR_EXTENSION}")
}

fn raw_hash(path: &Path) -> u64 {
    bytes_hash(path.to_string_lossy().as_bytes())
}

fn as_given_hash(path: &Path) -> u64 {
    raw_hash(&normalize_clamped(path))
}

/// The recovery file name of `document` under one key form.
pub(crate) fn copy_name(document: &Path, form: KeyForm, rules: CaseRules) -> String {
    let folded = || PathBuf::from(path_key_with(document, rules.merging));
    match form {
        KeyForm::Keyed(ignores_case) => {
            let rule = if ignores_case {
                rules.merging
            } else {
                rules.keeping
            };
            let key = path_key_with(document, rule);
            let name = key
                .rsplit('/')
                .next()
                .filter(|n| !n.is_empty())
                .unwrap_or(NAMELESS_DOCUMENT);
            named(name, bytes_hash(key.as_bytes()))
        }
        KeyForm::AsGiven => named(&file_name_of(document), as_given_hash(document)),
        KeyForm::Raw => named(&file_name_of(document), raw_hash(document)),
        KeyForm::FoldedAsGiven => {
            let f = folded();
            named(&file_name_of(&f), as_given_hash(&f))
        }
        KeyForm::FoldedRaw => {
            let f = folded();
            named(&file_name_of(&f), raw_hash(&f))
        }
    }
}

/// What the recovery store files the copy of `document` under. The document is
/// named by its whole path as one root, so a relative path, one with `..` and
/// a row preview's path each keep the copy they have.
///
/// # Errors
///
/// The path is empty or holds NUL, so it names no document.
pub(crate) fn recovery_names(
    document: &Path,
    rules: CaseRules,
) -> Result<RecoveryNames, StoreKeyError> {
    let older = [
        KeyForm::AsGiven,
        KeyForm::Raw,
        KeyForm::FoldedAsGiven,
        KeyForm::FoldedRaw,
    ];
    RecoveryNames::new(
        document_key(document)?,
        copy_name(document, KeyForm::Keyed(false), rules),
        copy_name(document, KeyForm::Keyed(true), rules),
        older.map(|form| RecoveryName {
            name: copy_name(document, form, rules),
            merges_spellings: form.merges_spellings(),
        }),
    )
}

/// The key the recovery store and its grants name `document` by.
///
/// # Errors
///
/// As [`recovery_names`].
pub(crate) fn document_key(document: &Path) -> Result<StoreKey, StoreKeyError> {
    StoreKey::root(document.as_os_str().as_encoded_bytes())
}

/// Every name a copy of `document` may have, the current form
/// (`ignores_case`) first, without repeats.
pub(crate) fn copy_names(
    document: &Path,
    ignores_case: bool,
    rules: CaseRules,
) -> Vec<(KeyForm, String)> {
    let forms = [
        KeyForm::Keyed(ignores_case),
        KeyForm::Keyed(!ignores_case),
        KeyForm::AsGiven,
        KeyForm::Raw,
        KeyForm::FoldedAsGiven,
        KeyForm::FoldedRaw,
    ];
    let mut names: Vec<(KeyForm, String)> = Vec::new();
    for form in forms {
        let name = copy_name(document, form, rules);
        if names.iter().all(|(_, known)| *known != name) {
            names.push((form, name));
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINUX: CaseRules = CaseRules {
        keeping: CaseFold::PRESERVE,
        merging: CaseFold::case_only(),
    };
    const MACOS: CaseRules = CaseRules {
        keeping: CaseFold::PRESERVE,
        merging: CaseFold::apfs(),
    };
    const WINDOWS: CaseRules = CaseRules {
        keeping: CaseFold {
            fold_case: false,
            ..CaseFold::FOLD
        },
        merging: CaseFold::FOLD,
    };

    /// The current names of all three host families, on any host. The hashes
    /// are literals from a separate FNV-1a calculation; the older forms and
    /// the host's own path rules are pinned in `autosave/key_golden_tests.rs`.
    #[test]
    fn the_current_names_follow_the_rules_handed_in() {
        let letters = "/w/Cafe\u{301}_\u{39f}\u{394}\u{39f}\u{3a3}.snxsch";
        let table = [
            (
                LINUX,
                letters,
                "Cafe\u{301}_\u{39f}\u{394}\u{39f}\u{3a3}.snxsch-6da91948470a4b3f.recovery",
                "cafe\u{301}_\u{3bf}\u{3b4}\u{3bf}\u{3c3}.snxsch-a84f14bfa7cee784.recovery",
            ),
            (
                MACOS,
                letters,
                "Cafe\u{301}_\u{39f}\u{394}\u{39f}\u{3a3}.snxsch-6da91948470a4b3f.recovery",
                "caf\u{e9}_\u{3bf}\u{3b4}\u{3bf}\u{3c3}.snxsch-0211fca1bff1e80c.recovery",
            ),
            (
                WINDOWS,
                "C:\\Work\\..\\Lib\\U1.snxsym",
                "U1.snxsym-9df99f4a5ee06a7d.recovery",
                "u1.snxsym-67b91249a674f61d.recovery",
            ),
        ];
        for (rules, document, keeping, merging) in table {
            let name = |form| copy_name(Path::new(document), form, rules);
            assert_eq!(name(KeyForm::Keyed(false)), keeping);
            assert_eq!(name(KeyForm::Keyed(true)), merging);
        }
    }

    /// The store is handed every form, and any path a document has names it.
    #[test]
    fn the_store_is_handed_every_form_for_any_path() {
        for document in ["/w/A.snxsch", "a/../B.snxsch", "part_123"] {
            let path = Path::new(document);
            let names = recovery_names(path, LINUX).expect("names");
            for ignores_case in [false, true] {
                let handed = names.candidates(ignores_case).into_iter();
                let handed: Vec<String> = handed.map(|form| form.name.clone()).collect();
                let every = copy_names(path, ignores_case, LINUX).into_iter();
                let every: Vec<String> = every.map(|(_, name)| name).collect();
                assert_eq!(handed, every, "{document}");
            }
            assert_eq!(names.document().root_bytes(), document.as_bytes());
        }
        assert!(recovery_names(Path::new(""), LINUX).is_err());
    }
}
