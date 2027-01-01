//! Windows: a stopped converter takes what it started with it (#3134). The
//! fake converter is a PowerShell script that starts a long `ping`, writes
//! its process id, and sleeps; the Unix twins are in `run_tests.rs`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use signex_io::answer_inline;
use signex_library::ports::conformance::{foreign_converter_keeps_its_contract, scope_of};
use signex_library::ports::{ConverterFailure, ConverterRun, ForeignConverter};
use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};

use super::NativeConverter;
use crate::tests::key_in;

/// How long a cold PowerShell may take to start the converter's child on a
/// loaded test runner (Windows trunk run 46510836129 timed out at 30 s, a
/// run of #4156 at 90 s). Past it the start is reported as slow or stuck,
/// apart from a cancel that did not work.
const STARTED_WITHIN: Duration = Duration::from_secs(240);

/// The silence limit of the contract test's `cmd.exe` runs, which start no
/// child (90 s, as before #4156).
const CONTRACT_SILENCE: Duration = Duration::from_secs(90);

/// `path` as a single-quoted PowerShell string: a `'` in it is doubled.
fn quoted(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "''"))
}

/// The file the fake converter notes its steps in, next to `pid_file`.
fn steps_file(pid_file: &Path) -> PathBuf {
    pid_file.with_file_name("steps.txt")
}

/// The steps the fake converter noted, for a failure message.
fn steps(pid_file: &Path) -> String {
    std::fs::read_to_string(steps_file(pid_file)).map_or_else(
        |_| "none: PowerShell had not run the script".to_string(),
        |text| text.lines().collect::<Vec<_>>().join(", "),
    )
}

/// A run whose child `ping` runs for 30 s; its id goes to `pid_file`. Any
/// error stops the script at once, so a script that fails before the id is
/// written ends the run with its exit status and stderr. The id is written
/// to a file beside `pid_file` and moved into place, so the test never
/// reads it half written.
fn converter_with_child(dir: &Path, pid_file: &Path) -> ConverterRun {
    let script = dir.join("fake-converter.ps1");
    let body = format!(
        "$ErrorActionPreference = 'Stop'\n\
         Add-Content -LiteralPath {steps} -Value 'script running'\n\
         $child = Start-Process -FilePath ping.exe -ArgumentList '-n','30','127.0.0.1' \
         -WindowStyle Hidden -PassThru\n\
         Add-Content -LiteralPath {steps} -Value \"child $($child.Id) started\"\n\
         Set-Content -LiteralPath {written} -Value $child.Id -Encoding Ascii\n\
         Move-Item -LiteralPath {written} -Destination {pid} -Force\n\
         Start-Sleep -Seconds 30\n",
        steps = quoted(&steps_file(pid_file)),
        written = quoted(&pid_file.with_extension("tmp")),
        pid = quoted(pid_file)
    );
    std::fs::write(&script, body).unwrap();
    ConverterRun {
        output: key_in(dir, &["out"]),
        program: "powershell.exe".into(),
        args: [
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ]
        .into_iter()
        .map(Into::into)
        .chain([script.into_os_string()])
        .collect(),
        folder: dir.into(),
        // Longer than the wait for the child, so a slow start is not cut
        // short as a silent converter.
        silence: STARTED_WITHIN + Duration::from_secs(60),
        stdout_cap: 1 << 16,
        cancel: Arc::default(),
        lines: channel().0,
    }
}

/// What the wait for the converter's child saw.
enum Start {
    /// The child's id, once the converter wrote it.
    Child(u32),
    /// The run ended first: the caller reports the run's own result.
    RunEnded,
    /// Neither within [`STARTED_WITHIN`]: the converter still runs.
    StillRunning,
}

/// Wait for the converter's child, the end of the run, or the deadline.
fn child_pid(pid_file: &Path, run_ended: impl Fn() -> bool) -> Start {
    let deadline = Instant::now() + STARTED_WITHIN;
    loop {
        let read = std::fs::read_to_string(pid_file).ok();
        if let Some(pid) = read.and_then(|text| text.trim().parse().ok()) {
            return Start::Child(pid);
        }
        if run_ended() {
            return Start::RunEnded;
        }
        if Instant::now() >= deadline {
            return Start::StillRunning;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Whether process `pid` has ended within `bound`.
fn ended_within(pid: u32, bound: Duration) -> bool {
    // SAFETY: opening a process by id only for waiting on it.
    let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    if process.is_null() {
        return true;
    }
    let millis = u32::try_from(bound.as_millis()).unwrap_or(u32::MAX);
    // SAFETY: `process` was just opened and is closed once, right after.
    let waited = unsafe { WaitForSingleObject(process, millis) };
    // SAFETY: as above.
    unsafe { CloseHandle(process) };
    waited == WAIT_OBJECT_0
}

#[test]
fn the_native_converter_keeps_the_contract() {
    let dir = tempfile::tempdir().unwrap();
    let output = key_in(dir.path(), &["out"]);

    foreign_converter_keeps_its_contract(&NativeConverter, &output, &|cancel, lines| {
        ConverterRun {
            output: output.clone(),
            program: "cmd.exe".into(),
            args: vec!["/C".into(), "echo {}".into()],
            folder: dir.path().into(),
            silence: CONTRACT_SILENCE,
            stdout_cap: 1 << 16,
            cancel,
            lines,
        }
    });
}

#[test]
fn cancel_kills_what_the_converter_started() {
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("child.pid");
    let run = converter_with_child(dir.path(), &pid_file);
    let cancel = Arc::clone(&run.cancel);

    let (ended, pid) = std::thread::scope(|scope| {
        let handle = scope.spawn(|| {
            let scope = scope_of(&run.output);
            answer_inline(|reply| NativeConverter.convert(&scope, run, reply))
        });
        let pid = match child_pid(&pid_file, || handle.is_finished()) {
            Start::Child(pid) => pid,
            Start::RunEnded => {
                let ended = handle.join().unwrap();
                panic!(
                    "the run ended before the converter started its child: {ended:?}; \
                     script steps: {}",
                    steps(&pid_file)
                );
            }
            Start::StillRunning => {
                cancel.store(true, Ordering::Relaxed);
                let ended = handle.join().unwrap();
                panic!(
                    "the converter still ran after {STARTED_WITHIN:?} without starting its \
                     child (a slow or stuck start, not a cancel defect); script steps: {}; \
                     the run when cancelled: {ended:?}",
                    steps(&pid_file)
                );
            }
        };
        cancel.store(true, Ordering::Relaxed);
        (handle.join().unwrap(), pid)
    });

    assert_eq!(ended, Ok(Err(ConverterFailure::Cancelled)));
    assert!(
        ended_within(pid, Duration::from_secs(5)),
        "the converter's child was killed"
    );
}
