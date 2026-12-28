//! The picture files of library symbols (#4367), kept beside the `.snxlib`
//! under `assets/images/`. A local library reads and writes them through its
//! adapter ([`crate::LibraryAdapter::read_picture`],
//! [`crate::LibraryAdapter::store_pictures`]); the disk work is the adapter's
//! file ports (`io_ports`), so no new IO site is added (ADR-0006, "One IO
//! path"). [`read_folder_picture`] and [`write_folder_pictures`] serve a
//! symbol file in no open library through the same ports; they are the
//! documented exception in docs/SCHEMATIC_IMAGES.md, "Not yet covered".
//! Every function that touches the disk blocks: call it off the UI thread.

#[cfg(feature = "local-git")]
use std::path::Path;

use signex_types::image_asset::IMAGE_ASSET_DIR;
#[cfg(feature = "local-git")]
use signex_types::image_asset::{MAX_IMAGE_BYTES, checked_asset_path};

#[cfg(feature = "local-git")]
use crate::adapter::LibraryError;

/// The folder, relative to the library root, the pictures live in.
pub const PICTURE_ASSET_DIR: &str = IMAGE_ASSET_DIR;

/// A picture file to store: its library-relative path and its bytes.
pub type PictureFile = (String, std::sync::Arc<[u8]>);

/// `file` as a path relative to a library root, refused unless it is a
/// plain relative path inside the pictures folder.
#[cfg(feature = "local-git")]
pub(crate) fn picture_rel_path(file: &str) -> Result<String, LibraryError> {
    let relative = checked_asset_path(file)
        .map_err(|why| LibraryError::InvalidData(format!("picture path {file}: {why:?}")))?;
    if !relative.starts_with(&format!("{PICTURE_ASSET_DIR}/")) {
        return Err(LibraryError::InvalidData(format!(
            "{file} is not in the library's {PICTURE_ASSET_DIR}/"
        )));
    }
    Ok(relative)
}

/// What a read of the picture `file` gave: its bytes, never more than
/// [`MAX_IMAGE_BYTES`]; no file is [`LibraryError::NotFound`].
#[cfg(feature = "local-git")]
fn picture_bytes(file: &str, read: Option<Vec<u8>>) -> Result<Vec<u8>, LibraryError> {
    let bytes = read.ok_or_else(|| LibraryError::NotFound(format!("picture {file}")))?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(LibraryError::InvalidData(format!(
            "{file} is larger than {MAX_IMAGE_BYTES} bytes"
        )));
    }
    Ok(bytes)
}

/// The picture `file` of the library folder `root`, read through the
/// library's file ports. A path that resolves out of `root`, or a `root`
/// that cannot be resolved, is refused before the read.
#[cfg(feature = "local-git")]
pub fn read_folder_picture(root: &Path, file: &str) -> Result<Vec<u8>, LibraryError> {
    let disk: &dyn crate::io_ports::PartFiles = &crate::io_ports::LocalPartFiles;
    let assets: &dyn crate::io_ports::AssetFiles = &crate::io_ports::LocalAssetFiles;
    let path = root.join(picture_rel_path(file)?);
    disk.confine_chain(root, &path)?;
    picture_bytes(file, assets.read_asset(&path, MAX_IMAGE_BYTES)?)
}

/// The pictures of `pictures` that `root` lacks, once each, after every
/// path is checked: one that holds other bytes refuses the lot before
/// anything is written ([`LibraryError::Conflict`]); one that holds the
/// same bytes is left out.
#[cfg(feature = "local-git")]
fn pictures_to_write<'a>(
    root: &Path,
    pictures: &'a [PictureFile],
) -> Result<Vec<&'a PictureFile>, LibraryError> {
    let mut wanted: Vec<&PictureFile> = Vec::new();
    for picture in pictures {
        let (file, bytes) = picture;
        match read_folder_picture(root, file) {
            Ok(there) if there[..] == bytes[..] => {}
            Ok(_) => {
                return Err(LibraryError::Conflict(format!(
                    "{file} holds another picture"
                )));
            }
            Err(LibraryError::NotFound(_)) => {
                if !wanted.iter().any(|(seen, _)| seen == file) {
                    wanted.push(picture);
                }
            }
            Err(error) => return Err(error),
        }
    }
    Ok(wanted)
}

/// Write `pictures` into the library folder `root`, each new file
/// atomically and never over another. Every path is checked first, so a
/// conflict on any picture writes none. Returns the paths written.
/// Version control is the caller's: a local library's adapter commits them
/// ([`crate::LibraryAdapter::store_pictures`]); for a library that is not
/// open, the library's next commit picks them up.
#[cfg(feature = "local-git")]
pub fn write_folder_pictures(
    root: &Path,
    pictures: &[PictureFile],
) -> Result<Vec<String>, LibraryError> {
    let disk: &dyn crate::io_ports::PartFiles = &crate::io_ports::LocalPartFiles;
    if !disk.holds_folder(root) {
        return Err(LibraryError::NotFound(format!(
            "library folder {}",
            root.display()
        )));
    }
    let wanted = pictures_to_write(root, pictures)?;
    let new_file: &dyn crate::io_ports::NewFile = &crate::io_ports::LocalNewFile;
    let mut written = Vec::new();
    for (file, bytes) in wanted {
        let path = root.join(picture_rel_path(file)?);
        disk.confine_chain(root, &path)?;
        match new_file.write_new(&path, bytes) {
            Ok(()) => written.push(file.clone()),
            // Another writer put a file there since the check: the same
            // picture counts as written, any other refuses.
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                match read_folder_picture(root, file) {
                    Ok(there) if there[..] == bytes[..] => {}
                    _ => {
                        return Err(LibraryError::Conflict(format!(
                            "{file} holds another picture"
                        )));
                    }
                }
            }
            Err(error) => return Err(LibraryError::Io(error)),
        }
    }
    Ok(written)
}

#[cfg(all(test, feature = "local-git"))]
#[path = "picture_asset_tests.rs"]
mod tests;
