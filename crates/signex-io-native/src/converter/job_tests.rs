//! Windows: a stopped converter takes what it started with it (#3134). The
//! fake converter is a PowerShell script that starts a long `ping`, writes
//! its process id, and sleeps; the Unix twins are in `run_tests.rs`.

use std::path::Path;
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
/// loaded test runner (Windows trunk run 46510836129 timed out at 30 s).
const STARTED_WITHIN: Duration = Duration::from_secs(90);

/// A run whose child `ping` runs for 30 s; its id goes to `pid_file`.
fn converter_with_child(dir: &Path, pid_file: &Path) -> ConverterRun {
    let script = dir.join("fake-converter.ps1");
    let body = format!(
        "$child = Start-Process -FilePath ping.exe -ArgumentList '-n','30','127.0.0.1' \
         -WindowStyle Hidden -PassThru\n\
         Set-Content -LiteralPath '{}' -Value $child.Id -Encoding Ascii\n\
         Start-Sleep -Seconds 30\n",
        pid_file.display()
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
        silence: Duration::from_secs(120),
        stdout_cap: 1 << 16,
        cancel: Arc::default(),
        lines: channel().0,
    }
}

/// The child's id once the converter has written it.
/// `None` when the run ended first: the caller then reports the run's own
/// result instead of waiting out the deadline.
fn child_pid(pid_file: &Path, run_ended: impl Fn() -> bool) -> Option<u32> {
    let deadline = Instant::now() + STARTED_WITHIN;
    loop {
        let read = std::fs::read_to_string(pid_file).ok();
        if let Some(pid) = read.and_then(|text| text.trim().parse().ok()) {
            return Some(pid);
        }
        if run_ended() {
            return None;
        }
        assert!(
            Instant::now() < deadline,
            "the converter never started its child"
        );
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
            silence: STARTED_WITHIN,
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
        let Some(pid) = child_pid(&pid_file, || handle.is_finished()) else {
            let ended = handle.join().unwrap();
            panic!("the run ended before the converter started its child: {ended:?}");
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
