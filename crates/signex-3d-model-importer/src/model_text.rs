//! A model read as VRML or STEP by the name it was attached under. A
//! footprint's model follows this one rule whether it is a side file or
//! embedded in the footprint file, so a save that embeds it reads the same.

use std::path::Path;

use crate::vrml::VrmlMesh;
use crate::{ModelImportError, SourceFormat, read, step, vrml};

/// The meshes of the model file at `path`, attached as `name`, read as
/// [`meshes_by_name`] reads bytes, under the file cap.
pub fn load_by_name(path: &Path, name: &Path) -> Result<Vec<VrmlMesh>, ModelImportError> {
    let bytes = read::read_capped(path, read::MAX_READ_BYTES).map_err(|e| io_failed(path, &e))?;
    meshes_by_name(&bytes, name, path, read::MAX_READ_BYTES)
}

/// The meshes of model `bytes` attached as `name`: a `.wrl` or `.vrml`
/// name reads VRML, any other STEP, since a library stores every model
/// under its content hash and the name is all that tells them apart.
/// `label` names the model in an error. Over `max` bytes it is refused
/// with the message a file over the cap gets.
pub fn meshes_by_name(
    bytes: &[u8],
    name: &Path,
    label: &Path,
    max: u64,
) -> Result<Vec<VrmlMesh>, ModelImportError> {
    let source = read::text_within(bytes, max).map_err(|e| io_failed(label, &e))?;
    match SourceFormat::of_name(name) {
        Some(SourceFormat::Vrml) => vrml::parse_source(source, label).map(|(meshes, _)| meshes),
        _ => step::parse_source(source, label).map(|result| result.meshes),
    }
}

fn io_failed(path: &Path, error: &std::io::Error) -> ModelImportError {
    ModelImportError::IoFailed {
        path: path.to_path_buf(),
        message: error.to_string(),
    }
}
