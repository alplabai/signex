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

/// [`save_profile_set_at`], but only over a file that still holds `base`
/// (#3033): re-read just before the write, so an edit another writer made
/// since `base` was read is refused with [`ProfileLoadError::ChangedOnDisk`]
/// rather than lost. The read, the check, the write and the rename all run
/// under [`lock_profile_file`], so no other checked write lands in between.
/// Blocking: call it from a task, or a headless command.
pub fn save_profile_set_over_at(
    path: &Path,
    base: &ShortcutProfileSet,
    set: &ShortcutProfileSet,
) -> Result<(), ProfileLoadError> {
    let _lock = lock_profile_file(path)?;
    if !file_holds(path, base)? {
        return Err(ProfileLoadError::ChangedOnDisk);
    }
    #[cfg(test)]
    crate::keymap::write_hooks::run(&crate::keymap::write_hooks::AFTER_CHECK);
    save_profile_set_at(path, set)
}

/// An exclusive lock on the sidecar `<file>.lock` beside the shortcuts file,
/// held until the returned handle drops; the OS releases it then, even after
/// a crash, so the empty sidecar left behind blocks no later writer. Waits
/// while another writer holds it. A failure is an error for the caller to
/// report, never a panic.
fn lock_profile_file(path: &Path) -> Result<std::fs::File, ProfileLoadError> {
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
        std::fs::create_dir_all(parent).map_err(ProfileLoadError::Io)?;
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&sidecar)
        .map_err(ProfileLoadError::Io)?;
    file.lock().map_err(ProfileLoadError::Io)?;
    Ok(file)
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
/// `create_dir_all` here.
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
