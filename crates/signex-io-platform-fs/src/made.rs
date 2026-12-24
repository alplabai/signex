//! One new folder beneath a held root, and taking back a file or folder a
//! creation made. Each decides on the folder handles held below the root, as
//! [`Root::write`] does.

use std::path::Path;

use crate::ConfineError;
use crate::imp;
use crate::root::{Entry, Parent, Root, require_plain_names};

impl Root {
    /// Make the one folder `folder` in a parent that is there: `true` when
    /// this call made it, `false` when a folder was there already.
    ///
    /// # Errors
    ///
    /// The bound root no longer at its path, a missing parent
    /// (`MissingParentDir`), a place outside the root, a link or a file at
    /// the name, or the platform's IO error.
    pub fn make_folder(&self, folder: &Path) -> Result<bool, ConfineError> {
        require_plain_names(folder)?;
        imp::root_in_place(self)?;
        let parent = self.hold_parent(folder)?;
        imp::make_folder(self, &parent.held, &parent.folder, parent.name)
    }

    /// Remove the regular file at `path` when `is_same` says its bytes are
    /// the ones to take back: `true` when it was removed, `false` when it is
    /// gone already or holds other bytes, which stay.
    ///
    /// # Errors
    ///
    /// The bound root no longer at its path, a missing folder, a place
    /// outside the root, a link or anything but a regular file at the name,
    /// `TooLarge`, or the platform's IO error.
    pub fn remove_file_if(
        &self,
        path: &Path,
        max_bytes: u64,
        is_same: impl FnOnce(&[u8]) -> bool,
    ) -> Result<bool, ConfineError> {
        require_plain_names(path)?;
        imp::root_in_place(self)?;
        let Parent { folder, name, held } = self.hold_parent(path)?;
        match imp::entry(&held, name)? {
            Entry::Nothing => return Ok(false),
            Entry::Link => return Err(ConfineError::Link),
            Entry::Other => return Err(ConfineError::NotAFile),
            Entry::File { .. } => {}
        }
        imp::remove_file_if(self, &held, &folder, name, max_bytes, is_same)
    }

    /// Remove the folder `folder` when it is empty: `true` when it was
    /// removed, `false` when it is gone already or holds something. The root
    /// itself is refused (`Outside`): its parent lies outside it.
    ///
    /// # Errors
    ///
    /// The bound root no longer at its path, a missing parent, a place
    /// outside the root, a link or a file at the name, or the platform's IO
    /// error.
    pub fn remove_empty_folder(&self, folder: &Path) -> Result<bool, ConfineError> {
        require_plain_names(folder)?;
        imp::root_in_place(self)?;
        let parent = self.hold_parent(folder)?;
        match imp::entry(&parent.held, parent.name)? {
            Entry::Nothing => return Ok(false),
            Entry::Link => return Err(ConfineError::Link),
            Entry::File { .. } => return Err(ConfineError::NotAFile),
            Entry::Other => {}
        }
        imp::remove_empty_folder(self, &parent.held, &parent.folder, parent.name)
    }
}
