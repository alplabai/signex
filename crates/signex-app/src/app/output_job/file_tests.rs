//! The Export Job file on disk: read back what is written, a missing file
//! refused, and a run record that leaves the rest of the file (#1299). Only
//! a regular file is read, never past the size an Export Job reads, and the
//! history record and a command's edit keep each other's change (#3247).

use signex_types::output_job::{
    JobOutput, MAX_OUTPUT_JOB_BYTES, OutputJob, OutputJobError, OutputKind, RunRecord, RunResult,
    RunTrigger,
};

use super::{JobFileLock, append_run_record, edit_output_job, read_output_job, write_output_job};

fn job() -> OutputJob {
    let mut png = JobOutput::new("Sheets PNG", OutputKind::SchematicPng);
    png.dpi = Some(150);
    OutputJob {
        folder: "out/rev-b".into(),
        variant: Some("Lite".into()),
        outputs: vec![
            JobOutput::new("Schematic PDF", OutputKind::SchematicPdf),
            png,
        ],
        ..OutputJob::default()
    }
}

fn record() -> RunRecord {
    RunRecord {
        started: "2026-11-18 14:07:00".into(),
        profile: None,
        variant: "Base".into(),
        trigger: RunTrigger::Manual,
        result: RunResult::Complete,
        outputs: 2,
        files: 3,
        warnings: 0,
        errors: 0,
        seconds: 3,
        folder: "out".into(),
        zip: None,
        stopped_at: None,
        reason: None,
        viewable: Vec::new(),
        warning_lines: Vec::new(),
        unknown: Default::default(),
    }
}

#[test]
fn the_file_is_written_atomically_and_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fab.snxout");
    assert!(matches!(read_output_job(&path), Err(OutputJobError::Io(_))));
    write_output_job(&path, &job()).unwrap();
    assert_eq!(read_output_job(&path).unwrap(), job());
}

#[test]
fn a_run_record_leaves_the_rest_of_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fab.snxout");
    write_output_job(&path, &job()).unwrap();
    append_run_record(&JobFileLock::default(), &path, record()).unwrap();
    let read = read_output_job(&path).unwrap();
    assert_eq!(read.history, vec![record()]);
    assert_eq!(read.outputs, job().outputs);
}

/// A record the file already holds as its newest is not added again: a
/// Save of the open draft that carries the record can land before the
/// record's own append (#3275).
#[test]
fn a_record_the_file_already_holds_as_its_newest_is_kept_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fab.snxout");
    let mut saved = job();
    saved.record_run(record());
    write_output_job(&path, &saved).unwrap();
    append_run_record(&JobFileLock::default(), &path, record()).unwrap();
    assert_eq!(read_output_job(&path).unwrap().history, vec![record()]);
    let mut later = record();
    later.started = "2026-11-18 14:09:00".into();
    append_run_record(&JobFileLock::default(), &path, later.clone()).unwrap();
    assert_eq!(
        read_output_job(&path).unwrap().history,
        vec![later, record()],
        "a new run is added"
    );
}

/// A job file that is a link (here to an endless device) or a named pipe
/// is refused before it is opened: the read neither grows without end nor
/// blocks (#3247).
#[cfg(unix)]
#[test]
fn a_job_file_that_is_a_link_or_a_pipe_is_refused_without_reading_it() {
    let dir = tempfile::tempdir().unwrap();
    let endless = dir.path().join("endless.snxout");
    std::os::unix::fs::symlink("/dev/zero", &endless).unwrap();
    let refused = read_output_job(&endless).unwrap_err().to_string();
    assert!(refused.contains("not a regular file"), "{refused}");

    let pipe = dir.path().join("pipe.snxout");
    let name = std::ffi::CString::new(pipe.to_string_lossy().as_bytes()).unwrap();
    // SAFETY: `name` is a valid NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
    let refused = read_output_job(&pipe).unwrap_err().to_string();
    assert!(refused.contains("not a regular file"), "{refused}");
}

/// The open itself judges what it opened: a path swapped for a pipe after
/// the check by name is opened without blocking and refused on its handle,
/// and a path swapped for a link is never followed (#3247).
#[cfg(unix)]
#[test]
fn the_open_refuses_a_pipe_on_its_handle_without_blocking_and_never_follows_a_link() {
    use super::open_regular;

    let dir = tempfile::tempdir().unwrap();
    let pipe = dir.path().join("pipe.snxout");
    let name = std::ffi::CString::new(pipe.to_string_lossy().as_bytes()).unwrap();
    // SAFETY: `name` is a valid NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
    // No writer: a blocking open would never return.
    let refused = open_regular(&pipe).unwrap_err().to_string();
    assert!(refused.contains("not a regular file"), "{refused}");

    let real = dir.path().join("real.snxout");
    write_output_job(&real, &job()).unwrap();
    let link = dir.path().join("link.snxout");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert!(open_regular(&link).is_err(), "a link is not followed");
    assert!(open_regular(&real).is_ok());
}

/// A job file larger than an Export Job reads is refused.
#[test]
fn a_job_file_larger_than_an_export_job_reads_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.snxout");
    let size = usize::try_from(MAX_OUTPUT_JOB_BYTES + 1).unwrap();
    std::fs::write(&path, vec![b'#'; size]).unwrap();
    assert!(matches!(read_output_job(&path), Err(OutputJobError::Io(_))));
}

/// A run's history record and a command's edit of the same file, at the
/// same time: the one that waits for the lock reads the other's change, so
/// both land (#3247).
#[test]
fn a_history_record_and_a_command_edit_keep_each_others_change() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fab.snxout");
    write_output_job(&path, &job()).unwrap();
    let lock = JobFileLock::default();
    let held = lock.hold();
    let recording = {
        let (lock, path) = (lock.clone(), path.clone());
        std::thread::spawn(move || append_run_record(&lock, &path, record()))
    };
    // Without the lock the record would read the file now, before the
    // edit below, and write the edit away.
    std::thread::sleep(std::time::Duration::from_millis(100));
    let mut edited = read_output_job(&path).unwrap();
    edited.variant = Some("Full".into());
    write_output_job(&path, &edited).unwrap();
    drop(held);
    recording.join().unwrap().unwrap();
    let read = read_output_job(&path).unwrap();
    assert_eq!(read.variant.as_deref(), Some("Full"), "the edit is kept");
    assert_eq!(read.history, vec![record()], "the record is kept");

    let answer = edit_output_job(&lock, &path, |job| {
        job.folder = "out/rev-c".into();
        Ok(job.history.len())
    });
    assert_eq!(answer, Ok(1));
    let read = read_output_job(&path).unwrap();
    assert_eq!(read.folder, "out/rev-c");
    assert_eq!(read.history, vec![record()]);
}
