//! Folders beneath a held root: made one name at a time relative to the
//! folder handle above, and opened as a root of their own.

use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

use crate::ConfineError;
use crate::imp;
use crate::root::{Root, require_plain_names};

impl Root {
    /// Make the folder `folder` and every missing folder above it, inside
    /// the root. The part that exists is resolved (links followed) and must
    /// lie inside; each missing name is then made relative to the held
    /// folder above it and opened without following a link, so a link
    /// swapped in at a name being made is refused. A folder already there is
    /// kept. A parent name (`..`) anywhere in `folder` is refused first, on
    /// the path itself: Windows folds `..` away before the file system is
    /// asked and Unix walks it, so resolving first would answer differently
    /// per platform.
    ///
    /// # Errors
    ///
    /// The bound root no longer at its path, a parent name or a missing part
    /// that is not a plain name (`UnsupportedName`), a place outside the
    /// root, a link or a file at a name, or the platform's IO error.
    pub fn create_folders(&self, folder: &Path) -> Result<(), ConfineError> {
        require_plain_names(folder)?;
        if folder
            .components()
            .any(|part| matches!(part, Component::ParentDir))
        {
            return Err(ConfineError::UnsupportedName);
        }
        imp::root_in_place(self)?;
        let (existing, missing) = self.split_existing(folder)?;
        self.require_inside(&existing)?;
        let mut held = imp::open_folder(self, &existing)?;
        let mut path = existing;
        for name in missing {
            held = imp::create_folder(self, &held, &path, name)?;
            path.push(name);
        }
        Ok(())
    }

    /// Open the folder `folder` inside the root as a root of its own, bound
    /// by its identity as
    /// [`Root::open`] binds one. It is found through the handles held below
    /// this root, never through `folder`'s path alone.
    ///
    /// # Errors
    ///
    /// The bound root no longer at its path, a missing folder
    /// (`MissingParentDir`), a place outside the root, a folder whose file
    /// system keeps no stable identity (`NoStableIdentity`), or the
    /// platform's IO error.
    pub fn sub_root(&self, folder: &Path) -> Result<Root, ConfineError> {
        require_plain_names(folder)?;
        imp::root_in_place(self)?;
        let path = self.resolve_inside(folder, ConfineError::MissingParentDir)?;
        self.require_inside(&path)?;
        let held = imp::open_folder(self, &path)?;
        imp::into_root(held, path)
    }

    /// The deepest part of `folder` that resolves (links followed), found
    /// inside the root with containment decided first (as
    /// [`Root::resolve_inside`] decides it), and the names below it that are
    /// missing, each a plain name.
    fn split_existing<'p>(
        &self,
        folder: &'p Path,
    ) -> Result<(PathBuf, Vec<&'p OsStr>), ConfineError> {
        let (resolved, existing) = self.deepest_inside(folder)?;
        let below = folder
            .strip_prefix(existing)
            .map_err(|_| ConfineError::UnsupportedName)?;
        let missing = below
            .components()
            .map(|part| match part {
                Component::Normal(name) => Ok(name),
                _ => Err(ConfineError::UnsupportedName),
            })
            .collect::<Result<_, _>>()?;
        Ok((resolved, missing))
    }
}
