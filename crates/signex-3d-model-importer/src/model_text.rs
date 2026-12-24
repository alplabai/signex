//! A model read as VRML or STEP: by its bytes first, then by the name it
//! was attached under. A footprint's model follows this one rule whether it
//! is a side file or embedded in the footprint file, so a save that embeds
//! it reads the same.

use std::path::Path;

use crate::vrml::VrmlMesh;
use crate::{ModelImportError, SourceFormat, read, step, vrml};

/// The text a STEP (ISO 10303-21) file starts with.
const STEP_MAGIC: &[u8] = b"ISO-10303-21";

/// The text a VRML file starts with (`#VRML V2.0 utf8`).
const VRML_MAGIC: &[u8] = b"#VRML";

/// The UTF-8 byte order mark a file may start with.
const BYTE_ORDER_MARK: &[u8] = b"\xEF\xBB\xBF";

/// The bytes start like a STEP file, after an optional UTF-8 byte order mark
/// and white space.
pub fn has_step_header(bytes: &[u8]) -> bool {
    starts_with_after_blanks(bytes, STEP_MAGIC)
}

/// The bytes start like a VRML file, after an optional UTF-8 byte order mark
/// and white space.
pub fn has_vrml_header(bytes: &[u8]) -> bool {
    starts_with_after_blanks(bytes, VRML_MAGIC)
}

fn starts_with_after_blanks(bytes: &[u8], magic: &[u8]) -> bool {
    let body = bytes.strip_prefix(BYTE_ORDER_MARK).unwrap_or(bytes);
    let start = body
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(body.len());
    body[start..].starts_with(magic)
}

/// The format model `bytes` attached as `name` is read as. The bytes
/// overrule the name: a STEP header reads STEP and a `#VRML` header VRML,
/// whatever the name says. Text with neither is read by its name: a `.wrl`
/// or `.vrml` name reads VRML, any other STEP, since a library stores every
/// model under its content hash.
pub fn format_of(bytes: &[u8], name: &Path) -> SourceFormat {
    if has_step_header(bytes) {
        return SourceFormat::Step;
    }
    if has_vrml_header(bytes) {
        return SourceFormat::Vrml;
    }
    match SourceFormat::of_name(name) {
        Some(SourceFormat::Vrml) => SourceFormat::Vrml,
        _ => SourceFormat::Step,
    }
}

/// The meshes of the model file at `path`, attached as `name`, read as
/// [`meshes_by_name`] reads bytes, under the file cap.
pub fn load_by_name(path: &Path, name: &Path) -> Result<Vec<VrmlMesh>, ModelImportError> {
    let bytes = read::read_capped(path, read::MAX_READ_BYTES).map_err(|e| io_failed(path, &e))?;
    meshes_by_name(&bytes, name, path, read::MAX_READ_BYTES)
}

/// The meshes of model `bytes` attached as `name`, in the format
/// [`format_of`] picks; a leading byte order mark is not read. `label`
/// names the model in an error. Over `max` bytes it is refused with the
/// message a file over the cap gets.
pub fn meshes_by_name(
    bytes: &[u8],
    name: &Path,
    label: &Path,
    max: u64,
) -> Result<Vec<VrmlMesh>, ModelImportError> {
    let source = read::text_within(bytes, max).map_err(|e| io_failed(label, &e))?;
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    match format_of(bytes, name) {
        SourceFormat::Vrml => vrml::parse_source(source, label).map(|(meshes, _)| meshes),
        _ => step::parse_source(source, label).map(|result| result.meshes),
    }
}

fn io_failed(path: &Path, error: &std::io::Error) -> ModelImportError {
    ModelImportError::IoFailed {
        path: path.to_path_buf(),
        message: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_header_is_found_after_a_byte_order_mark_and_blanks() {
        assert!(has_vrml_header(b"#VRML V2.0 utf8\n"));
        assert!(has_vrml_header(b"\xEF\xBB\xBF#VRML V2.0 utf8\n"));
        assert!(has_vrml_header(b"\r\n  #VRML V2.0 utf8\n"));
        assert!(!has_vrml_header(b"Shape { }\n#VRML V2.0 utf8\n"));
        assert!(has_step_header(b"\xEF\xBB\xBF ISO-10303-21;\n"));
        assert!(!has_step_header(b"#VRML V2.0 utf8\n"));
    }

    /// The header decides before the name; with neither header the name
    /// does, in any case.
    #[test]
    fn the_bytes_overrule_the_attached_name() {
        let vrml = b"\xEF\xBB\xBF\n#VRML V2.0 utf8\n";
        let step = b"\n ISO-10303-21;\n";
        for name in ["m.wrl", "m.step", "m", ""] {
            assert_eq!(
                format_of(vrml, Path::new(name)),
                SourceFormat::Vrml,
                "{name:?}"
            );
            assert_eq!(
                format_of(step, Path::new(name)),
                SourceFormat::Step,
                "{name:?}"
            );
        }
        let neither = b"Shape { }\n";
        assert_eq!(format_of(neither, Path::new("m.WRL")), SourceFormat::Vrml);
        assert_eq!(format_of(neither, Path::new("m.vrml")), SourceFormat::Vrml);
        assert_eq!(format_of(neither, Path::new("m.stp")), SourceFormat::Step);
        assert_eq!(format_of(neither, Path::new("")), SourceFormat::Step);
    }
}
