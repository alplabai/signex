//! Where Delete puts a file (#2652): the platform's Recycle Bin or Trash,
//! never a permanent removal. A volume with no bin, or a move that fails,
//! refuses the delete and leaves the file where it was; there is no
//! "delete permanently" fallback (Caner, 2026-11-29).
//!
//! The GUI moves through the native adapter (the `trash` crate, named only in
//! `native.rs`). Test builds default to [`FakeBin`], so no test touches the
//! real bin.

use std::path::Path;
#[cfg(any(test, feature = "__internal_tests"))]
use std::path::PathBuf;
#[cfg(any(test, feature = "__internal_tests"))]
use std::sync::{Arc, Mutex};

use signex_i18n::{MessageId, ids};

/// Why a move to the bin did not happen. Nothing was moved or removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BinRefusal {
    /// The file's volume has no bin (a network share on Windows).
    NoBin,
    /// The move failed; the platform's reason, in English.
    Failed(String),
}

impl std::fmt::Display for BinRefusal {
    /// English for the logs and a stale-project line; the notice words
    /// [`Self::NoBin`] from the catalog.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoBin => f.write_str("its folder has no recycle bin"),
            Self::Failed(reason) => f.write_str(reason),
        }
    }
}

/// Where a deleted file or folder goes.
#[derive(Debug, Clone)]
pub enum RecycleBin {
    /// The platform's Recycle Bin (Windows) or Trash (macOS, Linux).
    Native,
    /// A stand-in for tests: the real bin is never touched.
    #[cfg(any(test, feature = "__internal_tests"))]
    Fake(FakeBin),
}

/// The platform's bin.
#[cfg(not(any(test, feature = "__internal_tests")))]
impl Default for RecycleBin {
    fn default() -> Self {
        Self::Native
    }
}

/// A test build's default is a [`FakeBin`], so that a test deleting a file
/// never fills the real bin.
#[cfg(any(test, feature = "__internal_tests"))]
impl Default for RecycleBin {
    fn default() -> Self {
        Self::Fake(FakeBin::default())
    }
}

impl RecycleBin {
    /// Move `path` (a file, or a folder whole) to the bin. Blocking.
    pub fn move_to_bin(&self, path: &Path) -> Result<(), BinRefusal> {
        match self {
            Self::Native => super::native::move_to_trash(path),
            #[cfg(any(test, feature = "__internal_tests"))]
            Self::Fake(fake) => fake.move_to_bin(path),
        }
    }
}

/// The bin's name on the platform `os` names (`std::env::consts::OS`):
/// "Recycle Bin" on Windows, "Trash" everywhere else.
pub fn bin_name_for(os: &str) -> MessageId {
    if os == "windows" {
        ids::DIALOG_RECYCLE_BIN_WINDOWS
    } else {
        ids::DIALOG_RECYCLE_BIN_OTHER
    }
}

/// The bin's name on the platform this build runs on.
pub fn bin_name() -> MessageId {
    bin_name_for(std::env::consts::OS)
}

/// A test bin. Every path moved is recorded in `moved`; with `store` set the
/// item is moved into that folder (under a numbered sub-folder, so two items
/// with one name do not collide), else it is removed. With `refuse` set every
/// move fails with it and nothing is touched; with `deny_on_refuse` set too,
/// that folder refuses new files from the refusal until the bin is dropped.
#[cfg(any(test, feature = "__internal_tests"))]
#[derive(Debug, Clone, Default)]
pub struct FakeBin {
    pub moved: Arc<Mutex<Vec<PathBuf>>>,
    pub store: Option<PathBuf>,
    pub refuse: Option<BinRefusal>,
    #[cfg(test)]
    pub deny_on_refuse: Option<PathBuf>,
    #[cfg(test)]
    denied: Arc<Mutex<Vec<crate::test_support::DenyNewFiles>>>,
}

#[cfg(any(test, feature = "__internal_tests"))]
impl FakeBin {
    /// A bin that keeps what it is given under `store`.
    pub fn storing(store: &Path) -> Self {
        Self {
            store: Some(store.to_path_buf()),
            ..Self::default()
        }
    }

    /// A bin that refuses every move with `refusal`.
    pub fn refusing(refusal: BinRefusal) -> Self {
        Self {
            refuse: Some(refusal),
            ..Self::default()
        }
    }

    /// A bin that refuses every move with `refusal` and, from the first
    /// refusal until the bin is dropped, makes `dir` refuse new files.
    #[cfg(test)]
    pub fn refusing_and_denying_new_files(refusal: BinRefusal, dir: &Path) -> Self {
        Self {
            deny_on_refuse: Some(dir.to_path_buf()),
            ..Self::refusing(refusal)
        }
    }

    #[cfg(test)]
    fn deny_new_files_on_refuse(&self) {
        if let Some(dir) = &self.deny_on_refuse {
            self.denied
                .lock()
                .expect("the test bin's deny lock")
                .push(crate::test_support::DenyNewFiles::on(dir));
        }
    }

    /// The paths moved so far, in order.
    pub fn moved(&self) -> Vec<PathBuf> {
        self.moved.lock().map(|m| m.clone()).unwrap_or_default()
    }

    /// Where `path`, moved `n`th (from 0), landed in `store`.
    pub fn stored_at(&self, n: usize, path: &Path) -> Option<PathBuf> {
        let name = path.file_name()?;
        Some(self.store.as_ref()?.join(n.to_string()).join(name))
    }

    fn move_to_bin(&self, path: &Path) -> Result<(), BinRefusal> {
        if let Some(refusal) = &self.refuse {
            #[cfg(test)]
            self.deny_new_files_on_refuse();
            return Err(refusal.clone());
        }
        let failed = |e: std::io::Error| BinRefusal::Failed(e.to_string());
        let mut moved = self
            .moved
            .lock()
            .map_err(|_| BinRefusal::Failed("the test bin's lock is poisoned".into()))?;
        match &self.store {
            Some(store) => {
                let slot = store.join(moved.len().to_string());
                std::fs::create_dir_all(&slot).map_err(failed)?;
                let name = path
                    .file_name()
                    .ok_or_else(|| BinRefusal::Failed("no file name".into()))?;
                std::fs::rename(path, slot.join(name)).map_err(failed)?;
            }
            None if path.is_dir() => std::fs::remove_dir_all(path).map_err(failed)?,
            None => std::fs::remove_file(path).map_err(failed)?,
        }
        moved.push(path.to_path_buf());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2652: the confirm and Messages name the bin as the platform does.
    #[test]
    fn the_bin_is_the_recycle_bin_on_windows_and_the_trash_elsewhere() {
        let en = signex_i18n::I18n::en_us_ref();
        let name = |os| en.message_plain(bin_name_for(os), &[]);
        assert_eq!(name("windows"), "Recycle Bin");
        assert_eq!(name("macos"), "Trash");
        assert_eq!(name("linux"), "Trash");
        assert_eq!(name("freebsd"), "Trash");
        assert_eq!(bin_name(), bin_name_for(std::env::consts::OS));
    }

    #[test]
    fn a_refusing_fake_bin_leaves_the_file() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let file = tmp.path().join("a.snxsch");
        std::fs::write(&file, b"x").expect("write");
        let bin = RecycleBin::Fake(FakeBin::refusing(BinRefusal::NoBin));
        assert_eq!(bin.move_to_bin(&file), Err(BinRefusal::NoBin));
        assert!(file.exists());
    }

    #[test]
    fn a_storing_fake_bin_keeps_what_it_is_given() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let file = tmp.path().join("a.snxsch");
        std::fs::write(&file, b"x").expect("write");
        let fake = FakeBin::storing(&tmp.path().join("bin"));
        RecycleBin::Fake(fake.clone())
            .move_to_bin(&file)
            .expect("moved");
        assert!(!file.exists());
        let landed = fake.stored_at(0, &file).expect("stored");
        assert_eq!(std::fs::read(landed).expect("read"), b"x");
        assert_eq!(fake.moved(), [file]);
    }
}
