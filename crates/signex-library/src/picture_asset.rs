//! The picture files of library symbols (#4367), kept once beside the
//! `.snxlib` at `assets/images/<hash>.<ext>` (`symbol_picture_path`). This
//! is the one place a file-backed library reads or writes them; the app goes
//! through [`crate::LibraryAdapter::read_picture`] and
//! [`crate::LibraryAdapter::store_pictures`] (ADR-0006, "One IO path").
//! Every function blocks on the disk: call it off the UI thread.

use std::io::Read;
use std::path::{Path, PathBuf};

use signex_types::image_asset::{IMAGE_ASSET_DIR, MAX_IMAGE_BYTES, checked_asset_path};

use crate::adapter::LibraryError;

/// The folder, relative to the library root, the pictures live in.
pub const PICTURE_ASSET_DIR: &str = IMAGE_ASSET_DIR;

/// A picture file to store: its library-relative path and its bytes.
pub type PictureFile = (String, std::sync::Arc<[u8]>);

/// `file` of the library at `root` on disk: a relative path inside the
/// pictures folder, with no link on the way out of the library.
fn picture_path(root: &Path, file: &str) -> Result<PathBuf, LibraryError> {
    let relative = checked_asset_path(file)
        .map_err(|why| LibraryError::InvalidData(format!("picture path {file}: {why:?}")))?;
    if !relative.starts_with(&format!("{PICTURE_ASSET_DIR}/")) {
        return Err(LibraryError::InvalidData(format!(
            "{file} is not in the library's {PICTURE_ASSET_DIR}/"
        )));
    }
    let path = root.join(&relative);
    // A link in the folder chain must not lead the read or write out of the
    // library: the nearest folder above the file that exists must resolve
    // inside the root.
    let folder = (path.ancestors().skip(1))
        .find(|folder| folder.exists())
        .unwrap_or(root);
    if let (Ok(real_root), Ok(real_folder)) = (root.canonicalize(), folder.canonicalize())
        && !real_folder.starts_with(&real_root)
    {
        return Err(LibraryError::InvalidData(format!(
            "{file} leaves the library through a link"
        )));
    }
    Ok(path)
}

/// The bytes of the picture `file` of the library at `root`, never more
/// than [`MAX_IMAGE_BYTES`]. A missing file is [`LibraryError::NotFound`].
pub fn read_picture_asset(root: &Path, file: &str) -> Result<Vec<u8>, LibraryError> {
    let path = picture_path(root, file)?;
    if std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err(LibraryError::InvalidData(format!("{file} is a link")));
    }
    let opened = std::fs::File::open(&path);
    let handle = match opened {
        Ok(handle) => handle,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(LibraryError::NotFound(format!("picture {file}")));
        }
        Err(error) => return Err(LibraryError::Io(error)),
    };
    if !handle.metadata()?.is_file() {
        return Err(LibraryError::InvalidData(format!("{file} is not a file")));
    }
    let mut bytes = Vec::new();
    handle.take(MAX_IMAGE_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(LibraryError::InvalidData(format!(
            "{file} is larger than {MAX_IMAGE_BYTES} bytes"
        )));
    }
    Ok(bytes)
}

/// Write `bytes` as the picture `file` of the library at `root`. A file
/// already there with the same bytes counts as written (a picture is named
/// by its content); one with other bytes is never replaced and is
/// [`LibraryError::Conflict`]. Returns whether a file was written.
pub fn write_picture_asset(root: &Path, file: &str, bytes: &[u8]) -> Result<bool, LibraryError> {
    let path = picture_path(root, file)?;
    let taken = || LibraryError::Conflict(format!("{file} holds another picture"));
    match read_picture_asset(root, file) {
        Ok(there) if there == bytes => return Ok(false),
        Ok(_) => return Err(taken()),
        Err(LibraryError::NotFound(_)) => {}
        Err(error) => return Err(error),
    }
    match signex_types::atomic_io::atomic_write_new(&path, bytes) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            match read_picture_asset(root, file) {
                Ok(there) if there == bytes => Ok(false),
                _ => Err(taken()),
            }
        }
        Err(error) => Err(LibraryError::Io(error)),
    }
}

#[cfg(test)]
#[path = "picture_asset_tests.rs"]
mod tests;
