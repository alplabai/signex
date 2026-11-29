//! The cell worker (DECISIONS 2026-11-27, Q60): started by the app for one
//! cell, already under its OS limits. It reads its `WorkerRequest` from
//! stdin, starts an isolated CPython from the runtime folder with the
//! sandbox audit hook already in, loads the libraries, closes the last OS
//! limits (Linux: Landlock and seccomp), runs the cell through the bridge
//! and writes one `WorkerReply` to stdout.
//!
//! What each layer stops: `docs/NOTEBOOK_CELLS.md`, "Security boundary".

mod hook;
#[cfg(target_os = "linux")]
mod linux;
mod paths;
mod python;
#[cfg(target_os = "linux")]
mod seccomp;

use std::io::{Read as _, Write as _};
use std::process::ExitCode;

use signex_cell_runtime::{WORKER_PROTOCOL, WorkerReply, WorkerRequest};
use signex_notebook::cell::{CellError, RunOutput, SandboxPolicy, WorkerProblem};

fn main() -> ExitCode {
    let output = match read_request() {
        Ok(request) => run(&request),
        Err(why) => worker_error(why),
    };
    let reply = WorkerReply {
        protocol: WORKER_PROTOCOL,
        output,
    };
    let mut stdout = std::io::stdout().lock();
    let written = serde_json::to_writer(&mut stdout, &reply)
        .map_err(std::io::Error::from)
        .and_then(|()| stdout.flush());
    if written.is_err() {
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn read_request() -> Result<WorkerRequest, String> {
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .read_to_end(&mut bytes)
        .map_err(|error| format!("the cell did not arrive: {error}"))?;
    let request: WorkerRequest = serde_json::from_slice(&bytes)
        .map_err(|error| format!("the cell could not be read: {error}"))?;
    if request.protocol != WORKER_PROTOCOL {
        return Err(format!(
            "the app speaks protocol {}, this worker {WORKER_PROTOCOL}",
            request.protocol
        ));
    }
    Ok(request)
}

fn run(request: &WorkerRequest) -> RunOutput {
    hook::set_policy(SandboxPolicy::from_roots(&request.roots));
    let home = match paths::python_home() {
        Ok(home) => home,
        Err(why) => return worker_error(why),
    };
    if let Err(why) = python::start(&home) {
        return worker_error(why);
    }
    python::run_cell(request, close_os).unwrap_or_else(worker_problem)
}

/// Python and the libraries are loaded: from here no new program and no
/// network socket, whatever the cell does.
#[cfg(target_os = "linux")]
fn close_os(request: &WorkerRequest) -> Result<(), WorkerProblem> {
    linux::close(request)
}

/// Elsewhere the app's limits on the process are the OS layer.
#[cfg(not(target_os = "linux"))]
fn close_os(_request: &WorkerRequest) -> Result<(), WorkerProblem> {
    Ok(())
}

fn worker_error(why: String) -> RunOutput {
    worker_problem(WorkerProblem::InsideWorker { why })
}

fn worker_problem(problem: WorkerProblem) -> RunOutput {
    RunOutput {
        error: Some(CellError::Worker { problem }),
        ..RunOutput::default()
    }
}
