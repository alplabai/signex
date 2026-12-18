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
    /// kept.
    ///
    /// # Errors
    ///
    /// The bound root no longer at its path, a place outside the root, a
    /// missing part that is not a plain name, a link or a file at a name, or
    /// the platform's IO error.
    pub fn create_folders(&self, folder: &Path) -> Result<(), ConfineError> {
        require_plain_names(folder)?;
        imp::root_in_place(self)?;
        let (existing, missing) = split_existing(folder)?;
        self.require_inside(&existing)?;
        let mut held = imp::open_folder(self, &existing)?;
        let mut path = existing;
        for name in missing {
            held = imp::create_folder(self, &held, &path, name)?;
            path.push(name);
        }
        Ok(())
    }

    /// Open the folder `folder` inside the root as a root of its own (a kept
    /// document's folder in a project), bound by its identity as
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
}

/// The deepest part of `folder` that resolves (links followed), and the
/// names below it that are missing, each a plain name.
fn split_existing(folder: &Path) -> Result<(PathBuf, Vec<&OsStr>), ConfineError> {
    for existing in folder
        .ancestors()
        .filter(|part| !part.as_os_str().is_empty())
    {
        let resolved = match std::fs::canonicalize(existing) {
            Ok(resolved) => resolved,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(ConfineError::from_io(error)),
        };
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
        return Ok((resolved, missing));
    }
    Err(ConfineError::MissingParentDir)
}
