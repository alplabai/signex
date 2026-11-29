//! The Python runtime of the Design Notebook cells (#2977, mockup row 200).
//!
//! Every cell runs in its own worker process of the installed runtime
//! (DECISIONS 2026-11-27, Q60): the app never loads Python. The worker
//! embeds CPython, runs the cell under the audit hook that asks
//! `signex_notebook::cell::SandboxPolicy`, and is killed when it runs past
//! its time limit or the person presses Esc. On top of the hook the worker
//! is confined by the OS (module `confine`): no second process, a memory,
//! CPU and file-size cap, and on Linux Landlock and seccomp inside the
//! worker. Cells run only where that OS layer holds files and network
//! ([`cells_run_here`]: Linux).
//!
//! The security boundary is this crate, `signex_notebook::cell::sandbox`
//! and the worker (`crates/signex-cell-worker`), and nothing else;
//! `docs/NOTEBOOK_CELLS.md`, "Security boundary", says what each layer
//! stops and what it does not.

mod confine;
mod folders;
mod helpers;
mod install;
mod limits;
mod process;
mod protocol;
mod sweep;

pub use confine::{cells_run_here, cells_run_on};
pub use folders::{
    CELL_FOLDERS, MAX_CHECKED_ENTRIES, hard_linked_file, is_link, linked_cell_folder,
    make_real_folder,
};
pub use helpers::notebook_helpers;
pub use install::{
    InstallError, InstalledRuntime, RUNTIME_FOLDER, RUNTIME_MANIFEST, RuntimeManifest, RuntimePin,
    RuntimeProblem, install_from_archive, open_runtime, published_pin, verify_files,
};
pub use limits::CellLimits;
pub use process::{ProcessRunner, StopFlag};
pub use protocol::{WORKER_PROTOCOL, WorkerReply, WorkerRequest};
