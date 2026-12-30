//! Where a recovery copy of one document may sit: the core's names
//! ([`crate::app::core::recovery_names`]) in the recovery folder, and the
//! disk questions that pick between them.
//!
//! The current key is the app-wide path comparison key
//! under the case rule of the document's volume, so two
//! spellings of one file on a case-insensitive volume share a copy and on a
//! case-sensitive volume stay distinct. Dot segments resolve lexically,
//! never by a disk lookup: `w/link/../x` and `w/x` share a key even when
//! `link` is a symlink (the key must be computable without IO, as
//! `KeyMap::lexical_key` is).
//!
//! The case rule is probed, and the probe has to give the same answer
//! before and after the document's folder is renamed or moved. It is
//! therefore asked of the nearest folder that exists, and an answer that
//! cannot be had means the host's usual rule, the same every time. Because a probe can still change its mind, a lookup
//! never trusts the current rule alone: [`all_keys`] lists every form a copy
//! may have been filed under, with either rule, and the older builds' forms.

use std::path::{Path, PathBuf};

pub(super) use crate::app::core::recovery_names::KeyForm;
use crate::app::core::recovery_names::{CaseRules, copy_name, copy_names};
use crate::app::{CaseFold, probe_directory_case};

/// Whether the volume of `document` ignores case, for keying. Asked of the
/// nearest existing folder (the document's own folder may be mid-rename), and
/// the host's usual rule ([`HOST_IGNORES_CASE`]) when the probe cannot decide.
/// Disk IO: recovery tasks only.
pub(super) fn stable_ignores_case(document: &Path) -> bool {
    stable_ignores_case_with(document, probe_directory_case)
}

/// What an undecided probe (`Err`, or `None`: nothing lettered to flip)
/// answers. A fixed host rule rather than "keep case": a probe that fails now
/// and then (an entry deleted by another process mid-probe) must give the
/// same answer every time it fails, and the one that matches the volumes the
/// host normally has. A copy filed under the other rule is still found
/// ([`all_keys`]).
pub(super) const HOST_IGNORES_CASE: bool = cfg!(any(windows, target_os = "macos"));

pub(super) fn stable_ignores_case_with(
    document: &Path,
    probe: impl Fn(&Path) -> Result<Option<bool>, String>,
) -> bool {
    let mut dir = document.parent();
    while let Some(d) = dir {
        let probed = if d.as_os_str().is_empty() {
            Path::new(".")
        } else {
            d
        };
        if probed.is_dir() {
            return probe(probed).ok().flatten().unwrap_or(HOST_IGNORES_CASE);
        }
        dir = d.parent();
    }
    HOST_IGNORES_CASE
}

/// The two case rules of this host, which the core's names are built under.
fn case_rules() -> CaseRules {
    CaseRules {
        keeping: CaseFold::from_probe(false),
        merging: CaseFold::from_probe(true),
    }
}

/// The recovery file of `document` under one key form.
pub(super) fn key_for(recovery_dir: &Path, document: &Path, form: KeyForm) -> PathBuf {
    recovery_dir.join(copy_name(document, form, case_rules()))
}

/// Every place a copy of `document` may sit, the current form (`ignores_case`)
/// first, without repeats. Pure text: no probe, no disk.
pub(super) fn all_keys(
    recovery_dir: &Path,
    document: &Path,
    ignores_case: bool,
) -> Vec<(KeyForm, PathBuf)> {
    copy_names(document, ignores_case, case_rules())
        .into_iter()
        .map(|(form, name)| (form, recovery_dir.join(name)))
        .collect()
}

/// Whether some EXISTING path other than `document` spells it up to case, in
/// any component, so a copy under a case-merging key could belong to that file
/// instead. Walks the path one component at a time, listing each folder for
/// entries whose name matches ignoring case. A folder that cannot be listed
/// for any reason but being absent counts as a variant (the safe side).
pub(super) fn has_case_variant(document: &Path) -> bool {
    use std::path::Component;
    // The fold of the merging key forms (#3819), not `str::to_lowercase`.
    let lower = |s: &std::ffi::OsStr| {
        signex_types::path_key::fold_name(&s.to_string_lossy(), CaseFold::from_probe(true))
    };
    // Every existing spelling of the prefix walked so far, and whether one of
    // them is the document's own spelling.
    let mut spellings: Vec<PathBuf> = vec![PathBuf::new()];
    let mut own = PathBuf::new();
    for component in document.components() {
        let name = match component {
            Component::Normal(name) => name,
            other => {
                for s in &mut spellings {
                    s.push(other.as_os_str());
                }
                own.push(other.as_os_str());
                continue;
            }
        };
        own.push(name);
        let mut next: Vec<PathBuf> = Vec::new();
        for prefix in &spellings {
            let dir = if prefix.as_os_str().is_empty() {
                Path::new(".")
            } else {
                prefix.as_path()
            };
            match std::fs::read_dir(dir) {
                Ok(entries) => {
                    let wanted = lower(name);
                    let before = next.len();
                    next.extend(
                        entries
                            .flatten()
                            .filter(|e| lower(&e.file_name()) == wanted)
                            .map(|e| prefix.join(e.file_name())),
                    );
                    // The listing may not show the name as given (a Windows
                    // 8.3 short name): an entry that exists under it counts.
                    if next.len() == before && std::fs::symlink_metadata(prefix.join(name)).is_ok()
                    {
                        next.push(prefix.join(name));
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return true,
            }
        }
        spellings = next;
        if spellings.is_empty() {
            return false;
        }
    }
    spellings.iter().any(|s| *s != own)
}
