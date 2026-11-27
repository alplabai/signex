//! Linux confinement inside the worker, closed once Python and its
//! libraries are loaded: Landlock holds files to reading the project, the
//! runtime and the system libraries and writing the two cell folders; a
//! seccomp filter refuses starting a program, opening any socket and
//! io_uring (whose requests pass no syscall filter). Each is a second wall
//! behind the audit hook.
//!
//! The worker does not run a cell under less: a kernel whose Landlock
//! enforces the rules only in part or not at all, or a cell folder that
//! resolves outside the project (a link a received project brought), ends
//! the run with the reason (security review 2026-11-27, minor 3).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use landlock::{
    ABI, Access, AccessFs, Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetStatus,
    path_beneath_rules,
};
use seccompiler::{BpfProgram, SeccompAction, SeccompFilter, TargetArch};
use signex_cell_runtime::WorkerRequest;
use signex_notebook::cell::CELL_WRITE_FOLDERS;

/// The system library folders a library loaded late may need to read.
const SYSTEM_LIBRARIES: [&str; 5] = [
    "/lib",
    "/lib64",
    "/usr/lib",
    "/usr/lib64",
    "/usr/share/zoneinfo",
];

pub(crate) fn close(request: &WorkerRequest) -> Result<(), String> {
    restrict_files(request)?;
    restrict_syscalls()
}

/// The cell folders that are there, each resolved and inside the resolved
/// project; an error names one that resolves outside it.
fn write_roots(project: &Path) -> Result<Vec<PathBuf>, String> {
    let real_project = std::fs::canonicalize(project)
        .map_err(|error| format!("the project folder cannot be read: {error}"))?;
    let mut roots = Vec::new();
    for folder in CELL_WRITE_FOLDERS {
        let path = project.join(folder);
        if std::fs::symlink_metadata(&path).is_err() {
            continue;
        }
        let real =
            std::fs::canonicalize(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        if !real.starts_with(&real_project) || real != real_project.join(folder) {
            return Err(format!(
                "{} leads outside the project folder; cells do not run",
                path.display()
            ));
        }
        roots.push(real);
    }
    Ok(roots)
}

fn restrict_files(request: &WorkerRequest) -> Result<(), String> {
    let abi = ABI::V3;
    let project = PathBuf::from(&request.roots.project);
    let write = write_roots(&project)?;
    let mut read: Vec<PathBuf> = vec![project];
    read.extend(request.roots.read_only.iter().map(PathBuf::from));
    read.extend(
        SYSTEM_LIBRARIES
            .iter()
            .map(PathBuf::from)
            .filter(|path| path.exists()),
    );
    let landlock = |error: landlock::RulesetError| format!("Landlock: {error}");
    let status = Ruleset::default()
        .handle_access(AccessFs::from_all(abi))
        .map_err(landlock)?
        .create()
        .map_err(landlock)?
        .add_rules(path_beneath_rules(&read, AccessFs::from_read(abi)))
        .map_err(landlock)?
        .add_rules(path_beneath_rules(&write, AccessFs::from_all(abi)))
        .map_err(landlock)?
        .restrict_self()
        .map_err(landlock)?;
    if status.ruleset != RulesetStatus::FullyEnforced || !status.no_new_privs {
        return Err(
            "this kernel's Landlock does not hold the cell's files in full (it needs \
             Landlock ABI 3, Linux 6.2 or later); cells do not run"
                .to_string(),
        );
    }
    Ok(())
}

fn restrict_syscalls() -> Result<(), String> {
    let seccomp = |error: seccompiler::Error| format!("seccomp: {error}");
    let arch = TargetArch::try_from(std::env::consts::ARCH)
        .map_err(|error| format!("seccomp: {error}"))?;
    // An empty rule list refuses the call whatever its arguments.
    let rules: BTreeMap<i64, Vec<seccompiler::SeccompRule>> = [
        libc::SYS_execve,
        libc::SYS_execveat,
        libc::SYS_socket,
        libc::SYS_connect,
        libc::SYS_io_uring_setup,
        libc::SYS_io_uring_enter,
        libc::SYS_io_uring_register,
    ]
    .into_iter()
    .map(|call| (call, Vec::new()))
    .collect();
    let filter = SeccompFilter::new(
        rules,
        SeccompAction::Allow,
        SeccompAction::Errno(libc::EACCES as u32),
        arch,
    )
    .map_err(|error| format!("seccomp: {error}"))?;
    let program: BpfProgram = filter
        .try_into()
        .map_err(|error: seccompiler::BackendError| format!("seccomp: {error}"))?;
    seccompiler::apply_filter(&program).map_err(seccomp)?;
    Ok(())
}
