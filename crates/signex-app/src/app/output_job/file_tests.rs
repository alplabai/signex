//! The Export Job file on disk: read back what is written, a missing file
//! refused, and a run record that leaves the rest of the file (#1299). Only
//! a regular file is read, never past the size an Export Job reads, and the
//! history record and a command's edit keep each other's change (#3247).

use signex_types::output_job::{
    JobOutput, MAX_OUTPUT_JOB_BYTES, OutputJob, OutputJobError, OutputKind, RunRecord, RunResult,
    RunTrigger, parse_output_job,
};

use super::{edited_job, read_output_job, recorded_job, write_output_job};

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

/// Add `record` to the job file, as the store's edit does.
fn add_record(path: &std::path::Path, record: RunRecord) {
    let recorded = recorded_job(path, std::fs::read(path).unwrap(), record).unwrap();
    std::fs::write(path, recorded).unwrap();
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
    add_record(&path, record()).unwrap();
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
    add_record(&path, record()).unwrap();
    assert_eq!(read_output_job(&path).unwrap().history, vec![record()]);
    let mut later = record();
    later.started = "2026-11-18 14:09:00".into();
    add_record(&path, later.clone()).unwrap();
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

/// A run's history record and a command's edit are each made from what the
/// file holds then, so the one that waited keeps the other's change (#3247).
/// The two writes at the same time are in `store_tests`.
#[test]
fn a_history_record_and_a_command_edit_keep_each_others_change() {
    let path = std::path::Path::new("fab.snxout");
    let found = signex_types::output_job::encode_output_job(&job()).unwrap();
    let (answer, edited) = edited_job(path, found.into_bytes(), |job| {
        job.folder = "out/rev-c".into();
        Ok("told")
    })
    .unwrap();
    assert_eq!(answer, "told");
    let recorded = recorded_job(path, edited, record()).unwrap();
    let (_, both) = edited_job(path, recorded, |job| {
        job.variant = Some("Full".into());
        Ok(())
    })
    .unwrap();
    let read = parse_output_job(std::str::from_utf8(&both).unwrap()).unwrap();
    assert_eq!(read.folder, "out/rev-c");
    assert_eq!(read.variant.as_deref(), Some("Full"));
    assert_eq!(read.history, vec![record()]);
}
