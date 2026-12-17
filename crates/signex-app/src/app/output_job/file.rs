//! The Export Job file on disk (#1299): the host side of
//! `signex_types::output_job`, which takes and returns the file's text and
//! does no IO (#2431). Each call is blocking IO: the app runs it from a task.
//! A job file arrives with a cloned project, so its path is untrusted: only
//! a regular file is read, and never past the size an Export Job reads.

use std::io::Read as _;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use signex_types::output_job::{
    MAX_OUTPUT_JOB_BYTES, OutputJob, OutputJobError, RunRecord, check_output_job_size,
    encode_output_job, parse_output_job, with_run_record,
};

use crate::persist::ContentHash;

/// The session's lock on job-file edits: a run's history record and a
/// command's edit each read, change and write a job file, and one held at a
/// time keeps the other's change (#3247). The Model holds it; each task
/// takes a clone.
#[derive(Debug, Clone, Default)]
pub(crate) struct JobFileLock(Arc<Mutex<()>>);

impl JobFileLock {
    /// Hold the lock until the guard drops. A task that panicked while it
    /// held the lock wrote nothing half-way (each write is atomic), so the
    /// lock is taken again.
    pub(crate) fn hold(&self) -> MutexGuard<'_, ()> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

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

/// Write `text` to `path` crash-safely (temp, fsync, rename).
fn write_text(path: &Path, text: &str) -> Result<(), OutputJobError> {
    signex_types::atomic_io::atomic_write(path, text.as_bytes())
        .map_err(|e| OutputJobError::Io(e.to_string()))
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

/// Write the job to `path` atomically.
pub(crate) fn write_output_job(path: &Path, job: &OutputJob) -> Result<(), OutputJobError> {
    write_text(path, &encode_output_job(job)?)
}

/// Write the job as a new file at `path`, whole or not at all. `Ok(false)`
/// when something is there, a link included, which is never replaced
/// (#3750).
pub(crate) fn create_output_job(path: &Path, job: &OutputJob) -> Result<bool, OutputJobError> {
    let text = encode_output_job(job)?;
    match crate::io_ports::write_new(path, text.as_bytes(), true) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(OutputJobError::Io(e.to_string())),
    }
}

/// Read the job file at `path`, apply `edit` and write it back, all under
/// `lock`; what `edit` answers.
pub(crate) fn edit_output_job<T>(
    lock: &JobFileLock,
    path: &Path,
    edit: impl FnOnce(&mut OutputJob) -> Result<T, String>,
) -> Result<T, String> {
    let _held = lock.hold();
    let mut content = read_output_job(path).map_err(|e| e.to_string())?;
    let answer = edit(&mut content)?;
    write_output_job(path, &content).map_err(|e| e.to_string())?;
    Ok(answer)
}

/// Add `record` to the history of the job file at `path` under `lock`,
/// keeping the rest of the file, comments too, as it is on disk. A file
/// whose newest record is `record` already (a Save of the open draft that
/// carries it landed first) is written back as it is (`with_run_record`).
pub(crate) fn append_run_record(
    lock: &JobFileLock,
    path: &Path,
    record: RunRecord,
) -> Result<RecordWrite, OutputJobError> {
    let _held = lock.hold();
    let found = read_text(path)?;
    let text = with_run_record(&found, record)?;
    write_text(path, &text)?;
    Ok(RecordWrite {
        before: ContentHash::of(found.as_bytes()),
        after: ContentHash::of(text.as_bytes()),
    })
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
