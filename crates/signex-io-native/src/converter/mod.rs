//! `ForeignConverter` over a child process (`process.rs`): it is stopped
//! when the caller cancels it or it writes no line for the whole silence
//! limit, and everything it started ends with it.

#[cfg(windows)]
mod job;
mod lines;
mod process;

#[cfg(all(test, windows))]
mod job_tests;
#[cfg(all(test, unix))]
mod process_tests;
#[cfg(all(test, unix))]
mod run_tests;

use std::process::ExitStatus;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use signex_io::{EffectScope, Reply};
use signex_library::ports::{
    ConversionEnd, ConverterFailure, ConverterLine, ConverterRun, ForeignConverter,
};

use crate::library_store::reaches;
use process::{Polled, Running};

/// How often a run is checked for its exit, a cancel and silence.
const POLL: Duration = Duration::from_millis(50);

/// Runs each converter as a child process, inside the call.
#[derive(Debug, Clone, Copy, Default)]
pub struct NativeConverter;

impl ForeignConverter for NativeConverter {
    fn convert(
        &self,
        scope: &EffectScope,
        run: ConverterRun,
        reply: Reply<Result<ConversionEnd, ConverterFailure>>,
    ) {
        let ended = if reaches(scope, &run.output, true) {
            converted(&run)
        } else {
            Err(ConverterFailure::OutsideScope)
        };
        // Its lines end before the answer.
        drop(run);
        reply.send(ended);
    }
}

fn converted(run: &ConverterRun) -> Result<ConversionEnd, ConverterFailure> {
    if run.cancel.load(Ordering::Relaxed) {
        return Err(ConverterFailure::Cancelled);
    }
    let mut running =
        Running::spawn(run).map_err(|error| ConverterFailure::NotStarted(error.to_string()))?;
    let status = until_exit(&mut running, run).inspect_err(|_| running.stop())?;
    // What is still in the pipes is read for a bounded time; a process it
    // left holding them cannot hold the run.
    running.drain_after_exit(&mut |line| hand_over(run, line));
    running.kill_left_behind();
    Ok(ConversionEnd {
        code: status.code(),
        status: status.to_string(),
        stderr_tail: running.stderr_tail(),
        output_held: running.stdout_open(),
    })
}

/// Hand over the converter's lines until it exits, or say why it has to be
/// stopped.
fn until_exit(running: &mut Running, run: &ConverterRun) -> Result<ExitStatus, ConverterFailure> {
    let mut heard = Instant::now();
    loop {
        if let Polled::Line(line) = running.poll_line(POLL) {
            heard = Instant::now();
            hand_over(run, line);
        }
        if run.cancel.load(Ordering::Relaxed) {
            return Err(ConverterFailure::Cancelled);
        }
        let exited = running.try_wait();
        if let Some(status) = exited.map_err(|error| ConverterFailure::Lost(error.to_string()))? {
            return Ok(status);
        }
        if heard.elapsed() >= run.silence {
            return Err(ConverterFailure::Silent);
        }
    }
}

/// A caller that stopped listening still gets the answer.
fn hand_over(run: &ConverterRun, line: ConverterLine) {
    run.lines.send(line).ok();
}
