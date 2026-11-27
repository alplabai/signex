//! The Python runtime of the Design Notebook cells (#2977, mockup row 200).
//!
//! Every cell runs in its own worker process of the installed runtime
//! (DECISIONS 2026-11-27, Q60): the app never loads Python. The worker
//! embeds CPython, runs the cell under the audit hook that asks
//! `signex_notebook::cell::SandboxPolicy`, and is killed when it runs past
//! its time limit or the person presses Esc. On top of the hook the worker
//! is confined by the OS where it can be (module `confine`): no second
//! process, a memory and CPU cap, and on Linux Landlock and seccomp inside the
//! worker.
//!
//! The security boundary is this crate, `signex_notebook::cell::sandbox`
//! and the worker (`crates/signex-cell-worker`), and nothing else;
//! `docs/NOTEBOOK_CELLS.md`, "Security boundary", says what each layer
//! stops and what it does not.

mod confine;
mod install;
mod limits;
mod process;
mod protocol;

pub use install::{
    InstallError, InstalledRuntime, RUNTIME_FOLDER, RUNTIME_MANIFEST, RuntimeManifest, RuntimePin,
    RuntimeProblem, install_from_archive, open_runtime, published_pin, verify_files,
};
pub use limits::CellLimits;
pub use process::{ProcessRunner, StopFlag};
pub use protocol::{WORKER_PROTOCOL, WorkerReply, WorkerRequest};
