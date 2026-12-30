//! Which case rule holds for a document's volume, and whether another file is
//! named like it up to case.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fmt;
use std::path::{Component, Path, PathBuf};

use signex_io::{RecoveryNames, StoreKey};
use signex_types::path_key::{CaseFold, fold_key, fold_name};

use crate::scoped_fs::path_of;

/// Whether the volume of a folder ignores case: `None` when there is nothing
/// to tell it by, `Err` when it could not be asked.
pub(super) type CaseProbe = dyn Fn(&Path) -> Result<Option<bool>, String> + Send + Sync;

pub(super) struct CaseRule {
    /// The answer of an undecided probe. A fixed one, not "keeps case": a
    /// probe that fails now and then must give one answer every time, and
    /// a copy filed under the other rule is still found.
    pub(super) undecided: bool,
    pub(super) probe: Box<CaseProbe>,
}

impl fmt::Debug for CaseRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CaseRule")
            .field("undecided", &self.undecided)
            .finish_non_exhaustive()
    }
}

impl CaseRule {
    /// Whether the volume of `document` ignores case. Asked of the nearest
    /// folder that is there, since the document's own may be mid-rename.
    pub(super) fn ignores_case(&self, document: &Path) -> bool {
        document
            .ancestors()
            .skip(1)
            .map(or_here)
            .find(|folder| folder.is_dir())
            .and_then(|folder| (self.probe)(folder).ok().flatten())
            .unwrap_or(self.undecided)
    }

    /// The name the copy of `names`' document is filed under now.
    pub(super) fn current(&self, names: &RecoveryNames) -> String {
        let ignores_case = self.ignores_case(&document_path(names.document()));
        names.current(ignores_case).name.clone()
    }

    /// Whether `one` and `other` are one document, each spelled under its
    /// volume's rule.
    pub(super) fn is_same_document(&self, one: &Path, other: &Path) -> bool {
        let key = |path: &Path| fold_key(path, CaseFold::from_probe(self.ignores_case(path)));
        key(one) == key(other)
    }

    /// Whether one of `roots`, a document each or a folder of
    /// `documents_below`, names `document` as its volume spells it. The
    /// volume is asked only when the texts differ in case alone.
    pub(super) fn is_named(&self, roots: &BTreeSet<StoreKey>, document: &StoreKey) -> bool {
        let path = document_path(document);
        let names_it = |root: &StoreKey, fold: CaseFold| {
            let key = fold_key(&path, fold);
            let below = key.strip_prefix(&fold_key(&document_path(root), fold));
            match root.root_bytes().ends_with(b"/") {
                true => below.is_some_and(|below| below.starts_with('/')),
                false => below == Some(""),
            }
        };
        let is_named = |ignores_case| {
            let fold = CaseFold::from_probe(ignores_case);
            roots.iter().any(|root| names_it(root, fold))
        };
        is_named(false) || (is_named(true) && self.ignores_case(&path))
    }
}

/// The path of a document. A key this platform cannot hold gives the text a
/// person would read: nothing is there, and its copy is still found.
pub(super) fn document_path(document: &StoreKey) -> PathBuf {
    path_of(document).unwrap_or_else(|| PathBuf::from(document.to_string()))
}

/// `name` as the names that merge spellings fold it.
pub(super) fn merged(name: &OsStr) -> String {
    fold_name(&name.to_string_lossy(), CaseFold::from_probe(true))
}

/// The folder a relative path without one is read in.
fn or_here(folder: &Path) -> &Path {
    if folder.as_os_str().is_empty() {
        return Path::new(".");
    }
    folder
}

/// Whether some path that is there, other than `document`, spells it up to
/// case in any component, so a copy under a name that merges spellings could
/// be that file's. Each folder on the way is listed. One that cannot be
/// listed for any reason but being absent counts as such a path.
pub(super) fn has_case_variant(document: &Path) -> bool {
    // Every spelling found of the part walked so far.
    let mut spellings = vec![PathBuf::new()];
    let mut own = PathBuf::new();
    for component in document.components() {
        own.push(component.as_os_str());
        let Component::Normal(name) = component else {
            for spelling in &mut spellings {
                spelling.push(component.as_os_str());
            }
            continue;
        };
        let mut next = Vec::new();
        for folder in &spellings {
            match spelled_like(folder, name) {
                Ok(found) => next.extend(found),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return true,
            }
        }
        if next.is_empty() {
            return false;
        }
        spellings = next;
    }
    spellings.iter().any(|spelling| *spelling != own)
}

/// The entries of `folder` named like `name` up to case.
fn spelled_like(folder: &Path, name: &OsStr) -> std::io::Result<Vec<PathBuf>> {
    let wanted = merged(name);
    let found: Vec<PathBuf> = std::fs::read_dir(or_here(folder))?
        .flatten()
        .filter(|entry| merged(&entry.file_name()) == wanted)
        .map(|entry| folder.join(entry.file_name()))
        .collect();
    // The listing may not show the name as given (a Windows 8.3 short name).
    let given = folder.join(name);
    if found.is_empty() && std::fs::symlink_metadata(&given).is_ok() {
        return Ok(vec![given]);
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    //! #3819: names are compared up to case with the fold of the path keys
    //! (`fold_name`), not `str::to_lowercase`.

    use super::*;

    /// Whether a folder holding only `there` has a case variant of `asked`.
    fn is_variant(there: &str, asked: &str) -> bool {
        let tmp = tempfile::tempdir().expect("tempdir");
        std::fs::write(tmp.path().join(there), b"x").expect("write");
        has_case_variant(&tmp.path().join(asked))
    }

    /// A file whose name differs from the document's only by a final sigma
    /// (`Σ` lowercases to `ς` at the end of a word, the path key folds both
    /// to `σ`) is a case variant, so a copy under a case-merging key is not
    /// adopted for the wrong file. The `_` ends the word: before a `.` and a
    /// letter, `Σ` is not final and lowercases to `σ` anyway.
    #[test]
    fn a_final_sigma_spelling_is_a_case_variant() {
        assert!(is_variant(
            "\u{3bf}\u{3b4}\u{3bf}\u{3c3}_1.snxsch",
            "\u{39f}\u{394}\u{39f}\u{3a3}_1.snxsch"
        ));
    }

    /// A long s (`ſ`) folds to `s` under the path key; `to_lowercase` keeps it.
    #[test]
    fn a_long_s_spelling_is_a_case_variant() {
        assert!(is_variant("\u{17f}heet.snxsch", "sheet.snxsch"));
    }

    /// Behaviour pin: a name that differs by more than case is no variant.
    #[test]
    fn another_name_is_no_case_variant() {
        assert!(!is_variant("other.snxsch", "sheet.snxsch"));
    }
}
