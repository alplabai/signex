//! A STEP file the user picked to attach to a footprint (#3132): read whole,
//! or refused when it is not a STEP file or is over the model size limit.

use std::io::Read;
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
fn has_step_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("step") || e.eq_ignore_ascii_case("stp"))
}

/// `size` bytes fit the model limit.
pub(super) fn refuse_size(size: u64) -> Result<(), StepFileRefusal> {
    if size > MAX_MODEL_BYTES {
        return Err(StepFileRefusal::TooLarge { size });
    }
    Ok(())
}

/// The bytes start like a STEP file, after an optional UTF-8 byte order mark
/// and white space.
pub(super) fn has_step_header(bytes: &[u8]) -> bool {
    let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let start = body
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(body.len());
    body[start..].starts_with(STEP_MAGIC)
}

/// The whole STEP file at `path`, refused before reading when its name or
/// length is wrong, and after when its text is not a STEP file's. Blocking:
/// run it off the UI thread.
pub fn read_step_file_to_attach(path: &Path) -> Result<Vec<u8>, StepFileRefusal> {
    if !has_step_extension(path) {
        return Err(StepFileRefusal::NotStep);
    }
    let unreadable = |e: std::io::Error| StepFileRefusal::Unreadable(e.to_string());
    // A regular file only, checked before opening: opening a FIFO or a
    // device would block this thread until something writes to it.
    if !std::fs::metadata(path).map_err(unreadable)?.is_file() {
        return Err(StepFileRefusal::NotStep);
    }
    let file = std::fs::File::open(path).map_err(unreadable)?;
    let meta = file.metadata().map_err(unreadable)?;
    if !meta.is_file() {
        return Err(StepFileRefusal::NotStep);
    }
    refuse_size(meta.len())?;
    let mut bytes = Vec::with_capacity(usize::try_from(meta.len()).unwrap_or(0));
    // One byte past the limit tells a file that grew while read.
    file.take(MAX_MODEL_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;
    refuse_size(bytes.len() as u64)?;
    if !has_step_header(&bytes) {
        return Err(StepFileRefusal::NotStep);
    }
    Ok(bytes)
}
