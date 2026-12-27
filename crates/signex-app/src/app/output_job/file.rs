//! The Export Job file on disk (#1299): the host side of
//! `signex_types::output_job`, which takes and returns the file's text and
//! does no IO (#2431). Each call is blocking IO: the app runs it from a task.
//! A job file arrives with a cloned project, so its path is untrusted: only
//! a regular file is read, and never past the size an Export Job reads.

use std::io::Read as _;
use std::path::Path;

use signex_types::output_job::{
    MAX_OUTPUT_JOB_BYTES, OutputJob, OutputJobError, RunRecord, check_output_job_size,
    encode_output_job, parse_output_job, with_run_record,
};

use crate::persist::ContentHash;

fn io_error(path: &Path, e: impl std::fmt::Display) -> OutputJobError {
    OutputJobError::Io(format!("{}: {e}", path.display()))
}

/// Open the job file for reading and keep it only when the opened handle is
/// a regular file. The path may be swapped after a check by name: on Unix
/// the open never follows a link (`O_NOFOLLOW`) and never blocks on a pipe
/// (`O_NONBLOCK`), and the handle, not the name, is judged (#3247).
fn open_regular(path: &Path) -> Result<std::fs::File, OutputJobError> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path).map_err(|e| io_error(path, e))?;
    let meta = file.metadata().map_err(|e| io_error(path, e))?;
    if !meta.is_file() {
        return Err(io_error(path, "not a regular file"));
    }
    check_output_job_size(path, meta.len())?;
    Ok(file)
}

/// Where a job file's text is read from (#3749). Production is
/// [`DiskJobFile`]; a test may answer for a file the host cannot make.
trait JobFileRead {
    /// The job file's text: refused unless `path` is a regular file (a
    /// link, a device or a pipe is never opened), and when it is larger
    /// than an Export Job reads, by its size and again by what the read
    /// returns.
    fn read_text(&self, path: &Path) -> Result<String, OutputJobError>;
}

/// The job file on disk.
struct DiskJobFile;

impl JobFileRead for DiskJobFile {
    fn read_text(&self, path: &Path) -> Result<String, OutputJobError> {
        let meta = std::fs::symlink_metadata(path).map_err(|e| io_error(path, e))?;
        if !meta.is_file() {
            return Err(io_error(path, "not a regular file"));
        }
        check_output_job_size(path, meta.len())?;
        let file = open_regular(path)?;
        let mut bytes = Vec::new();
        file.take(MAX_OUTPUT_JOB_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| io_error(path, e))?;
        check_output_job_size(path, bytes.len() as u64)?;
        String::from_utf8(bytes).map_err(|e| io_error(path, e))
    }
}

/// [`JobFileRead::read_text`] of the job file on disk.
fn read_text(path: &Path) -> Result<String, OutputJobError> {
    let file: &dyn JobFileRead = &DiskJobFile;
    file.read_text(path)
}

/// The text `found`, the bytes the document store read from `path`; refused
/// like [`JobFileRead::read_text`] when it is larger than an Export Job.
fn text_of(path: &Path, found: Vec<u8>) -> Result<String, OutputJobError> {
    check_output_job_size(path, found.len() as u64)?;
    String::from_utf8(found).map_err(|e| io_error(path, e))
}

/// Read the job file at `path`.
pub(crate) fn read_output_job(path: &Path) -> Result<OutputJob, OutputJobError> {
    parse_output_job(&read_text(path)?)
}

/// [`read_output_job`] with the fingerprint of the text read: the baseline
/// a save of the job's draft compares the file with (#3749).
pub(crate) fn read_output_job_hashed(
    path: &Path,
) -> Result<(OutputJob, ContentHash), OutputJobError> {
    let text = read_text(path)?;
    let job = parse_output_job(&text)?;
    Ok((job, ContentHash::of(text.as_bytes())))
}

/// Put the job at `path`, as another program would.
#[cfg(test)]
pub(crate) fn write_output_job(path: &Path, job: &OutputJob) -> Result<(), OutputJobError> {
    signex_types::atomic_io::atomic_write(path, encode_output_job(job)?.as_bytes())
        .map_err(|e| OutputJobError::Io(e.to_string()))
}

/// The file's bytes once `edit` changed the job `found` at `path`, and what
/// `edit` answers.
pub(crate) fn edited_job<T>(
    path: &Path,
    found: Vec<u8>,
    edit: impl FnOnce(&mut OutputJob) -> Result<T, String>,
) -> Result<(T, Vec<u8>), String> {
    let mut content = text_of(path, found)
        .and_then(|text| parse_output_job(&text))
        .map_err(|e| e.to_string())?;
    let answer = edit(&mut content)?;
    let text = encode_output_job(&content).map_err(|e| e.to_string())?;
    Ok((answer, text.into_bytes()))
}

/// The file's bytes with `record` in the history of the job `found` at
/// `path`, the rest of the file, comments too, as it is. A file whose newest
/// record is `record` already (a Save of the open draft that carries it
/// landed first) comes back as it is (`with_run_record`).
pub(crate) fn recorded_job(
    path: &Path,
    found: Vec<u8>,
    record: RunRecord,
) -> Result<Vec<u8>, String> {
    text_of(path, found)
        .and_then(|text| with_run_record(&text, record))
        .map(String::into_bytes)
        .map_err(|e| e.to_string())
}

/// What a run record's write found in the job file and left there: a save
/// of the job's draft takes the write for the app's own only when the file
/// held the save's baseline before it (#3749).
#[derive(Debug, Clone, Copy)]
pub(crate) struct RecordWrite {
    pub(crate) before: ContentHash,
    pub(crate) after: ContentHash,
}

#[cfg(test)]
#[path = "file_tests.rs"]
mod tests;
