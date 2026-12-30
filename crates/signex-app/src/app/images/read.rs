//! The file work of placed images (#1116). Every function here blocks on
//! the disk: run it off the UI thread. The rules a file must meet are
//! `signex_types::image_asset`'s; this module only reads and writes.

use std::path::Path;
use std::sync::Arc;

use signex_output::svg::{FILE_NOT_THERE, placed_image_path, verify_placed_image};
use signex_types::image_asset::{
    self, AssetChoice, IMAGE_ASSET_DIR, ImageFormat, ImageReadError, ImageRefusal, MAX_IMAGE_BYTES,
    PendingImageCopy, PickedImage,
};

use crate::app::handlers::canvas::escapes_through_symlink;
use crate::app::state::untrusted_file::{UntrustedRead, read_regular_file};

/// The bytes of the regular file `path`, never more than
/// [`MAX_IMAGE_BYTES`]: a FIFO or device is refused without blocking, and a
/// file that grows past the cap while it is read is refused (#3249).
fn read_bounded(path: &Path) -> Result<Vec<u8>, ImageReadError> {
    read_regular_file(path, MAX_IMAGE_BYTES).map_err(|error| match error {
        UntrustedRead::TooLarge { bytes } => ImageReadError::Refused(ImageRefusal::TooLarge {
            bytes,
            limit: MAX_IMAGE_BYTES,
        }),
        UntrustedRead::NotARegularFile => ImageReadError::Refused(ImageRefusal::NotARegularFile),
        UntrustedRead::Io(error) if error.kind() == std::io::ErrorKind::NotFound => {
            ImageReadError::Unreadable(FILE_NOT_THERE.to_string())
        }
        UntrustedRead::Io(error) => ImageReadError::Unreadable(error.to_string()),
    })
}

/// The files already in `root`'s images folder as `(name, hash)`. Only a
/// file of `size` bytes can hold the same content, so only those are
/// hashed; the others are listed with no hash, which keeps their names
/// taken.
fn assets_on_disk(root: &Path, size: u64) -> Vec<(String, String)> {
    let Ok(entries) = std::fs::read_dir(root.join(IMAGE_ASSET_DIR)) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let same_size = entry
                .metadata()
                .is_ok_and(|meta| meta.is_file() && meta.len() == size);
            let hash = if same_size {
                read_bounded(&entry.path())
                    .map(|bytes| image_asset::content_hash(&bytes))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            Some((name, hash))
        })
        .collect()
}

/// The project-relative path of `path` when it lies in `root` (with links
/// resolved), else `None`.
fn inside_project(path: &Path, root: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?;
    if escapes_through_symlink(root, path) {
        return None;
    }
    image_asset::checked_asset_path(relative.to_str()?).ok()
}

/// Read and check the picked file `path` for a sheet of the project at
/// `root`. A file in the project is placed where it is; any other gets a
/// name under `assets/images/` (`pending` are the names, with their hashes,
/// that picks not saved yet already took) and is copied there by the save.
pub(crate) fn read_picked_image(
    path: &Path,
    root: &Path,
    pending: &[(String, String)],
) -> Result<PickedImage, ImageReadError> {
    let bytes = read_bounded(path)?;
    let facts = image_asset::check_image(&bytes).map_err(ImageReadError::Refused)?;
    let picked_name = path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let bytes: Arc<[u8]> = bytes.into();
    if let Some(file) = inside_project(path, root) {
        return Ok(PickedImage {
            facts,
            bytes,
            file,
            root: root.to_path_buf(),
            needs_copy: false,
            picked_name,
        });
    }
    let on_disk = assets_on_disk(root, facts.bytes);
    let mut taken = on_disk.clone();
    taken.extend(pending.iter().cloned());
    let wanted = image_asset::asset_file_name(&picked_name, facts.format);
    let AssetChoice {
        file,
        reuses_existing,
    } = image_asset::pick_asset_name(&wanted, &facts.hash, &taken);
    let already_there = reuses_existing
        && on_disk
            .iter()
            .any(|(name, hash)| *hash == facts.hash && file == format!("{IMAGE_ASSET_DIR}/{name}"));
    Ok(PickedImage {
        facts,
        bytes,
        file,
        root: root.to_path_buf(),
        needs_copy: !already_there,
        picked_name,
    })
}

/// Read a placed image's file `file` of the project at `root` to draw it:
/// the path must stay in the project, the file must pass the checks and
/// hold the content `hash` names.
pub(crate) fn read_placed_image(
    root: &Path,
    file: &str,
    hash: &str,
) -> Result<(ImageFormat, Arc<[u8]>), ImageReadError> {
    let path = placed_image_path(root, file).map_err(ImageReadError::Refused)?;
    if escapes_through_symlink(root, &path) {
        return Err(ImageReadError::Refused(ImageRefusal::LeavesProject(
            file.to_string(),
        )));
    }
    let bytes = read_bounded(&path)?;
    let format = verify_placed_image(&bytes, hash)?;
    Ok((format, bytes.into()))
}

/// The files directly in `root`'s images folder, project-relative.
pub(crate) fn list_asset_folder(root: &Path) -> std::collections::BTreeSet<String> {
    let Ok(entries) = std::fs::read_dir(root.join(IMAGE_ASSET_DIR)) else {
        return Default::default();
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.'))
        .map(|name| format!("{IMAGE_ASSET_DIR}/{name}"))
        .collect()
}

/// What the file `file` of the project at `root` is, by the checks; `None`
/// when it is not there, leaves the project or fails a check.
pub(crate) fn read_asset_facts(root: &Path, file: &str) -> Option<image_asset::ImageFacts> {
    let relative = image_asset::checked_asset_path(file).ok()?;
    let path = root.join(relative);
    if escapes_through_symlink(root, &path) {
        return None;
    }
    let bytes = read_bounded(&path).ok()?;
    image_asset::check_image(&bytes).ok()
}

/// Why one copy into the project was not written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopyFailure {
    /// Another file took this project path (the free name the copy chose)
    /// between the choice and the write: it is never replaced.
    Exists(String),
    Refused(ImageRefusal),
    Io(String),
}

/// Where one copy into the project landed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopyLanded {
    /// At the copy's own path (or that file already held the content).
    Written,
    /// Another file held the copy's path, so it went to this free path
    /// (#3249); the images naming the old path follow it.
    Renamed(String),
}

/// The project path `file` of `root`, refused when it steps out of the
/// project, through a link included.
fn confined_target(root: &Path, file: &str) -> Result<std::path::PathBuf, CopyFailure> {
    let relative = image_asset::checked_asset_path(file).map_err(CopyFailure::Refused)?;
    let target = root.join(relative);
    if escapes_through_symlink(root, &target) {
        return Err(CopyFailure::Refused(ImageRefusal::LeavesProject(
            file.to_string(),
        )));
    }
    Ok(target)
}

/// What the file at `target` holds, for a copy: `Ok(None)` when there is no
/// file, `Ok(Some(hash))` when something else is there (a file of other
/// content, an oversized file, a FIFO: anything the copy must not replace).
fn hash_at(target: &Path) -> Result<Option<String>, CopyFailure> {
    match read_regular_file(target, MAX_IMAGE_BYTES) {
        Ok(bytes) => Ok(Some(image_asset::content_hash(&bytes))),
        Err(UntrustedRead::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(UntrustedRead::Io(error)) => Err(CopyFailure::Io(error.to_string())),
        Err(UntrustedRead::TooLarge { .. } | UntrustedRead::NotARegularFile) => {
            Ok(Some(String::new()))
        }
    }
}

/// Put `copy`'s bytes at the project path `file` (`target` on disk) when
/// nothing is there; a file already holding the same content counts as
/// landed. Anything else there is never replaced, even when it appears
/// during the write: that is [`CopyFailure::Exists`].
pub(super) fn land_copy(
    copy: &PendingImageCopy,
    target: &Path,
    file: &str,
    landed: CopyLanded,
) -> Result<CopyLanded, CopyFailure> {
    let taken = || CopyFailure::Exists(file.to_string());
    match hash_at(target)? {
        Some(hash) if hash == copy.hash => return Ok(landed),
        Some(_) => return Err(taken()),
        None => {}
    }
    match signex_types::atomic_io::atomic_write_new(target, &copy.bytes) {
        Ok(()) => Ok(landed),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => match hash_at(target)? {
            Some(hash) if hash == copy.hash => Ok(landed),
            _ => Err(taken()),
        },
        Err(error) => Err(CopyFailure::Io(error.to_string())),
    }
}

/// Write `copy` at its own path only, never a free name: a picture a library
/// body names keeps that path (#4367), so another file of other content
/// there is [`CopyFailure::Exists`] and nothing is written.
pub(crate) fn write_image_copy_at_its_path(
    copy: &PendingImageCopy,
) -> Result<CopyLanded, CopyFailure> {
    let target = confined_target(&copy.root, &copy.file)?;
    land_copy(copy, &target, &copy.file, CopyLanded::Written)
}

/// Write `copy` into its project: a file already there with the same
/// content counts as written. A file with other content is never replaced:
/// the copy takes a free name beside it, as a pick does (#3249).
pub(crate) fn write_image_copy(copy: &PendingImageCopy) -> Result<CopyLanded, CopyFailure> {
    let target = confined_target(&copy.root, &copy.file)?;
    match land_copy(copy, &target, &copy.file, CopyLanded::Written) {
        Err(CopyFailure::Exists(_)) => {}
        landed => return landed,
    }
    let wanted = copy.file.rsplit('/').next().unwrap_or(&copy.file);
    let mut taken = assets_on_disk(&copy.root, copy.bytes.len() as u64);
    if !taken.iter().any(|(name, _)| name == wanted) {
        // Held by something the listing skips (a FIFO, a folder).
        taken.push((wanted.to_string(), String::new()));
    }
    let choice = image_asset::pick_asset_name(wanted, &copy.hash, &taken);
    let target = confined_target(&copy.root, &choice.file)?;
    if choice.reuses_existing {
        return Ok(CopyLanded::Renamed(choice.file));
    }
    let landed = CopyLanded::Renamed(choice.file.clone());
    land_copy(copy, &target, &choice.file, landed)
}
