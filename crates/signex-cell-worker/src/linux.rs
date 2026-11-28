//! Linux confinement inside the worker, closed once Python and its
//! libraries are loaded: Landlock holds files to reading the project, the
//! runtime and the system libraries and writing the two cell folders (no
//! device, FIFO, socket or link made there) and, where the kernel has it,
//! keeps signals inside the sandbox; then the seccomp allow-list
//! ([`crate::seccomp`]) leaves the cell only the system calls it needs.
//! Each is a second wall behind the audit hook, and they apply to every
//! thread.
//!
//! The worker does not run a cell under less: as root, with a second
//! thread, under a Landlock that does not enforce the rules in full, or
//! with a cell folder that resolves outside the project. What each rule
//! stops and why: `docs/NOTEBOOK_CELLS.md`, "Security boundary".

use std::path::{Path, PathBuf};

use landlock::{
    ABI, Access, AccessFs, BitFlags, Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetStatus,
    Scope, path_beneath_rules,
};
use signex_cell_runtime::WorkerRequest;
use signex_notebook::cell::{CELL_WRITE_FOLDERS, WorkerProblem};

/// The system library folders a library loaded late may need to read.
const SYSTEM_LIBRARIES: [&str; 5] = [
    "/lib",
    "/lib64",
    "/usr/lib",
    "/usr/lib64",
    "/usr/share/zoneinfo",
];

/// The Landlock ABI whose scopes keep signals inside the sandbox.
const SIGNAL_SCOPE_ABI: libc::c_long = 6;

pub(crate) fn close(request: &WorkerRequest) -> Result<(), WorkerProblem> {
    if is_privileged() {
        return Err(WorkerProblem::Privileged);
    }
    let threads = settled_thread_count();
    if threads != Some(1) {
        let count = threads.and_then(|n| u64::try_from(n).ok()).unwrap_or(0);
        return Err(WorkerProblem::ThreadsLeft { count });
    }
    lower_cpu_limit(request.cpu_seconds);
    restrict_files(request)?;
    crate::seccomp::restrict_syscalls().map_err(|why| WorkerProblem::InsideWorker { why })
}

/// From now on the cell has `seconds` of CPU (and one more before the
/// kernel's kill), counted from the CPU the start-up already used, never
/// past the limit the app set. 0 leaves that limit.
fn lower_cpu_limit(seconds: u32) {
    if seconds == 0 {
        return;
    }
    // SAFETY: getrusage and getrlimit fill the structs they are handed.
    let (used, current) = unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &raw mut usage);
        let mut current: libc::rlimit = std::mem::zeroed();
        libc::getrlimit(libc::RLIMIT_CPU, &raw mut current);
        let used = usage.ru_utime.tv_sec + usage.ru_stime.tv_sec + 1;
        (u64::try_from(used).unwrap_or(0), current)
    };
    let soft = used.saturating_add(u64::from(seconds)).saturating_add(1);
    let hard = soft.saturating_add(1).min(current.rlim_max);
    let limit = libc::rlimit {
        rlim_cur: soft.min(hard),
        rlim_max: hard,
    };
    // SAFETY: setrlimit reads the struct; lowering a limit needs no right.
    // If it fails the app's (higher) limit stands: never looser than set.
    unsafe {
        libc::setrlimit(libc::RLIMIT_CPU, &raw const limit);
    }
}

/// Root, or a process holding any effective capability (an ambient
/// `CAP_SYS_RESOURCE` raises its own limits): the limits do not hold it.
fn is_privileged() -> bool {
    // SAFETY: geteuid only reads the process's credentials.
    let root = unsafe { libc::geteuid() == 0 };
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    root || effective_capabilities(&status).is_none_or(|caps| caps != 0)
}

/// The `CapEff` mask of a `/proc/self/status` text; `None` when it is not
/// there, which is taken as privileged.
fn effective_capabilities(status: &str) -> Option<u64> {
    status
        .lines()
        .find_map(|line| line.strip_prefix("CapEff:"))
        .and_then(|mask| u64::from_str_radix(mask.trim(), 16).ok())
}

/// The threads of this process once a start-up thread the bridge joined
/// has left the kernel too: a joined thread can stay listed for a moment.
fn settled_thread_count() -> Option<usize> {
    const TRIES: u32 = 100;
    for _ in 1..TRIES {
        if thread_count() == Some(1) {
            return Some(1);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    thread_count()
}

/// The threads of this process, from `/proc/self/task`.
fn thread_count() -> Option<usize> {
    std::fs::read_dir("/proc/self/task")
        .ok()
        .map(|tasks| tasks.filter_map(Result::ok).count())
}

/// The cell folders that are there, each resolved and inside the resolved
/// project; an error names one that resolves outside it.
fn write_roots(project: &Path) -> Result<Vec<PathBuf>, WorkerProblem> {
    let inside = |why: String| WorkerProblem::InsideWorker { why };
    let real_project = std::fs::canonicalize(project)
        .map_err(|error| inside(format!("{}: {error}", project.display())))?;
    let mut roots = Vec::new();
    for folder in CELL_WRITE_FOLDERS {
        let path = project.join(folder);
        if std::fs::symlink_metadata(&path).is_err() {
            continue;
        }
        let real = std::fs::canonicalize(&path)
            .map_err(|error| inside(format!("{}: {error}", path.display())))?;
        if !real.starts_with(&real_project) || real != real_project.join(folder) {
            return Err(WorkerProblem::LinkedFolder {
                path: path.display().to_string(),
            });
        }
        roots.push(real);
    }
    Ok(roots)
}

/// What a cell may do in its two write folders: everything but make a
/// device, a FIFO, a socket or a link (security review 2, minor 4).
fn write_access(abi: ABI) -> BitFlags<AccessFs> {
    AccessFs::from_all(abi)
        & !(AccessFs::MakeChar
            | AccessFs::MakeBlock
            | AccessFs::MakeFifo
            | AccessFs::MakeSock
            | AccessFs::MakeSym)
}

/// The Landlock ABI of the running kernel, 0 without Landlock.
fn kernel_landlock_abi() -> libc::c_long {
    const VERSION: libc::c_uint = 1;
    // SAFETY: with a null attribute and the VERSION flag the call only
    // returns the ABI version (or an error) and makes nothing.
    let version = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            std::ptr::null::<libc::c_void>(),
            0_usize,
            VERSION,
        )
    };
    version.max(0)
}

fn restrict_files(request: &WorkerRequest) -> Result<(), WorkerProblem> {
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
    let landlock = |error: landlock::RulesetError| WorkerProblem::InsideWorker {
        why: format!("Landlock: {error}"),
    };
    let mut ruleset = Ruleset::default()
        .handle_access(AccessFs::from_all(abi))
        .map_err(landlock)?;
    // Signals stay inside the sandbox where the kernel can scope them;
    // seccomp leaves no signal call to another process on every kernel.
    if kernel_landlock_abi() >= SIGNAL_SCOPE_ABI {
        ruleset = ruleset.scope(Scope::Signal).map_err(landlock)?;
    }
    let status = ruleset
        .create()
        .map_err(landlock)?
        .add_rules(path_beneath_rules(&read, AccessFs::from_read(abi)))
        .map_err(landlock)?
        .add_rules(path_beneath_rules(&write, write_access(abi)))
        .map_err(landlock)?
        .restrict_self()
        .map_err(landlock)?;
    if status.ruleset != RulesetStatus::FullyEnforced || !status.no_new_privs {
        return Err(WorkerProblem::WeakLandlock);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_device_fifo_socket_or_link_is_made_in_the_write_folders() {
        let write = write_access(ABI::V3);
        for refused in [
            AccessFs::MakeChar,
            AccessFs::MakeBlock,
            AccessFs::MakeFifo,
            AccessFs::MakeSock,
            AccessFs::MakeSym,
        ] {
            assert!(!write.contains(refused), "{refused:?}");
        }
        assert!(write.contains(AccessFs::MakeReg) && write.contains(AccessFs::WriteFile));
    }

    #[test]
    fn a_process_with_any_capability_is_privileged() {
        assert_eq!(
            effective_capabilities("CapEff:\t0000000000000000\n"),
            Some(0)
        );
        assert_eq!(
            effective_capabilities("CapEff:\t0000000001000000\n"),
            Some(1 << 24)
        );
        assert_eq!(effective_capabilities("Name:\tx\n"), None);
    }
}
