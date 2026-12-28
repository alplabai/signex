//! The picture files of a local library's symbols (#4367): written beside
//! the `.snxlib` by `picture_asset` and committed like any library file, so
//! a clone holds every picture its symbols name.

use super::*;
use crate::picture_asset::{PictureFile, read_picture_asset, write_picture_asset};

impl LocalGitAdapter {
    /// [`LibraryAdapter::store_pictures`]: refuse the whole store when a
    /// path holds another picture, then write the rest under the write lock
    /// and commit what is new or not yet in HEAD.
    pub(super) fn store_picture_files(
        &self,
        pictures: &[PictureFile],
        message: &str,
    ) -> Result<CommitOutcome, LibraryError> {
        if pictures.is_empty() {
            return Ok(CommitOutcome::NothingToCommit);
        }
        if !self.root_dir.is_dir() {
            return Err(LibraryError::NotFound(format!(
                "library folder {}",
                self.root_dir.display()
            )));
        }
        let _write_lock = self.lock_for_write()?;
        for (file, bytes) in pictures {
            match read_picture_asset(&self.root_dir, file) {
                Ok(there) if there[..] != bytes[..] => {
                    return Err(LibraryError::Conflict(format!(
                        "{file} holds another picture"
                    )));
                }
                Ok(_) | Err(LibraryError::NotFound(_)) => {}
                Err(error) => return Err(error),
            }
        }
        let mut paths: Vec<String> = Vec::new();
        for (file, bytes) in pictures {
            write_picture_asset(&self.root_dir, file, bytes)?;
            if !paths.contains(file) {
                paths.push(file.clone());
            }
        }
        let fallback = format!("store {} symbol picture(s)", paths.len());
        let Some((first, rest)) = paths.split_first() else {
            return Ok(CommitOutcome::NothingToCommit);
        };
        Ok(self.commit_change_with(None, first, rest, message, &fallback))
    }
}
