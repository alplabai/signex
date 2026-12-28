//! The picture files of a local library's symbols (#4367): read and written
//! beside the `.snxlib` by `picture_asset` through the adapter's file ports,
//! and committed like any library file, so a clone holds every picture its
//! symbols name.

use super::*;
use crate::picture_asset::{PictureFile, read_folder_picture, write_folder_pictures};

impl LocalGitAdapter {
    /// [`LibraryAdapter::read_picture`] of this library's folder.
    pub(super) fn read_picture_file(&self, file: &str) -> Result<Vec<u8>, LibraryError> {
        read_folder_picture(&self.root_dir, file)
    }

    /// [`LibraryAdapter::store_pictures`]: under the write lock, refuse the
    /// whole store when a path holds another picture, then write the rest
    /// and commit every picture's path: one already there but not yet
    /// committed is recorded too.
    pub(super) fn store_picture_files(
        &self,
        pictures: &[PictureFile],
        message: &str,
    ) -> Result<CommitOutcome, LibraryError> {
        if pictures.is_empty() {
            return Ok(CommitOutcome::NothingToCommit);
        }
        let _write_lock = self.lock_for_write()?;
        write_folder_pictures(&self.root_dir, pictures)?;
        let mut paths: Vec<String> = Vec::new();
        for (file, _) in pictures {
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
