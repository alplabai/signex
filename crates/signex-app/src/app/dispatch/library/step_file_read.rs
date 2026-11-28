//! Read a STEP file the user picked to attach to a footprint (#3132), whole,
//! or refuse it. The checks on its name and bytes are signex-library's; the
//! read is here because the domain crates do no IO (#2431).

use std::io::Read;
use std::path::Path;

use signex_library::{
    MAX_MODEL_BYTES, StepFileRefusal, check_step_bytes, has_step_extension, refuse_size,
};

/// The whole STEP file at `path`, refused before reading when its name or
/// length is wrong, and after when its text is not a STEP file's. Blocking:
/// run it off the UI thread.
pub(super) fn read_step_file_to_attach(path: &Path) -> Result<Vec<u8>, StepFileRefusal> {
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
    check_step_bytes(&bytes)?;
    Ok(bytes)
}

#[cfg(test)]
#[path = "step_file_read_tests.rs"]
mod tests;
