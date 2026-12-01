//! Reading and writing the user's shortcut file, backups and import/export.

use super::schema::{TomlShortcutConfig, TomlShortcutProfile};
use super::{ProfileLoadError, ShortcutProfile, ShortcutProfileKind, ShortcutProfileSet};
use std::path::{Path, PathBuf};

const USER_SHORTCUTS_FILE_NAME: &str = "keyboard_shortcuts.toml";

pub fn config_path() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(root) = crate::config_root::isolated::current() {
        return Some(root.join(USER_SHORTCUTS_FILE_NAME));
    }
    crate::config_root::config_root().map(|root| root.join(USER_SHORTCUTS_FILE_NAME))
}

/// The user's own shortcuts file, past a headless run's override: only for
/// the `signex-cli` keymap commands (see
/// [`crate::config_root::user_config_root`]).
pub fn user_config_path() -> Option<PathBuf> {
    crate::config_root::user_config_root().map(|root| root.join(USER_SHORTCUTS_FILE_NAME))
}

pub fn config_path_for_dir(base: &Path) -> PathBuf {
    crate::config_root::config_root_for_dir(base).join(USER_SHORTCUTS_FILE_NAME)
}

pub fn load_profile_set() -> Result<ShortcutProfileSet, ProfileLoadError> {
    let Some(path) = config_path() else {
        return ShortcutProfileSet::built_ins();
    };
    load_profile_set_at(&path)
}

pub fn load_profile_set_at(path: &Path) -> Result<ShortcutProfileSet, ProfileLoadError> {
    let mut set = ShortcutProfileSet::built_ins()?;
    if !path.exists() {
        return Ok(set);
    }

    let source = std::fs::read_to_string(path).map_err(ProfileLoadError::Io)?;
    apply_source(&source, &mut set)?;
    Ok(set)
}

/// The user file's `source` laid over the built-ins in `set`.
fn apply_source(source: &str, set: &mut ShortcutProfileSet) -> Result<(), ProfileLoadError> {
    TomlShortcutConfig::parse(source)?.apply_to(set)
}

/// Whether the file at `path` still holds `base`, the set a writer started
/// from: its bytes are what `base` exports to (this process wrote it), or it
/// loads back as `base` (this process read it). A file that does not load
/// any more does not hold it.
fn file_holds(path: &Path, base: &ShortcutProfileSet) -> Result<bool, ProfileLoadError> {
    let source = match std::fs::read_to_string(path) {
        Ok(source) => source,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ShortcutProfileSet::built_ins()? == *base);
        }
        Err(error) => return Err(ProfileLoadError::Io(error)),
    };
    if source == export_custom_profiles(base)? {
        return Ok(true);
    }
    let mut on_disk = ShortcutProfileSet::built_ins()?;
    Ok(apply_source(&source, &mut on_disk).is_ok() && on_disk == *base)
}

/// How long a [`LockWait::Blocking`] writer polls for the lock.
pub const LOCK_DEADLINE: std::time::Duration = std::time::Duration::from_secs(5);

/// The pause between two tries of a held lock.
const LOCK_POLL: std::time::Duration = std::time::Duration::from_millis(25);

/// How a writer takes the shortcuts file's lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockWait {
    /// Wait while another writer holds it, up to [`LOCK_DEADLINE`]: a task or
    /// a headless run. Past the deadline the write is refused with
    /// [`ProfileLoadError::LockTimeout`].
    Blocking,
    /// Refuse with [`ProfileLoadError::WriteBusy`] when it is held: a write
    /// left on the UI thread, which must not wait on another program.
    TryOnce,
}

/// [`save_profile_set_over_at_with`], waiting for the lock. Blocking: call
/// it from a task, or a headless command.
pub fn save_profile_set_over_at(
    path: &Path,
    base: &ShortcutProfileSet,
    set: &ShortcutProfileSet,
) -> Result<(), ProfileLoadError> {
    save_profile_set_over_at_with(path, base, set, LockWait::Blocking)
}

/// [`save_profile_set_at`], but only over a file that still holds `base`
/// (#3033): re-read just before the write, so an edit another writer made
/// since `base` was read is refused with [`ProfileLoadError::ChangedOnDisk`]
/// rather than lost. The read, the check, the write and the rename all run
/// under [`with_profile_file_locked`], so no other locked write lands in
/// between.
pub fn save_profile_set_over_at_with(
    path: &Path,
    base: &ShortcutProfileSet,
    set: &ShortcutProfileSet,
    wait: LockWait,
) -> Result<(), ProfileLoadError> {
    with_profile_file_locked(path, wait, || {
        if !file_holds(path, base)? {
            return Err(ProfileLoadError::ChangedOnDisk);
        }
        #[cfg(test)]
        crate::keymap::write_hooks::run(&crate::keymap::write_hooks::AFTER_CHECK);
        save_profile_set_at(path, set)
    })?
}

/// Run `body`, which writes the shortcuts file at `path`, under the file's
/// lock: every writer of the file goes through here (the checked write, the
/// copy-aside write of a file that failed to load, the Command-key move and
/// the restore from backup), so none lands inside another's read and rename.
/// `body` must not take the lock again: it is held through another handle.
/// `Err` is the lock's own failure; nothing was written then.
pub fn with_profile_file_locked<T>(
    path: &Path,
    wait: LockWait,
    body: impl FnOnce() -> T,
) -> Result<T, ProfileLoadError> {
    let _lock = lock_profile_file(path, wait)?;
    Ok(body())
}

/// An exclusive lock on the sidecar `<file>.lock` beside the shortcuts file,
/// held until the returned handle drops; the OS releases it then, even after
/// a crash, so the empty sidecar left behind blocks no later writer. A
/// failure is an error for the caller to report, never a panic. On a file
/// system without file locks the write goes ahead unlocked (`None`), with a
/// warning, so saving keeps working there.
fn lock_profile_file(
    path: &Path,
    wait: LockWait,
) -> Result<Option<std::fs::File>, ProfileLoadError> {
    lock_profile_file_within(path, wait, LOCK_DEADLINE)
}

/// [`lock_profile_file`] with the wait of a [`LockWait::Blocking`] writer
/// bounded by `deadline`.
pub(crate) fn lock_profile_file_within(
    path: &Path,
    wait: LockWait,
    deadline: std::time::Duration,
) -> Result<Option<std::fs::File>, ProfileLoadError> {
    let mut name = path
        .file_name()
        .ok_or_else(|| {
            ProfileLoadError::Io(std::io::Error::other(format!(
                "the shortcuts file has no file name to lock: {}",
                path.display()
            )))
        })?
        .to_os_string();
    name.push(".lock");
    let sidecar = path.with_file_name(name);
    if let Some(parent) = sidecar.parent() {
        std::fs::create_dir_all(parent).map_err(|source| lock_file_failed(&sidecar, source))?;
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&sidecar)
        .map_err(|source| lock_file_failed(&sidecar, source))?;
    let started = std::time::Instant::now();
    let locked = loop {
        match try_lock_once(&file) {
            Ok(()) => break Ok(()),
            Err(std::fs::TryLockError::WouldBlock) => match wait {
                LockWait::TryOnce => return Err(ProfileLoadError::WriteBusy),
                LockWait::Blocking if started.elapsed() >= deadline => {
                    return Err(ProfileLoadError::LockTimeout { sidecar, deadline });
                }
                LockWait::Blocking => std::thread::sleep(LOCK_POLL),
            },
            Err(std::fs::TryLockError::Error(error)) => break Err(error),
        }
    };
    match locked {
        Ok(()) => Ok(Some(file)),
        Err(error) if error.kind() == std::io::ErrorKind::Unsupported => {
            unlocked_fallback(&sidecar)
        }
        Err(error) => Err(lock_file_failed(&sidecar, error)),
    }
}

/// A failure to open or lock the sidecar, naming it.
fn lock_file_failed(sidecar: &Path, source: std::io::Error) -> ProfileLoadError {
    ProfileLoadError::LockFile {
        sidecar: sidecar.to_path_buf(),
        source,
    }
}

/// One try of the lock; a test can answer it with an injected error kind
/// (`ErrorKind::Unsupported` is a file system without file locks).
fn try_lock_once(file: &std::fs::File) -> Result<(), std::fs::TryLockError> {
    #[cfg(test)]
    if let Some(kind) = crate::keymap::write_hooks::lock_error() {
        return Err(std::fs::TryLockError::Error(std::io::Error::from(kind)));
    }
    file.try_lock()
}

/// No file locks on this file system: the write goes ahead with the content
/// check alone, and says so in the log.
fn unlocked_fallback(sidecar: &Path) -> Result<Option<std::fs::File>, ProfileLoadError> {
    tracing::warn!(
        target: "signex::keymap",
        "file locks are not supported for {}; writing the shortcuts unlocked",
        sidecar.display()
    );
    Ok(None)
}

pub fn save_profile_set(set: &ShortcutProfileSet) -> Result<(), ProfileLoadError> {
    let Some(path) = config_path() else {
        return Err(ProfileLoadError::NoConfigDir);
    };
    save_profile_set_at(&path, set)
}

/// Crash-safe: [`signex_types::atomic_io::atomic_write`] writes to a temp
/// sibling, fsyncs it and renames over the destination, so a crash mid-save
/// leaves the user's previously saved keymap profiles intact rather than a
/// truncated file. It also creates the parent directory, so no separate
/// `create_dir_all` here. Never takes the lock: the locked writers call it
/// while they hold it through another handle.
pub fn save_profile_set_at(path: &Path, set: &ShortcutProfileSet) -> Result<(), ProfileLoadError> {
    let source = export_custom_profiles(set)?;
    signex_types::atomic_io::atomic_write(path, source.as_bytes()).map_err(ProfileLoadError::Io)
}

/// What a restore recovered out of a backup, and what it could not.
pub struct RestoredProfiles {
    /// The profile set the backup describes, built-ins included.
    pub set: ShortcutProfileSet,
    /// `Some(id)` when the backup's `active_profile` named a profile
    /// that is not in it. The custom profiles are all present and this
    /// is the one thing that could not be honoured, so the set comes
    /// back with the built-in default active rather than failing the
    /// whole restore over a dangling pointer. That is the single most
    /// likely reason the file failed to load in the first place.
    pub active_profile_reset: Option<String>,
}

/// Read the profiles out of a backup file, through the normal loader.
///
/// Deliberately NOT "copy the `.bak` back over the live file". The
/// backup holds the file that failed to load; putting it back would
/// reproduce the same failure on the next launch. Parsing it instead
/// means an unrepairable backup fails here, cleanly, with both files
/// untouched — and a backup whose only fault was a dangling
/// `active_profile` is recovered in full.
pub fn read_backup_profiles_at(bak: &Path) -> Result<RestoredProfiles, ProfileLoadError> {
    let source = std::fs::read_to_string(bak).map_err(ProfileLoadError::Io)?;
    let mut set = ShortcutProfileSet::built_ins()?;
    let active_profile_reset = TomlShortcutConfig::parse(&source)?.apply_to_recovering(&mut set)?;
    Ok(RestoredProfiles {
        set,
        active_profile_reset,
    })
}

pub fn import_custom_profile(source: &str) -> Result<ShortcutProfile, ProfileLoadError> {
    let profile = TomlShortcutProfile::parse(source)?.into_profile()?;
    if profile.kind != ShortcutProfileKind::Custom {
        return Err(ProfileLoadError::BuiltInMutation(profile.id));
    }
    Ok(profile)
}

pub fn export_custom_profile(profile: &ShortcutProfile) -> Result<String, ProfileLoadError> {
    if profile.kind != ShortcutProfileKind::Custom {
        return Err(ProfileLoadError::BuiltInMutation(profile.id.clone()));
    }
    let document = TomlShortcutProfile::from_profile(profile)?;
    toml::to_string_pretty(&document).map_err(ProfileLoadError::TomlSerialize)
}

/// Read one custom profile from a profile file (Import…). Blocking: call it
/// from a task, never from `update`.
pub fn read_profile_file(path: &Path) -> Result<ShortcutProfile, ProfileLoadError> {
    let source = std::fs::read_to_string(path).map_err(ProfileLoadError::Io)?;
    import_custom_profile(&source)
}

/// Write one custom profile to a profile file (Export…), crash-safe through
/// [`signex_types::atomic_io::atomic_write`]. Blocking: call it from a task.
pub fn write_profile_file(path: &Path, profile: &ShortcutProfile) -> Result<(), ProfileLoadError> {
    let source = export_custom_profile(profile)?;
    signex_types::atomic_io::atomic_write(path, source.as_bytes()).map_err(ProfileLoadError::Io)
}

pub fn export_custom_profiles(set: &ShortcutProfileSet) -> Result<String, ProfileLoadError> {
    let document = TomlShortcutConfig::from_profile_set(set)?;
    toml::to_string_pretty(&document).map_err(ProfileLoadError::TomlSerialize)
}
