//! The files a library keeps beside its `.snxlib` that are not primitives:
//! the `step/<hash>.step` models of libraries written before #3107 and the
//! `assets/images/` pictures of symbols (#4367).

use std::io::Read;
use std::path::Path;

/// Reading one asset file.
pub(crate) trait AssetFiles {
    /// Blocking: the bytes at `path`, `None` when there is no file, refused
    /// when it is not a regular file or is larger than `cap` bytes; no more
    /// than `cap + 1` bytes are read. A STEP model passes
    /// `crate::primitive::MAX_MODEL_BYTES`, a picture
    /// `signex_types::image_asset::MAX_IMAGE_BYTES`.
    fn read_asset(&self, path: &Path, cap: u64) -> std::io::Result<Option<Vec<u8>>>;
}

/// Asset files on the local disk.
pub(crate) struct LocalAssetFiles;

impl AssetFiles for LocalAssetFiles {
    fn read_asset(&self, path: &Path, cap: u64) -> std::io::Result<Option<Vec<u8>>> {
        let file = match std::fs::File::open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let meta = file.metadata()?;
        if !meta.is_file() || meta.len() > cap {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "not a regular file within the asset size limit",
            ));
        }
        let mut bytes = Vec::with_capacity(meta.len() as usize);
        file.take(cap + 1).read_to_end(&mut bytes)?;
        Ok(Some(bytes))
    }
}
