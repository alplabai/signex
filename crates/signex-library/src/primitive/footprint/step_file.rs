//! A STEP file the user picked to attach to a footprint (#3132): the checks
//! on its name and bytes. The app reads the file and hands the bytes in.

use std::path::Path;

use super::models::MAX_MODEL_BYTES;

/// The text a STEP (ISO 10303-21) file starts with.
const STEP_MAGIC: &[u8] = b"ISO-10303-21";

/// Why a picked file is not attached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepFileRefusal {
    /// Not named `.step` / `.stp`, not a regular file, or its text does not
    /// start the way a STEP file does.
    NotStep,
    /// Over [`MAX_MODEL_BYTES`]; `size` is the file's length in bytes.
    TooLarge { size: u64 },
    /// The file could not be opened or read; the system's reason.
    Unreadable(String),
}

/// `.step` or `.stp`, in any case.
pub fn has_step_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("step") || e.eq_ignore_ascii_case("stp"))
}

/// `size` bytes fit the model limit.
pub fn refuse_size(size: u64) -> Result<(), StepFileRefusal> {
    if size > MAX_MODEL_BYTES {
        return Err(StepFileRefusal::TooLarge { size });
    }
    Ok(())
}

/// The bytes start like a STEP file, after an optional UTF-8 byte order mark
/// and white space.
pub fn has_step_header(bytes: &[u8]) -> bool {
    let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let start = body
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(body.len());
    body[start..].starts_with(STEP_MAGIC)
}

/// Whether `bytes`, read from a file named like a STEP file, may be
/// attached: within the model limit and starting like a STEP file. The app
/// reads the file (the domain crate does no IO, #2431) and asks this.
pub fn check_step_bytes(bytes: &[u8]) -> Result<(), StepFileRefusal> {
    refuse_size(bytes.len() as u64)?;
    if !has_step_header(bytes) {
        return Err(StepFileRefusal::NotStep);
    }
    Ok(())
}
