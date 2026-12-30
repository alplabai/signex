//! The file names a recovery copy of one document may sit under (ADR-0006:
//! "The core computes every recovery key, legacy forms included"). Names, not
//! paths: the folder is the store's. Pure text, no probe and no host read; how
//! the host compares paths comes in as `rule`, which is given whether the
//! volume ignores case.
//!
//! The current name is keyed by the app-wide path comparison key under the
//! case rule of the document's volume. A probe can change its mind and older
//! builds keyed otherwise, so [`recovery_names`] lists every form a copy may
//! have been filed under. A name that is not UTF-8 is hashed by its replacement
//! text, as every build so far did.

use std::path::{Path, PathBuf};

use signex_io::{RecoveryName, RecoveryNames, StoreKey, StoreKeyError, documents_below};
use signex_types::lexical_path::normalize_clamped;
use signex_types::path_key::CaseFold;

use crate::app::core::project::paths::path_key_with;

/// Extension that marks a file as a recovery copy.
pub const SIDECAR_EXTENSION: &str = "recovery";

/// The name of a document whose path ends in no file name.
const NAMELESS_DOCUMENT: &str = "document";

/// FNV-1a over `bytes`; also the stamp of a draft without a revision counter.
pub fn bytes_hash(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn named(name: &str, hash: u64) -> String {
    format!("{name}-{hash:016x}.{SIDECAR_EXTENSION}")
}

/// `path` as spelled, hashed by the text `keyed`.
fn as_spelled(path: &Path, keyed: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy());
    let hash = bytes_hash(keyed.to_string_lossy().as_bytes());
    named(name.as_deref().unwrap_or(NAMELESS_DOCUMENT), hash)
}

/// The current name of the copy of `document` on a volume compared by
/// `volume`.
pub(crate) fn current_name(document: &Path, volume: CaseFold) -> String {
    let key = path_key_with(document, volume);
    let name = key
        .rsplit('/')
        .next()
        .filter(|n| !n.is_empty())
        .unwrap_or(NAMELESS_DOCUMENT);
    named(name, bytes_hash(key.as_bytes()))
}

/// The names older builds filed the copy of `document` under, in the order
/// they are looked up. `merging` is the rule of a volume that ignores case.
pub(crate) fn older_names(document: &Path, merging: CaseFold) -> [RecoveryName; 4] {
    let folded = PathBuf::from(path_key_with(document, merging));
    let form = |name, merges_spellings| RecoveryName {
        name,
        merges_spellings,
    };
    [
        // Builds from #1530 to #1540: the dot-segment normalised text.
        form(as_spelled(document, &normalize_clamped(document)), false),
        // Builds before #1510: the raw text.
        form(as_spelled(document, document), false),
        // The case-folded spelling both ways (the carry of #1530).
        form(as_spelled(&folded, &normalize_clamped(&folded)), true),
        form(as_spelled(&folded, &folded), true),
    ]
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
    rule: fn(bool) -> CaseFold,
) -> Result<RecoveryNames, StoreKeyError> {
    RecoveryNames::new(
        document_key(document)?,
        current_name(document, rule(false)),
        current_name(document, rule(true)),
        older_names(document, rule(true)),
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

/// The key a grant names every document below `folder` by.
///
/// # Errors
///
/// The path holds NUL.
pub(crate) fn folder_key(folder: &Path) -> Result<StoreKey, StoreKeyError> {
    documents_below(folder.as_os_str().as_encoded_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    type Rule = fn(bool) -> CaseFold;

    fn linux(ignores_case: bool) -> CaseFold {
        match ignores_case {
            true => CaseFold::case_only(),
            false => CaseFold::PRESERVE,
        }
    }

    fn macos(ignores_case: bool) -> CaseFold {
        match ignores_case {
            true => CaseFold::apfs(),
            false => CaseFold::PRESERVE,
        }
    }

    fn windows(ignores_case: bool) -> CaseFold {
        CaseFold {
            fold_case: ignores_case,
            ..CaseFold::FOLD
        }
    }

    /// The current names of all three host families, on any host. The hashes
    /// are literals from a separate FNV-1a calculation; the older forms and
    /// the host's own path rules are pinned in `autosave/key_golden_tests.rs`.
    #[test]
    fn the_current_names_follow_the_rules_handed_in() {
        let letters = "/w/Cafe\u{301}_\u{39f}\u{394}\u{39f}\u{3a3}.snxsch";
        let table = [
            (
                linux as Rule,
                letters,
                "Cafe\u{301}_\u{39f}\u{394}\u{39f}\u{3a3}.snxsch-6da91948470a4b3f.recovery",
                "cafe\u{301}_\u{3bf}\u{3b4}\u{3bf}\u{3c3}.snxsch-a84f14bfa7cee784.recovery",
            ),
            (
                macos,
                letters,
                "Cafe\u{301}_\u{39f}\u{394}\u{39f}\u{3a3}.snxsch-6da91948470a4b3f.recovery",
                "caf\u{e9}_\u{3bf}\u{3b4}\u{3bf}\u{3c3}.snxsch-0211fca1bff1e80c.recovery",
            ),
            (
                windows,
                "C:\\Work\\..\\Lib\\U1.snxsym",
                "U1.snxsym-9df99f4a5ee06a7d.recovery",
                "u1.snxsym-67b91249a674f61d.recovery",
            ),
        ];
        for (rule, document, keeping, merging) in table {
            let name = |ignores_case| current_name(Path::new(document), rule(ignores_case));
            assert_eq!(name(false), keeping);
            assert_eq!(name(true), merging);
        }
    }

    /// The store is handed every form, and any path a document has names it.
    #[test]
    fn the_store_is_handed_every_form_for_any_path() {
        for document in ["/w/A.snxsch", "a/../B.snxsch", "part_123"] {
            let path = Path::new(document);
            let names = recovery_names(path, linux).expect("names");
            for ignores_case in [false, true] {
                let handed = names.candidates(ignores_case).into_iter();
                let handed: Vec<String> = handed.map(|form| form.name.clone()).collect();
                let current =
                    [ignores_case, !ignores_case].map(|case| current_name(path, linux(case)));
                let older = older_names(path, linux(true)).map(|form| form.name);
                let mut every: Vec<String> = Vec::new();
                for name in current.into_iter().chain(older) {
                    if !every.contains(&name) {
                        every.push(name);
                    }
                }
                assert_eq!(handed, every, "{document}");
            }
            assert_eq!(names.document().root_bytes(), document.as_bytes());
        }
        assert!(recovery_names(Path::new(""), linux).is_err());
    }
}
