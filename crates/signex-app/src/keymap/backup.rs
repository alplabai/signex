//! Backing up, restoring and discarding the user's shortcuts file.
//!
//! Backups live beside the file as `<name>.bak`, `<name>.bak.2`, … and are
//! never overwritten: a new backup (or a restore's moved-aside file) takes
//! the first free slot.

use super::{ProfileLoadError, ShortcutProfileSet, config_path, save_profile_set_at};
use std::path::{Path, PathBuf};

/// Copy the existing shortcuts file aside before a save that would
/// otherwise overwrite profiles this process failed to load (#595).
///
/// Three outcomes, all load-bearing:
///
/// * `path` does not exist — `Ok(None)`, there is nothing to preserve.
/// * otherwise — copy `path` to the first free sibling name (`.bak`,
///   `.bak.2`, …), claimed with `create_new` so a slot created since a
///   probe cannot be overwritten, and return
///   `Ok(Some(bak_path))`. An existing backup is never overwritten, and
///   it no longer suppresses a new one either (#1378): the old
///   "any `.bak` means skip" rule lost the current file whenever an
///   older backup was lying around.
///
/// The source is probed with `symlink_metadata`, so a stat error other
/// than `NotFound` is an `Err` rather than "absent" (`Path::exists()`
/// answers `false` for a name it merely cannot stat).
///
/// An `Err` means the copy could not be made, and the caller must then
/// refuse to save: overwriting after a failed backup is the data loss
/// this function exists to prevent, not a fallback.
pub fn back_up_profile_file_at(path: &Path) -> Result<Option<PathBuf>, ProfileLoadError> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(ProfileLoadError::Io(error)),
    }
    let bak = copy_to_free_slot(path).map_err(ProfileLoadError::Io)?;
    stamp_written_now(&bak);
    Ok(Some(bak))
}

/// Copy `path` into the first slot nobody holds. `create_new` makes the
/// claim atomic: a slot that appears between two tries is skipped, never
/// overwritten.
fn copy_to_free_slot(path: &Path) -> Result<PathBuf, std::io::Error> {
    use crate::ignore::IgnoreResult;
    let mut source = std::fs::File::open(path)?;
    for slot in 1..=MAX_ASIDE_SLOTS {
        let candidate = slot_path(path, slot).ok_or_else(|| {
            std::io::Error::other(format!(
                "shortcuts file has no file name to back up: {}",
                path.display()
            ))
        })?;
        let mut target = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(target) => target,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        // On disk before the caller replaces the live file.
        let copied = std::io::copy(&mut source, &mut target).and_then(|_| target.sync_all());
        if let Err(error) = copied {
            // The half-written file is ours alone: this call created it.
            drop(target);
            std::fs::remove_file(&candidate).ignore("removing our own partial backup");
            return Err(error);
        }
        sync_parent_dir(&candidate);
        return Ok(candidate);
    }
    Err(std::io::Error::other(format!(
        "all {MAX_ASIDE_SLOTS} .bak slots are taken beside {}",
        path.display()
    )))
}

/// Fsync the folder holding `file`, so its new name survives a crash too.
/// Unix only: Windows cannot open a folder handle this way. Best-effort: the
/// data is already on disk, so a failure here is logged, not returned.
fn sync_parent_dir(file: &Path) {
    #[cfg(unix)]
    {
        let dir = match file.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir,
            _ => Path::new("."),
        };
        if let Err(error) = std::fs::File::open(dir).and_then(|dir| dir.sync_all()) {
            tracing::warn!(
                target: "signex::keymap",
                "could not sync the folder of the shortcuts backup {} ({error})",
                file.display()
            );
        }
    }
    // `file` is read only by the unix branch.
    #[cfg(not(unix))]
    // ast-grep-ignore: no-binding-silencer
    let _ = file;
}

/// Windows `fs::copy` keeps the source's mtime, which would rank a backup
/// by when its source was last edited. [`newest_backup_at`] ranks by write
/// time, so stamp the copy now. Failure only affects the ordering, so it is
/// logged rather than failing a backup that did land.
fn stamp_written_now(backup: &Path) {
    let stamped = std::fs::OpenOptions::new()
        .write(true)
        .open(backup)
        .and_then(|file| file.set_modified(std::time::SystemTime::now()));
    if let Err(error) = stamped {
        tracing::warn!(
            target: "signex::keymap",
            "could not stamp the shortcuts backup {} with its write time ({error})",
            backup.display()
        );
    }
}

/// [`back_up_profile_file_at`] against the resolved user config path,
/// mirroring the [`save_profile_set`] / [`save_profile_set_at`] pair.
pub fn back_up_profile_file() -> Result<Option<PathBuf>, ProfileLoadError> {
    let Some(path) = config_path() else {
        return Err(ProfileLoadError::NoConfigDir);
    };
    back_up_profile_file_at(&path)
}

/// The newest backup beside the resolved shortcuts file — what the UI
/// offers to Restore from or Discard, and the one the last backup's status
/// line named (#1378). `None` when there is no config directory or no
/// backup; a stat failure is logged and also reads as `None`, because this
/// only decides whether to *show* two controls (the destructive paths work
/// from the path they are handed and go through `symlink_metadata`).
pub fn existing_backup_profiles_path() -> Option<PathBuf> {
    let path = config_path()?;
    match newest_backup_at(&path) {
        Ok(newest) => newest,
        Err(error) => {
            tracing::warn!(
                target: "signex::keymap",
                "cannot look for a shortcuts backup ({error}); looked beside {}",
                path.display()
            );
            None
        }
    }
}

/// Sibling name for backup `slot` of `path`: slot 1 is `<name>.bak`, then
/// `<name>.bak.2`, `.bak.3`, … Appended to the WHOLE file name through
/// [`std::ffi::OsString`], so the `.toml` extension survives and a
/// non-UTF-8 directory name is not mangled.
fn slot_path(path: &Path, slot: u32) -> Option<PathBuf> {
    let mut name = path.file_name()?.to_os_string();
    name.push(".bak");
    if slot > 1 {
        name.push(format!(".{slot}"));
    }
    Some(path.with_file_name(name))
}

/// The most recently written backup beside `path`, by modification time
/// with the slot number breaking a tie.
///
/// "Highest slot" would be wrong once a slot has been deleted outside the
/// app: new backups take the first free slot, so a refilled gap can hold
/// the newest file. One `read_dir` of the parent finds every `<name>.bak`
/// and `<name>.bak.N` at once (no per-slot probing). A missing parent
/// directory is "no backup"; any other `read_dir` error is an `Err`, while
/// one entry that cannot be read is skipped.
fn newest_backup_at(path: &Path) -> Result<Option<PathBuf>, std::io::Error> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Ok(None);
    };
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let base = name.to_string_lossy();
    // Only backup-named entries are stat'ed.
    let backups = entries.filter_map(|entry| {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => return Some(Err(error)),
        };
        let slot = backup_slot_of(&base, &entry.file_name().to_string_lossy())?;
        Some(entry.metadata().map(|meta| BackupEntry {
            modified: meta.modified().unwrap_or(std::time::UNIX_EPOCH),
            slot,
            path: entry.path(),
        }))
    });
    Ok(newest_of(backups))
}

/// One backup found beside the shortcuts file.
struct BackupEntry {
    modified: std::time::SystemTime,
    slot: u32,
    path: PathBuf,
}

/// The newest of `backups`, by modification time with the slot number
/// breaking a tie. An entry that cannot be read (removed between the
/// listing and its stat) is skipped, so it never hides the others.
fn newest_of(
    backups: impl Iterator<Item = Result<BackupEntry, std::io::Error>>,
) -> Option<PathBuf> {
    let mut newest: Option<((std::time::SystemTime, u32), PathBuf)> = None;
    for backup in backups {
        let backup = match backup {
            Ok(backup) => backup,
            Err(error) => {
                tracing::warn!(
                    target: "signex::keymap",
                    "skipped a shortcuts backup entry that could not be read ({error})"
                );
                continue;
            }
        };
        let key = (backup.modified, backup.slot);
        if newest.as_ref().is_none_or(|(best, _)| key > *best) {
            newest = Some((key, backup.path));
        }
    }
    newest.map(|(_, path)| path)
}

/// The slot number `file_name` names as a backup of `base`: `<base>.bak` is
/// slot 1, `<base>.bak.N` is slot N for N in 2..=[`MAX_ASIDE_SLOTS`].
fn backup_slot_of(base: &str, file_name: &str) -> Option<u32> {
    let rest = file_name.strip_prefix(base)?.strip_prefix(".bak")?;
    if rest.is_empty() {
        return Some(1);
    }
    let slot = rest.strip_prefix('.')?.parse::<u32>().ok()?;
    (2..=MAX_ASIDE_SLOTS).contains(&slot).then_some(slot)
}

/// How many aside slots to try before giving up, matching
/// `fonts::prefs_file`'s ladder. A user who has restored a hundred times
/// has a problem no rename will fix.
const MAX_ASIDE_SLOTS: u32 = 100;

/// First free sibling name to move the live shortcuts file aside to
/// before a restore overwrites it.
///
/// Slot 1 is the plain `.bak`; the ladder numbers from `.bak.2`, so this
/// covers exactly [`MAX_ASIDE_SLOTS`] names and the exhaustion message
/// below stays true. A slot counts as free only when
/// `symlink_metadata` answers `NotFound`; any other error aborts
/// carrying that errno rather than laddering past it, because
/// `Path::exists()` answers `false` for a name it merely cannot stat and
/// `std::fs::rename` silently replaces its destination — the file that
/// vanished would be the user's earlier backup.
fn free_aside_path(path: &Path) -> Result<PathBuf, std::io::Error> {
    for slot in 1..=MAX_ASIDE_SLOTS {
        let Some(candidate) = slot_path(path, slot) else {
            return Err(std::io::Error::other(format!(
                "shortcuts file has no file name to back up: {}",
                path.display()
            )));
        };
        match std::fs::symlink_metadata(&candidate) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(candidate),
            Err(error) => return Err(error),
            Ok(_) => {}
        }
    }
    Err(std::io::Error::other(format!(
        "all {MAX_ASIDE_SLOTS} .bak slots are taken beside {}",
        path.display()
    )))
}

/// Move the live shortcuts file aside to a free slot, then write `set`
/// in its place. Returns where the previous file went, or `Ok(None)`
/// when there was no live file to preserve.
///
/// The move is what makes a restore safe to offer at any time. The
/// `.bak` is never cleaned up, so it outlives the failure that produced
/// it: months later the user may have built a whole new set of profiles
/// and still have that ancient backup sitting there. Writing straight
/// over the live file would throw the new work away — the same shape as
/// the `prefs.json` clobber in #594.
pub fn restore_profiles_at(
    path: &Path,
    set: &ShortcutProfileSet,
) -> Result<Option<PathBuf>, ProfileLoadError> {
    restore_profiles_with(path, set, save_profile_set_at)
}

/// [`restore_profiles_at`] with the write of `set` passed in.
fn restore_profiles_with(
    path: &Path,
    set: &ShortcutProfileSet,
    write: impl FnOnce(&Path, &ShortcutProfileSet) -> Result<(), ProfileLoadError>,
) -> Result<Option<PathBuf>, ProfileLoadError> {
    let aside = match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(ProfileLoadError::Io(error)),
        Ok(_) => {
            let target = free_aside_path(path).map_err(ProfileLoadError::Io)?;
            std::fs::rename(path, &target).map_err(ProfileLoadError::Io)?;
            Some(target)
        }
    };
    let Err(error) = write(path, set) else {
        return Ok(aside);
    };
    // Put the live file back, or the next launch loads only the built-ins.
    let Some(aside) = aside else {
        return Err(error);
    };
    match std::fs::rename(&aside, path) {
        Ok(()) => Err(error),
        Err(back) => Err(ProfileLoadError::Io(std::io::Error::other(format!(
            "{error}; moving the shortcuts file back from {} also failed: {back}",
            aside.display()
        )))),
    }
}

/// Delete a profile backup. Only ever called from an explicit user
/// action — a successful save must never remove it, because that is
/// exactly the moment the user is most likely to want the old profiles
/// back. `Ok(false)` when there was nothing to delete.
pub fn discard_profile_backup_at(bak: &Path) -> Result<bool, ProfileLoadError> {
    match std::fs::remove_file(bak) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(ProfileLoadError::Io(error)),
    }
}

#[cfg(test)]
mod tests;
