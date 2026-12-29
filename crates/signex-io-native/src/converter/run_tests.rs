//! The native converter keeps the port's contract, and nothing it started
//! outlives a run, however the run ends. The fake converters are `/bin/sh`
//! scripts; the Windows twins are in `job_tests.rs`.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use signex_io::answer_inline;
use signex_library::ports::conformance::{foreign_converter_keeps_its_contract, scope_of};
use signex_library::ports::{
    ConversionEnd, ConverterFailure, ConverterLine, ConverterRun, ForeignConverter,
};

use super::NativeConverter;
use crate::tests::key_in;

/// A run of the shell script `body` that may write in `dir`.
pub(super) fn sh(dir: &Path, body: &str, lines: Sender<ConverterLine>) -> ConverterRun {
    ConverterRun {
        output: key_in(dir, &["out"]),
        program: "/bin/sh".into(),
        args: vec!["-c".into(), body.into()],
        folder: dir.into(),
        silence: Duration::from_secs(20),
        stdout_cap: 1 << 16,
        cancel: Arc::default(),
        lines,
    }
}

fn convert(run: ConverterRun) -> Result<ConversionEnd, ConverterFailure> {
    let scope = scope_of(&run.output);
    answer_inline(|reply| NativeConverter.convert(&scope, run, reply)).expect("answered inline")
}

/// The pid the script printed as its first line.
fn pid_in(heard: &Receiver<ConverterLine>) -> libc::pid_t {
    match heard.recv_timeout(Duration::from_secs(10)) {
        Ok(ConverterLine::Text(pid)) => pid.trim().parse().expect("a pid"),
        other => panic!("{other:?}"),
    }
}

/// Whether process `pid` ends within a few seconds.
fn ends(pid: libc::pid_t) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    // SAFETY: signal 0 only asks whether the process is there.
    while unsafe { libc::kill(pid, 0) } == 0 {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

#[test]
fn the_native_converter_keeps_the_contract() {
    let dir = tempfile::tempdir().unwrap();
    let output = key_in(dir.path(), &["out"]);

    foreign_converter_keeps_its_contract(&NativeConverter, &output, &|cancel, lines| {
        ConverterRun {
            cancel,
            ..sh(dir.path(), "echo '{}'\n", lines)
        }
    });
}

#[test]
fn a_program_that_is_not_there_is_not_started() {
    let dir = tempfile::tempdir().unwrap();
    let run = ConverterRun {
        program: dir.path().join("missing"),
        ..sh(dir.path(), "", channel().0)
    };
    assert!(matches!(convert(run), Err(ConverterFailure::NotStarted(_))));
}

#[test]
fn a_cancel_ends_the_converter_and_what_it_started() {
    let dir = tempfile::tempdir().unwrap();
    let (lines, heard) = channel();
    let run = sh(dir.path(), "sleep 30 &\necho $!\nwait\n", lines);
    let cancel = Arc::clone(&run.cancel);
    let started = Instant::now();

    let (ended, pid) = std::thread::scope(|scope| {
        let ended = scope.spawn(|| convert(run));
        let pid = pid_in(&heard);
        cancel.store(true, Ordering::Relaxed);
        (ended.join().unwrap(), pid)
    });

    assert_eq!(ended, Err(ConverterFailure::Cancelled));
    assert!(started.elapsed() < Duration::from_secs(10));
    assert!(ends(pid), "the converter's child was killed");
}

/// Also one that ignores the signals it can.
#[test]
fn silence_ends_the_converter_and_what_it_started() {
    let dir = tempfile::tempdir().unwrap();
    let (lines, heard) = channel();
    let body = "trap '' TERM INT HUP\nsleep 30 &\necho $!\nwhile :; do sleep 0.1; done\n";
    let run = ConverterRun {
        silence: Duration::from_secs(1),
        ..sh(dir.path(), body, lines)
    };

    assert_eq!(convert(run), Err(ConverterFailure::Silent));
    assert!(ends(pid_in(&heard)), "the converter's child was killed");
}

/// A run that ended by itself takes what it left in the background along,
/// whether or not that held its output.
#[test]
fn nothing_a_finished_converter_left_running_outlives_the_run() {
    let dir = tempfile::tempdir().unwrap();
    for (redirect, output_held) in [("> /dev/null 2>&1", false), ("", true)] {
        let (lines, heard) = channel();
        let body = format!("sleep 30 {redirect} &\necho $!\nexit 0\n");

        let ended = convert(sh(dir.path(), &body, lines)).expect("it ends by itself");

        assert_eq!((ended.code, ended.output_held), (Some(0), output_held));
        assert!(ends(pid_in(&heard)), "{redirect}");
    }
}

/// What the import's messages quote: the system's words for the end, and
/// the end of the error output.
#[test]
fn an_end_carries_its_status_and_error_output() {
    let dir = tempfile::tempdir().unwrap();
    let crashed = convert(sh(dir.path(), "echo oops >&2\nexit 101\n", channel().0)).unwrap();
    assert_eq!(crashed.code, Some(101));
    assert_eq!(crashed.status, "exit status: 101");
    assert_eq!(crashed.stderr_tail, "oops\n");

    let killed = convert(sh(dir.path(), "kill -9 $$\n", channel().0)).unwrap();
    assert_eq!(killed.code, None);
    assert!(killed.status.starts_with("signal: 9"), "{}", killed.status);
}
