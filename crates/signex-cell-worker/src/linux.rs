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
    // Before Landlock: the count reads every process's /proc status, and
    // only counts right where /proc shows every task of the uid.
    if tasks_hidden(&namespace("pid"), &namespace("user")) {
        return Err(WorkerProblem::HiddenTasks);
    }
    limit_tasks(person_tasks()?)?;
    let read_only: Vec<PathBuf> = request.roots.read_only.iter().map(PathBuf::from).collect();
    // A file in a write folder with another name lets a write past
    // Landlock, which holds paths: no cell runs (the app checked too).
    signex_cell_runtime::hard_linked_file(Path::new(&request.roots.project))?;
    restrict_files(Path::new(&request.roots.project), &read_only)?;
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

/// The kernel's fixed inode numbers of the first PID and user namespaces
/// (`PROC_PID_INIT_INO`, `PROC_USER_INIT_INO`).
const INITIAL_PID_NAMESPACE: &str = "pid:[4026531836]";
const INITIAL_USER_NAMESPACE: &str = "user:[4026531837]";

/// The `/proc/self/ns/<kind>` link of this process (empty if unreadable).
fn namespace(kind: &str) -> String {
    std::fs::read_link(format!("/proc/self/ns/{kind}"))
        .map(|link| link.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Whether `/proc` may hide tasks the kernel counts against the uid: in a
/// PID namespace of its own (a container) but the first user namespace
/// (Docker `--user 1000` without user namespaces), the kernel counts every
/// task of the uid on the host while `/proc` shows the container's; the
/// count would be too low and the cell left with no threads. An unreadable
/// link counts as hidden (review 6, minor C).
fn tasks_hidden(pid: &str, user: &str) -> bool {
    pid != INITIAL_PID_NAMESPACE && (user == INITIAL_USER_NAMESPACE || user.is_empty())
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

/// The most `RLIMIT_NPROC` may be: the lower of its soft and hard limit.
fn ceiling(current: &libc::rlimit) -> u64 {
    current.rlim_cur.min(current.rlim_max)
}

/// The `RLIMIT_NPROC` the worker closes with: the person's tasks now, the
/// cell's 64 threads and [`THREAD_MARGIN`], never above `ceiling`, the
/// lower of the soft and hard limit it has: the app runs under that soft
/// limit, so a worker past it would make the app's own thread starts fail
/// (review 6, minor A).
fn task_limit(tasks: u64, ceiling: u64) -> u64 {
    let cell = u64::from(signex_notebook::cell::MAX_CELL_THREADS);
    tasks
        .saturating_add(cell)
        .saturating_add(THREAD_MARGIN)
        .min(ceiling)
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
        let limit = task_limit(tasks, ceiling(&current));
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

/// Landlock for the rest of the process: read `project`, `read_only` and
/// the system libraries; write only the cell folders that are there
/// ([`write_roots`]: `notebook/cell-output/` and `.signex/cells/`, so
/// never the notebook, a chapter or an attachment).
fn restrict_files(project: &Path, read_only: &[PathBuf]) -> Result<(), WorkerProblem> {
    let abi = ABI::V3;
    let project = project.to_path_buf();
    let write = write_roots(&project)?;
    let mut read: Vec<PathBuf> = vec![project];
    read.extend(read_only.iter().cloned());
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
        // Review 6, minor A: `ulimit -Su 100` under a higher hard limit:
        // the ceiling is the soft limit, which the app runs under.
        let held = libc::rlimit {
            rlim_cur: 100,
            rlim_max: 60_000,
        };
        assert_eq!(ceiling(&held), 100);
        assert_eq!(
            task_limit(43, ceiling(&held)),
            100,
            "never above the soft limit"
        );
        assert_eq!(task_limit(u64::MAX, u64::MAX), u64::MAX);
    }

    /// Review 6, minor C: a container's PID namespace without its own user
    /// namespace hides tasks the kernel counts, so no cell runs there; the
    /// host's namespaces, and a container with its own user namespace
    /// (Flatpak, rootless Podman), are fine.
    #[test]
    fn a_container_without_its_own_user_namespace_hides_tasks() {
        let host_pid = INITIAL_PID_NAMESPACE;
        let host_user = INITIAL_USER_NAMESPACE;
        let other_pid = "pid:[4026532201]";
        let other_user = "user:[4026532202]";
        assert!(!tasks_hidden(host_pid, host_user));
        assert!(tasks_hidden(other_pid, host_user), "Docker --user 1000");
        assert!(
            !tasks_hidden(other_pid, other_user),
            "Flatpak, rootless Podman"
        );
        assert!(
            tasks_hidden("", host_user),
            "an unreadable link fails closed"
        );
        assert!(
            tasks_hidden(other_pid, ""),
            "an unreadable link fails closed"
        );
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
        if tasks_hidden(&namespace("pid"), &namespace("user")) {
            // The worker refuses to run here (`HiddenTasks`): the count
            // would miss the host's tasks.
            eprintln!("skipped: /proc does not show every task of the uid");
            return;
        }
        const STACK: usize = 64 << 10;
        const BOUND: usize = 64 + THREAD_MARGIN as usize + 1024;
        let tasks = person_tasks().expect("the person's tasks");
        // SAFETY: getrlimit fills the struct.
        let ceiling = unsafe {
            let mut current: libc::rlimit = std::mem::zeroed();
            libc::getrlimit(libc::RLIMIT_NPROC, &raw mut current);
            ceiling(&current)
        };
        let limit = task_limit(tasks, ceiling);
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
            // SAFETY: as above, in the child; `limit_tasks` allocates only
            // on its error path.
            unsafe {
                let set = limit_tasks(tasks).is_ok();
                let mut lowered: libc::rlimit = std::mem::zeroed();
                libc::getrlimit(libc::RLIMIT_NPROC, &raw mut lowered);
                let held = lowered.rlim_cur == limit && lowered.rlim_max == limit;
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
                    u32::from(set && held),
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
        assert_eq!(set, 1, "limit_tasks set soft = hard = {limit}");
        assert!(
            started >= signex_notebook::cell::MAX_CELL_THREADS,
            "the cell keeps its 64 threads (started {started})"
        );
        assert_eq!(
            i32::try_from(error).ok(),
            Some(libc::EAGAIN),
            "a thread start past the limit fails with EAGAIN (started {started} of {BOUND})"
        );
        assert_eq!(stays, 1, "the cell cannot raise the hard limit again");
    }

    /// A folder of this test's own under the system's temporary folder,
    /// removed when dropped (the worker has no `tempfile`).
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("signex-cell-worker-{name}-{}", std::process::id()));
            let _gone = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Scratch(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _gone = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Caner, 2026-11-28 (closing review 4, majors 2 and 5): under the
    /// worker's Landlock, in a real process (a forked child of this test),
    /// the notebook, a chapter and an attachment cannot be overwritten,
    /// truncated or removed, no file is made in `notebook/` and
    /// `notebook/chapters` cannot be renamed, whatever the cell's code (the
    /// hook is not in this process at all); `notebook/cell-output/` takes a
    /// new file, and the notebook still reads.
    #[test]
    fn the_notebook_is_read_only_to_a_cell_at_the_os() {
        if kernel_landlock_abi() < 3 {
            // The worker runs no cell here (`WeakLandlock`).
            eprintln!("skipped: this kernel has no Landlock ABI 3");
            return;
        }
        let dir = Scratch::new("read-only");
        let project = std::fs::canonicalize(&dir.0).unwrap();
        for folder in [
            "notebook/chapters",
            "notebook/attachments",
            "notebook/cell-output",
        ] {
            std::fs::create_dir_all(project.join(folder)).unwrap();
        }
        std::fs::create_dir_all(project.join(".signex/cells")).unwrap();
        let files = [
            "notebook/design.snxnbk",
            "notebook/chapters/power.typ",
            "notebook/attachments/scope.csv",
        ];
        for file in files {
            std::fs::write(project.join(file), "kept\n").unwrap();
        }
        let path = |relative: &str| {
            std::ffi::CString::new(project.join(relative).to_string_lossy().into_owned()).unwrap()
        };
        let [notebook, chapter, attachment] = files.map(&path);
        let new_in_notebook = path("notebook/new.csv");
        let chapters = path("notebook/chapters");
        let renamed = path("notebook/zz");
        let output = path("notebook/cell-output/ripple.csv");
        let moved_out = path("notebook/ripple.csv");
        let mut report = [0_i32; 2];
        // SAFETY: a pipe of two descriptors into a two-slot array.
        assert_eq!(unsafe { libc::pipe(report.as_mut_ptr()) }, 0);
        // SAFETY: the child sets Landlock, makes system calls, writes its
        // answer and `_exit`s.
        let child = unsafe { libc::fork() };
        assert!(child >= 0, "fork");
        if child == 0 {
            // SAFETY: as above, in the child; every path is a C string.
            unsafe {
                if restrict_files(&project, &[]).is_err() {
                    libc::_exit(100);
                }
                let errno = || *libc::__errno_location();
                let refused = |result: libc::c_int| {
                    result == -1 && matches!(errno(), libc::EACCES | libc::EXDEV)
                };
                let write = libc::O_WRONLY | libc::O_TRUNC;
                let mut passed = 0_u32;
                let mut bit = 0_u32;
                let mut mark = |ok: bool| {
                    if ok {
                        passed |= 1 << bit;
                    }
                    bit += 1;
                };
                for file in [&notebook, &chapter, &attachment] {
                    mark(refused(libc::open(file.as_ptr(), write)));
                    mark(refused(libc::unlink(file.as_ptr())));
                }
                let create = libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL;
                mark(refused(libc::open(new_in_notebook.as_ptr(), create, 0o600)));
                mark(refused(libc::rename(chapters.as_ptr(), renamed.as_ptr())));
                let made = libc::open(output.as_ptr(), create, 0o600);
                mark(made >= 0 && libc::write(made, b"t,v\n".as_ptr().cast(), 4) == 4);
                mark(refused(libc::rename(output.as_ptr(), moved_out.as_ptr())));
                let read = libc::open(notebook.as_ptr(), libc::O_RDONLY);
                mark(read >= 0);
                libc::write(report[1], (&raw const passed).cast(), 4);
                libc::_exit(0);
            }
        }
        // SAFETY: the parent's ends: read four bytes, reap the child.
        let passed = unsafe {
            libc::close(report[1]);
            let mut passed = 0_u32;
            let read = libc::read(report[0], (&raw mut passed).cast(), 4);
            let mut status = 0;
            libc::waitpid(child, &raw mut status, 0);
            assert_eq!(read, 4, "the child answered (status {status})");
            passed
        };
        let names = [
            "the notebook not overwritten",
            "the notebook not removed",
            "a chapter not overwritten",
            "a chapter not removed",
            "an attachment not overwritten",
            "an attachment not removed",
            "no new file in notebook/",
            "notebook/chapters not renamed",
            "a new file in notebook/cell-output/",
            "no file moved out of notebook/cell-output/",
            "the notebook still reads",
        ];
        for (bit, name) in names.iter().enumerate() {
            assert!(passed & (1 << bit) != 0, "{name} (passed {passed:#x})");
        }
        for file in files {
            assert_eq!(
                std::fs::read_to_string(project.join(file)).unwrap(),
                "kept\n"
            );
        }
        assert!(project.join("notebook/chapters").is_dir());
        assert!(project.join("notebook/cell-output/ripple.csv").exists());
    }

    /// Review of the 2026-11-28 rulings, M1: Landlock holds paths, so a
    /// hard link a received project brought into `notebook/cell-output/`
    /// (to the notebook) is written through under the worker's Landlock, in
    /// a real process: the reason the worker, like the app, runs no cell
    /// while one is there (`HardLinkedFile`, checked before Landlock).
    #[test]
    fn a_hard_link_into_the_notebook_is_refused_before_landlock() {
        if kernel_landlock_abi() < 3 {
            eprintln!("skipped: this kernel has no Landlock ABI 3");
            return;
        }
        let dir = Scratch::new("hard-link");
        let project = std::fs::canonicalize(&dir.0).unwrap();
        std::fs::create_dir_all(project.join("notebook/cell-output")).unwrap();
        let notebook = project.join("notebook/design.snxnbk");
        std::fs::write(&notebook, "kept\n").unwrap();
        let planted = project.join("notebook/cell-output/planted.csv");
        std::fs::hard_link(&notebook, &planted).unwrap();
        assert_eq!(
            signex_cell_runtime::hard_linked_file(&project),
            Err(WorkerProblem::HardLinkedFile {
                path: planted.display().to_string()
            }),
            "the worker's check before Landlock"
        );
        let through = std::ffi::CString::new(planted.to_string_lossy().into_owned()).unwrap();
        let mut report = [0_i32; 2];
        // SAFETY: a pipe of two descriptors into a two-slot array.
        assert_eq!(unsafe { libc::pipe(report.as_mut_ptr()) }, 0);
        // SAFETY: the child sets Landlock, makes system calls, writes its
        // answer and `_exit`s.
        let child = unsafe { libc::fork() };
        assert!(child >= 0, "fork");
        if child == 0 {
            // SAFETY: as above, in the child.
            unsafe {
                if restrict_files(&project, &[]).is_err() {
                    libc::_exit(100);
                }
                let fd = libc::open(through.as_ptr(), libc::O_WRONLY | libc::O_TRUNC);
                let wrote = fd >= 0 && libc::write(fd, b"gone\n".as_ptr().cast(), 5) == 5;
                let answer = u32::from(wrote);
                libc::write(report[1], (&raw const answer).cast(), 4);
                libc::_exit(0);
            }
        }
        // SAFETY: the parent's ends: read four bytes, reap the child.
        let wrote = unsafe {
            libc::close(report[1]);
            let mut answer = 0_u32;
            let read = libc::read(report[0], (&raw mut answer).cast(), 4);
            let mut status = 0;
            libc::waitpid(child, &raw mut status, 0);
            assert_eq!(read, 4, "the child answered (status {status})");
            answer
        };
        assert_eq!(wrote, 1, "Landlock alone does not see the other name");
        assert_eq!(
            std::fs::read_to_string(&notebook).unwrap(),
            "gone\n",
            "so the check above, not Landlock, is what keeps the notebook"
        );
    }

    /// A cell folder that is a link, at `notebook/cell-output` or at
    /// `notebook`, is not opened for writing: the worker runs no cell.
    #[test]
    fn a_linked_cell_output_folder_is_refused() {
        let dir = Scratch::new("linked");
        let outside = Scratch::new("outside");
        let project = std::fs::canonicalize(&dir.0).unwrap();
        std::fs::create_dir_all(project.join("notebook")).unwrap();
        std::os::unix::fs::symlink(&outside.0, project.join("notebook/cell-output")).unwrap();
        assert!(matches!(
            write_roots(&project),
            Err(WorkerProblem::LinkedFolder { .. })
        ));
        let other = Scratch::new("other");
        let other_root = std::fs::canonicalize(&other.0).unwrap();
        std::fs::create_dir_all(outside.0.join("cell-output")).unwrap();
        std::os::unix::fs::symlink(&outside.0, other_root.join("notebook")).unwrap();
        assert!(matches!(
            write_roots(&other_root),
            Err(WorkerProblem::LinkedFolder { .. })
        ));
    }
}
