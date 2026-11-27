//! Linux confinement inside the worker, closed once Python and its
//! libraries are loaded: Landlock holds files to reading the project, the
//! runtime and the system libraries and writing the two cell folders; a
//! seccomp filter refuses starting a program and opening any socket. Each
//! is a second wall behind the audit hook. A kernel without Landlock runs
//! with the hook and the other limits only.

use std::collections::BTreeMap;
use std::path::PathBuf;

use landlock::{
    ABI, Access, AccessFs, Ruleset, RulesetAttr, RulesetCreatedAttr, path_beneath_rules,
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

fn restrict_files(request: &WorkerRequest) -> Result<(), String> {
    let abi = ABI::V3;
    let project = PathBuf::from(&request.roots.project);
    let mut read: Vec<PathBuf> = vec![project.clone()];
    read.extend(request.roots.read_only.iter().map(PathBuf::from));
    read.extend(
        SYSTEM_LIBRARIES
            .iter()
            .map(PathBuf::from)
            .filter(|path| path.exists()),
    );
    let write: Vec<PathBuf> = CELL_WRITE_FOLDERS
        .iter()
        .map(|folder| project.join(folder))
        .filter(|path| path.exists())
        .collect();
    let landlock = |error: landlock::RulesetError| format!("Landlock: {error}");
    Ruleset::default()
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
