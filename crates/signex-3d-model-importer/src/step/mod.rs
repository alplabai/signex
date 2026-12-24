mod holes;
pub mod p21;
mod units;
#[cfg(test)]
mod units_file_tests;
#[cfg(test)]
mod units_reach_tests;
#[cfg(test)]
mod units_tests;

use std::path::Path;

use crate::error::ModelImportError;
pub use p21::StepMeshResult;

/// Parse a STEP/P21 source file and convert supported planar faces to meshes.
pub fn load(path: &Path) -> Result<StepMeshResult, ModelImportError> {
    let source = crate::read::read_text_capped(path, crate::read::MAX_READ_BYTES).map_err(|e| {
        ModelImportError::IoFailed {
            path: path.to_path_buf(),
            message: e.to_string(),
        }
    })?;
    parse_source(&source, path)
}

/// [`load`] for STEP text already in memory, such as a model a footprint
/// file embeds. `path` only names the model in an error; nothing is read.
/// The caller applies the size cap a file read has
/// ([`crate::read::text_within`]).
pub fn parse_source(source: &str, path: &Path) -> Result<StepMeshResult, ModelImportError> {
    p21::parse_to_meshes(source).map_err(|err| match err {
        p21::ParseError::DataSectionMissing => ModelImportError::StepParseFailed {
            path: path.to_path_buf(),
            line: 1,
            reason: "missing DATA section".to_owned(),
        },
        p21::ParseError::MalformedEntity { line, reason } => ModelImportError::StepParseFailed {
            path: path.to_path_buf(),
            line,
            reason,
        },
        p21::ParseError::MalformedNumber { line, value } => ModelImportError::StepParseFailed {
            path: path.to_path_buf(),
            line,
            reason: format!("malformed number: {value}"),
        },
        p21::ParseError::EmptyGeometry => ModelImportError::StepParseFailed {
            path: path.to_path_buf(),
            line: 1,
            reason: "no tessellatable faces found".to_owned(),
        },
        p21::ParseError::LengthUnitsDisagree {
            line,
            first,
            second,
        } => ModelImportError::StepParseFailed {
            path: path.to_path_buf(),
            line,
            reason: format!(
                "faces are given in two length units ({first} and {second}); not read; \
                 export the model again with one length unit"
            ),
        },
        p21::ParseError::UnknownLengthUnit { line, name } => ModelImportError::StepParseFailed {
            path: path.to_path_buf(),
            line,
            reason: format!(
                "unknown length unit {name}; not read; export the model again with one \
                 length unit"
            ),
        },
        p21::ParseError::UnreachedFaceUnitsDiffer {
            line,
            first,
            second,
        } => ModelImportError::StepParseFailed {
            path: path.to_path_buf(),
            line,
            reason: format!(
                "a face no shape representation reaches in a known length unit, and the \
                 file's length units differ ({first} and {second}); not read; export the \
                 model again with one length unit"
            ),
        },
        p21::ParseError::UndeclaredLengthUnit { line, name } => ModelImportError::StepParseFailed {
            path: path.to_path_buf(),
            line,
            reason: format!(
                "length unit {name} that no context declares, so the faces' size is \
                 unknown; not read; export the model again with one length unit"
            ),
        },
        p21::ParseError::StrayFaceBesideFacelessUnit {
            line,
            held,
            faceless,
        } => ModelImportError::StepParseFailed {
            path: path.to_path_buf(),
            line,
            reason: format!(
                "a face no shape representation reaches, beside a representation in \
                 {faceless} under which no face was found (the faces found are in {held}); \
                 not read; export the model again with one length unit"
            ),
        },
    })
}
