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

/// `READ_IMPLIES_EXEC`, the personality bit (`setarch -X`) that makes every
/// readable mapping executable without `PROT_EXEC` in the call.
const READ_IMPLIES_EXEC: libc::c_ulong = 0x0040_0000;

/// The threads the person's other processes may start between the count
/// and the cell's own thread starts (the app's run thread, a desktop's
/// churn) before the cell's next thread start fails: 192, so the worker
/// adds at most 64 + 192 tasks to the person's total (a few MiB of kernel
/// memory) and a busy session still leaves the cell its 64 threads.
const THREAD_MARGIN: u64 = 192;

pub(crate) fn close(request: &WorkerRequest) -> Result<(), WorkerProblem> {
    if is_privileged() {
        return Err(WorkerProblem::Privileged);
    }
    if read_implies_exec() {
        return Err(WorkerProblem::ReadImpliesExec);
    }
    let threads = settled_thread_count();
    if threads != Some(1) {
        let count = threads.and_then(|n| u64::try_from(n).ok()).unwrap_or(0);
        return Err(WorkerProblem::ThreadsLeft { count });
    }
    lower_cpu_limit(request.cpu_seconds);
    // Before Landlock: the count reads every process's /proc status.
    limit_tasks(person_tasks()?)?;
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

/// Whether this process runs with `READ_IMPLIES_EXEC`: then a readable
/// mapping is executable and seccomp's W^X rules do not hold.
fn read_implies_exec() -> bool {
    const QUERY: libc::c_ulong = 0xffff_ffff;
    // SAFETY: personality with 0xffffffff only returns the current one.
    let persona = unsafe { libc::personality(QUERY) };
    persona == -1 || libc::c_ulong::try_from(persona).unwrap_or(0) & READ_IMPLIES_EXEC != 0
}

/// The tasks (threads) of the person's real uid in all, from each
/// process's `/proc/<pid>/status`: what the kernel counts `RLIMIT_NPROC`
/// against when this process starts a thread.
fn person_tasks() -> Result<u64, WorkerProblem> {
    // SAFETY: getuid only reads the process's credentials.
    let uid = unsafe { libc::getuid() };
    let processes = std::fs::read_dir("/proc").map_err(|error| WorkerProblem::InsideWorker {
        why: format!("/proc: {error}"),
    })?;
    let statuses = processes
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .bytes()
                .all(|b| b.is_ascii_digit())
        })
        .filter_map(|entry| std::fs::read_to_string(entry.path().join("status")).ok());
    Ok(tasks_of(uid, statuses))
}

/// The `Threads:` of the statuses whose real `Uid:` is `uid`.
fn tasks_of(uid: libc::uid_t, statuses: impl Iterator<Item = String>) -> u64 {
    let field = |status: &str, name: &str| -> Option<u64> {
        let line = status.lines().find_map(|line| line.strip_prefix(name))?;
        line.split_whitespace().next()?.parse().ok()
    };
    statuses
        .filter(|status| field(status, "Uid:") == Some(u64::from(uid)))
        .filter_map(|status| field(&status, "Threads:"))
        .sum()
}

/// The `RLIMIT_NPROC` the worker closes with: the person's tasks now, the
/// cell's 64 threads and [`THREAD_MARGIN`], never above the hard limit it
/// has.
fn task_limit(tasks: u64, hard: u64) -> u64 {
    let cell = u64::from(signex_notebook::cell::MAX_CELL_THREADS);
    tasks
        .saturating_add(cell)
        .saturating_add(THREAD_MARGIN)
        .min(hard)
}

/// Hold the worker's thread starts to [`task_limit`] (soft = hard: the
/// cell cannot raise it again; lowering needs no right). The kernel checks
/// the person's total at each of this process's thread starts, so the app
/// and the person's other programs are not limited, only the worker's
/// growth (security review 5, major 1).
fn limit_tasks(tasks: u64) -> Result<(), WorkerProblem> {
    // SAFETY: getrlimit fills the struct; setrlimit reads it.
    let set = unsafe {
        let mut current: libc::rlimit = std::mem::zeroed();
        libc::getrlimit(libc::RLIMIT_NPROC, &raw mut current);
        let limit = task_limit(tasks, current.rlim_max);
        let lowered = libc::rlimit {
            rlim_cur: limit,
            rlim_max: limit,
        };
        libc::setrlimit(libc::RLIMIT_NPROC, &raw const lowered)
    };
    if set != 0 {
        return Err(WorkerProblem::InsideWorker {
            why: format!("RLIMIT_NPROC: {}", std::io::Error::last_os_error()),
        });
    }
    Ok(())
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

    /// Review 5, major 1: the count is the person's threads (the real uid,
    /// the first `Uid:` field), and the limit adds the cell's 64 and the
    /// margin, never above the hard limit there was.
    #[test]
    fn the_thread_limit_is_the_persons_tasks_and_the_cells_64() {
        let status = |uid: u32, threads: u64| {
            format!("Name:\tx\nUid:\t{uid}\t{uid}\t{uid}\t{uid}\nThreads:\t{threads}\n")
        };
        let statuses = [
            status(1000, 3),
            status(1000, 40),
            status(0, 500),
            // Effective 1000, real 0: the kernel counts it for uid 0.
            "Uid:\t0\t1000\t1000\t1000\nThreads:\t7\n".to_owned(),
            "Uid:\t1000\t1000\t1000\t1000\n".to_owned(),
        ];
        assert_eq!(tasks_of(1000, statuses.into_iter()), 43);
        assert_eq!(task_limit(43, u64::MAX), 43 + 64 + THREAD_MARGIN);
        assert_eq!(task_limit(43, 100), 100, "never above the hard limit");
        assert_eq!(task_limit(u64::MAX, u64::MAX), u64::MAX);
    }

    /// A thread that waits until its process ends.
    extern "C" fn waits(_: *mut libc::c_void) -> libc::c_int {
        loop {
            // SAFETY: ppoll on no descriptors with no time-out only waits.
            unsafe {
                libc::syscall(
                    libc::SYS_ppoll,
                    std::ptr::null::<u8>(),
                    0_usize,
                    std::ptr::null::<u8>(),
                    std::ptr::null::<u8>(),
                );
            }
        }
    }

    /// Review 5, major 1: under the limit the worker closes with, a raw
    /// `clone(CLONE_THREAD | CLONE_VM | CLONE_SIGHAND)` past the person's
    /// tasks + 64 + the margin fails with `EAGAIN`, so native code cannot
    /// use up the person's process limit. The bound is loose by 1024: the
    /// person's other processes start and end threads during the test.
    #[test]
    fn a_raw_thread_start_past_the_limit_fails_in_a_real_process() {
        // SAFETY: geteuid only reads the credentials.
        if unsafe { libc::geteuid() } == 0 {
            // The kernel does not hold root to RLIMIT_NPROC; the worker
            // refuses to run as root (`is_privileged`).
            eprintln!("skipped: root is not held to RLIMIT_NPROC");
            return;
        }
        const STACK: usize = 64 << 10;
        const BOUND: usize = 64 + THREAD_MARGIN as usize + 1024;
        let tasks = person_tasks().expect("the person's tasks");
        // SAFETY: getrlimit fills the struct.
        let hard = unsafe {
            let mut current: libc::rlimit = std::mem::zeroed();
            libc::getrlimit(libc::RLIMIT_NPROC, &raw mut current);
            current.rlim_max
        };
        let limit = task_limit(tasks, hard);
        let mut report = [0_i32; 2];
        // SAFETY: a pipe into a two-slot array; the stacks one mapping.
        let stacks = unsafe {
            assert_eq!(libc::pipe(report.as_mut_ptr()), 0);
            libc::mmap(
                std::ptr::null_mut(),
                STACK * BOUND,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_NORESERVE,
                -1,
                0,
            )
        };
        assert_ne!(stacks, libc::MAP_FAILED);
        // SAFETY: the child makes only system calls, writes its answer
        // and `_exit`s (which ends its threads too).
        let child = unsafe { libc::fork() };
        assert!(child >= 0, "fork");
        if child == 0 {
            // SAFETY: as above, in the child.
            unsafe {
                let lowered = libc::rlimit {
                    rlim_cur: limit,
                    rlim_max: limit,
                };
                let set = libc::setrlimit(libc::RLIMIT_NPROC, &raw const lowered) == 0;
                let flags = libc::CLONE_THREAD | libc::CLONE_VM | libc::CLONE_SIGHAND;
                let mut started = 0_u32;
                let mut error = 0_i32;
                for slot in 0..BOUND {
                    let top = stacks.cast::<u8>().add(STACK * (slot + 1)).cast();
                    if libc::clone(waits, top, flags, std::ptr::null_mut()) == -1 {
                        error = *libc::__errno_location();
                        break;
                    }
                    started += 1;
                }
                let mut raised = lowered;
                raised.rlim_max = limit.saturating_add(1);
                raised.rlim_cur = raised.rlim_max;
                let stays = libc::setrlimit(libc::RLIMIT_NPROC, &raw const raised) == -1;
                let answer = [
                    u32::from(set),
                    started,
                    error.unsigned_abs(),
                    u32::from(stays),
                ];
                libc::write(report[1], answer.as_ptr().cast(), 16);
                libc::_exit(0);
            }
        }
        // SAFETY: the parent's ends: read sixteen bytes, reap the child.
        let answer = unsafe {
            libc::close(report[1]);
            let mut answer = [0_u32; 4];
            let read = libc::read(report[0], answer.as_mut_ptr().cast(), 16);
            let mut status = 0;
            libc::waitpid(child, &raw mut status, 0);
            libc::munmap(stacks, STACK * BOUND);
            assert_eq!(read, 16, "the child answered (status {status})");
            answer
        };
        let [set, started, error, stays] = answer;
        assert_eq!(set, 1, "the limit was set");
        assert_eq!(
            i32::try_from(error).ok(),
            Some(libc::EAGAIN),
            "a thread start past the limit fails with EAGAIN (started {started} of {BOUND})"
        );
        assert_eq!(stays, 1, "the cell cannot raise the hard limit again");
    }
}
