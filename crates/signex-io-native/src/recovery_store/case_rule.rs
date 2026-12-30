//! Which case rule holds for a document's volume, and whether another file is
//! named like it up to case.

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
