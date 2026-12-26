//! The client side of the registry (#1924), for `signex-cli`: find who holds
//! a project, or hold it for a headless run. The registry, token and endpoint
//! rules are the ones the app's side writes by (`registry`, `files`,
//! `channel`), so there is one format; this file only reads them with the
//! checks a client owes. See `docs/AGENT_SOCKET.md`, "Client".

use std::path::{Path, PathBuf};

use signex_io::{LeaseFence, ProjectHold, ProjectHolder, RunningApp};

use super::LOCK_FENCE;
use super::channel::random_boot_id;
use super::files::{self, REGISTRY_DIR};
use super::registry::{self, Entry, Kind, Owner};

/// The project's canonical path, which names its entry and its holders.
fn canonical(project: &Path) -> Result<PathBuf, String> {
    std::fs::canonicalize(project).map_err(|error| format!("{}: {error}", project.display()))
}

/// Remove the entry of `project` in `dir`, if it is stale now and is this
/// user's own plain file (never a link or another user's file). An entry whose
/// project has been locked since it was read is left alone: a window opening
/// it writes its entry after taking the lock.
pub(super) fn remove_stale(dir: &Path, project: &Path) -> Result<(), String> {
    if lookup_in(dir, project)? != ProjectHolder::Stale {
        return Ok(());
    }
    let canonical = canonical(project)?;
    if registry::lock_is_held(&registry::lock_path(dir, &canonical)) {
        return Ok(());
    }
    files::remove_if_ours(&registry::entry_path(dir, &canonical))
}

/// Read the entry of `project` in `dir`. The entry is found by the digest of
/// the project's canonical path, and what it names is never trusted: the
/// endpoint to connect to is the one its boot id gives, never its `socket`
/// text.
///
/// An app started with another environment may keep its runtime directory
/// elsewhere (`alternates`, see `files::alternate_dirs`): a project it holds
/// there is found too, and wins over a free or stale answer here.
pub(super) fn lookup_with(
    dir: &Path,
    project: &Path,
    alternates: &[PathBuf],
) -> Result<ProjectHolder, String> {
    let nobody =
        |found: &ProjectHolder| matches!(found, ProjectHolder::Free | ProjectHolder::Stale);
    let primary = lookup_in(dir, project)?;
    if !nobody(&primary) {
        return Ok(primary);
    }
    for other in alternates {
        // An unusable other folder is no reason to stop: it is not the one
        // this process would use.
        if let Ok(found) = lookup_in(other, project)
            && !nobody(&found)
        {
            return Ok(found);
        }
    }
    Ok(primary)
}

fn lookup_in(dir: &Path, project: &Path) -> Result<ProjectHolder, String> {
    let canonical = canonical(project)?;
    match std::fs::symlink_metadata(dir) {
        Ok(_) => files::check_dir(dir)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ProjectHolder::Free);
        }
        Err(error) => return Err(format!("cannot inspect {}: {error}", dir.display())),
    }
    let path = registry::entry_path(dir, &canonical);
    // The lock decides whether anyone has the project open (a window holds it
    // shared, a headless run exclusively); the entry only says who, and where
    // to attach. An entry is never stale while its lock is held.
    let held = registry::lock_is_held(&registry::lock_path(dir, &canonical));
    let Some(entry) = registry::read_entry(&path) else {
        return Ok(if held {
            ProjectHolder::NotListening { pid: None }
        } else {
            ProjectHolder::Free
        });
    };
    // Not ours to judge: neither live nor stale, and never removed or replaced.
    if !registry::is_known(&entry) {
        return Err(format!(
            "{} is in format {}, newer than this signex-cli reads; not touching it",
            path.display(),
            entry.format
        ));
    }
    if !held {
        return Ok(ProjectHolder::Stale);
    }
    let names_this_project = entry.project == canonical.to_string_lossy();
    Ok(match entry.kind {
        Kind::Headless if names_this_project && entry.socket.is_empty() => {
            ProjectHolder::HeadlessRun { pid: entry.pid }
        }
        Kind::Gui if names_this_project && registry::attachable(dir, &entry) => {
            ProjectHolder::App(RunningApp {
                pid: entry.pid,
                boot_id: entry.boot_id,
                protocol: entry.protocol,
            })
        }
        _ => ProjectHolder::NotListening {
            pid: Some(entry.pid),
        },
    })
}

/// A headless run's hold on a project: an entry of kind `headless` that a GUI
/// opening the project sees, and an exclusive lock on the project's lock file
/// for the run's whole life. The entry is live while the lock is held, and the
/// kernel drops the lock with the process, so a run killed by a signal and a
/// reused process id are both found stale. Dropping the hold removes the entry;
/// the (empty) lock file stays.
#[derive(Debug)]
pub(super) struct Hold {
    dir: PathBuf,
    owner: Owner,
    _lock: std::fs::File,
}

impl ProjectHold for Hold {
    fn fence(&self) -> LeaseFence {
        LOCK_FENCE
    }
}

/// Hold `project` for this process. Fails if another headless run holds it,
/// a running app has it registered, or the entry cannot be written.
pub(super) fn hold_with(
    dir: &Path,
    project: &Path,
    alternates: &[PathBuf],
) -> Result<Hold, String> {
    hold_checked(dir, project, alternates, || {})
}

/// [`hold_with`]; `between` runs after the run's own lock is taken and before
/// the other folders are looked at (a test checks the order there).
pub(super) fn hold_checked(
    dir: &Path,
    project: &Path,
    alternates: &[PathBuf],
    between: impl FnOnce(),
) -> Result<Hold, String> {
    let canonical = canonical(project)?;
    files::prepare_dir(dir)?;
    files::prepare_dir(&dir.join(REGISTRY_DIR))?;
    // The lock first: with it no other run holds the project, so an entry of a
    // headless run found here is a dead run's and is replaced.
    let lock_path = registry::lock_path(dir, &canonical);
    let entry_file = registry::entry_path(dir, &canonical);
    let lock = match registry::acquire_lock(&lock_path) {
        Ok(lock) => lock,
        // An app has the project open, whether or not it listens: it holds the
        // lock too.
        Err(why) => {
            let app = registry::read_entry(&entry_file)
                .filter(|entry| registry::is_known(entry) && entry.kind == Kind::Gui);
            return Err(match app {
                Some(entry) => format!(
                    "{} is also open in process {}, which keeps its entry",
                    canonical.display(),
                    entry.pid
                ),
                None => why,
            });
        }
    };
    between();
    // A lock held in another runtime directory of this user (an app started
    // with another environment) is as good as one here. Looked at only now,
    // with this run's own lock taken: a window that locks its own folder
    // meanwhile sees this lock, or is seen here, so both can refuse but never
    // both pass. The lock goes with `lock` on a refusal.
    for other in alternates {
        if files::check_dir(other).is_ok()
            && registry::lock_is_held(&registry::lock_path(other, &canonical))
        {
            return Err(format!(
                "{} is open in a Signex, or held by a signex-cli run, that keeps its runtime \
                 folder in {}",
                canonical.display(),
                other.display()
            ));
        }
    }
    // Holding the lock means no window has the project open, so whatever entry
    // is here is a dead one's, unless a newer Signex wrote it.
    if let Some(existing) = registry::read_entry(&entry_file)
        && !registry::is_known(&existing)
    {
        return Err(format!(
            "{} is in a newer format; not replacing it",
            entry_file.display()
        ));
    }
    let owner = Owner {
        pid: std::process::id(),
        boot_id: random_boot_id().ok_or("the system has no randomness")?,
        endpoint: String::new(),
        protocol: None,
    };
    let entry = Entry {
        format: registry::FORMAT,
        kind: Kind::Headless,
        project: canonical.to_string_lossy().into_owned(),
        pid: owner.pid,
        socket: String::new(),
        boot_id: owner.boot_id.clone(),
        protocol: None,
    };
    let text = serde_json::to_string_pretty(&entry).map_err(|error| error.to_string())?;
    files::write_private(&entry_file, text.as_bytes())?;
    Ok(Hold {
        dir: dir.to_path_buf(),
        owner,
        _lock: lock,
    })
}

impl Drop for Hold {
    /// Removes the entry. The lock file stays: deleting a locked file lets a
    /// second run lock the unlinked one (see `registry::acquire_lock`).
    fn drop(&mut self) {
        if let Err(why) = registry::remove_all(&self.dir, &self.owner) {
            tracing::warn!("could not remove the project hold: {why}");
        }
    }
}

#[cfg(all(test, unix))]
mod tests;
