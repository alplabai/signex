//! Linux confinement inside the worker, closed once Python and its
//! libraries are loaded: Landlock holds files to reading the project, the
//! runtime and the system libraries and writing the two cell folders (no
//! device, FIFO, socket or link made there) and, where the kernel has it,
//! keeps signals inside the sandbox; seccomp refuses what a cell with
//! native code could otherwise reach (`deny_rules`). Each is a second wall
//! behind the audit hook, and they apply to every thread.
//!
//! The worker does not run a cell under less: as root, with a second
//! thread, under a Landlock that does not enforce the rules in full, or
//! with a cell folder that resolves outside the project. What each rule
//! stops and why: `docs/NOTEBOOK_CELLS.md`, "Security boundary".

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use landlock::{
    ABI, Access, AccessFs, BitFlags, Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetStatus,
    Scope, path_beneath_rules,
};
use seccompiler::{
    BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter,
    SeccompRule, TargetArch, sock_filter,
};
use signex_cell_runtime::WorkerRequest;
use signex_notebook::cell::{
    CELL_WRITE_FOLDERS, SIGNAL_OWNER_FCNTL, SIGNAL_OWNER_IOCTL, WorkerProblem,
};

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

/// `PROT_EXEC`, the bit an executable mapping sets.
const PROT_EXEC: u64 = libc::PROT_EXEC as u64;

/// `CLONE_THREAD`, the bit that makes a `clone` a thread of this process.
const CLONE_THREAD: u64 = libc::CLONE_THREAD as u64;

/// `setpriority`'s `which` for one process, and `ioprio_set`'s.
const PRIO_PROCESS: u64 = 0;
const IOPRIO_WHO_PROCESS: u64 = 1;

/// Syscalls `libc` does not name on every arch; the numbers are the same
/// on every arch (the unified table, Linux 6.6 and 6.13).
const SYS_FCHMODAT2: i64 = 452;
const SYS_SETXATTRAT: i64 = 463;
const SYS_REMOVEXATTRAT: i64 = 466;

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
    restrict_syscalls().map_err(|why| WorkerProblem::InsideWorker { why })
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
    // seccomp refuses kill on every kernel.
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

/// The syscalls refused once the libraries are loaded, each with the
/// arguments it is refused for (none: always). A cell with native code
/// would otherwise start a program, reach the network, signal or limit
/// another process (the app), read another's memory, make executable
/// memory (W^X: no `PROT_EXEC` mapping after `prepare`), make memory no
/// cap counts (`memfd_create`), a device or a FIFO, or leave the sandbox
/// through namespaces, keyrings, BPF, perf or io_uring.
pub(crate) fn deny_rules() -> Result<BTreeMap<i64, Vec<SeccompRule>>, String> {
    let seccomp = |error: seccompiler::BackendError| format!("seccomp: {error}");
    let when = |arg: u8, op: SeccompCmpOp, value: u64| {
        SeccompCondition::new(arg, SeccompCmpArgLen::Dword, op, value)
            .and_then(|condition| SeccompRule::new(vec![condition]))
            .map_err(seccomp)
    };
    let always = [
        libc::SYS_execve,
        libc::SYS_execveat,
        libc::SYS_socket,
        libc::SYS_socketpair,
        libc::SYS_connect,
        libc::SYS_io_uring_setup,
        libc::SYS_io_uring_enter,
        libc::SYS_io_uring_register,
        libc::SYS_kill,
        libc::SYS_tkill,
        libc::SYS_tgkill,
        libc::SYS_pidfd_open,
        libc::SYS_pidfd_send_signal,
        libc::SYS_pidfd_getfd,
        libc::SYS_process_vm_readv,
        libc::SYS_process_vm_writev,
        libc::SYS_ptrace,
        libc::SYS_memfd_create,
        libc::SYS_mknodat,
        libc::SYS_personality,
        libc::SYS_shmat,
        libc::SYS_keyctl,
        libc::SYS_add_key,
        libc::SYS_request_key,
        libc::SYS_perf_event_open,
        libc::SYS_unshare,
        libc::SYS_setns,
        libc::SYS_userfaultfd,
        libc::SYS_bpf,
        libc::SYS_mount,
        libc::SYS_umount2,
        libc::SYS_pivot_root,
        libc::SYS_chroot,
        libc::SYS_kexec_load,
        libc::SYS_init_module,
        libc::SYS_finit_module,
        libc::SYS_delete_module,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_mknod,
        // No second process: `RLIMIT_NPROC` would stop threads too on
        // Linux, so this is where new processes stop.
        #[cfg(target_arch = "x86_64")]
        libc::SYS_fork,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_vfork,
        // A signal to another process with a value (review 3, blocker 2).
        libc::SYS_rt_sigqueueinfo,
        libc::SYS_rt_tgsigqueueinfo,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_uselib,
        // The mode, owner, extended attributes and times of any file the
        // person owns: Landlock does not hold them (review 4, major 4).
        libc::SYS_fchmod,
        libc::SYS_fchmodat,
        SYS_FCHMODAT2,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_chmod,
        libc::SYS_fchown,
        libc::SYS_fchownat,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_chown,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_lchown,
        libc::SYS_setxattr,
        libc::SYS_lsetxattr,
        libc::SYS_fsetxattr,
        libc::SYS_removexattr,
        libc::SYS_lremovexattr,
        libc::SYS_fremovexattr,
        SYS_SETXATTRAT,
        SYS_REMOVEXATTRAT,
        libc::SYS_utimensat,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_utimes,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_futimesat,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_utime,
        // System V IPC and POSIX message queues reach the app's and the
        // desktop's (X11 shared memory), and a queue outlives the worker;
        // page migration of another process (review 4, minor 4).
        libc::SYS_shmget,
        libc::SYS_shmctl,
        libc::SYS_shmdt,
        libc::SYS_semget,
        libc::SYS_semctl,
        libc::SYS_semop,
        libc::SYS_semtimedop,
        libc::SYS_msgget,
        libc::SYS_msgctl,
        libc::SYS_msgsnd,
        libc::SYS_msgrcv,
        libc::SYS_mq_open,
        libc::SYS_mq_unlink,
        libc::SYS_mq_timedsend,
        libc::SYS_mq_timedreceive,
        libc::SYS_mq_notify,
        libc::SYS_mq_getsetattr,
        libc::SYS_migrate_pages,
        libc::SYS_move_pages,
    ];
    let mut rules: BTreeMap<i64, Vec<SeccompRule>> =
        always.into_iter().map(|call| (call, Vec::new())).collect();
    // A thread (`CLONE_THREAD`) may start; a process (fork, posix_spawn,
    // any clone without it) may not. `clone3` passes its flags in memory a
    // filter cannot read, so `clone3_program` answers it "not there" and
    // glibc starts threads with `clone`.
    rules.insert(
        libc::SYS_clone,
        vec![when(0, SeccompCmpOp::MaskedEq(CLONE_THREAD), 0)?],
    );
    // prlimit64(0, ...) is the worker's own (glibc's getrlimit); any other
    // pid is another process.
    rules.insert(libc::SYS_prlimit64, vec![when(0, SeccompCmpOp::Ne, 0)?]);
    // A file's signals handed to a process (`F_SETOWN`, `F_SETSIG`,
    // `F_SETOWN_EX`; `FIOSETOWN`, `SIOCSPGRP`): with `O_ASYNC` a write then
    // signals the app, which Landlock below ABI 6 does not stop.
    let fcntl = SIGNAL_OWNER_FCNTL
        .iter()
        .map(|&command| when(1, SeccompCmpOp::Eq, command as u64))
        .collect::<Result<Vec<_>, _>>()?;
    rules.insert(libc::SYS_fcntl, fcntl);
    let ioctl = SIGNAL_OWNER_IOCTL
        .iter()
        .map(|&request| when(1, SeccompCmpOp::Eq, request as u64))
        .collect::<Result<Vec<_>, _>>()?;
    rules.insert(libc::SYS_ioctl, ioctl);
    // Scheduling, priority and I/O priority of another process: the pid is
    // the first argument of the sched calls, the second of the priority
    // ones (0 is the worker itself).
    for call in [
        libc::SYS_sched_setaffinity,
        libc::SYS_sched_setscheduler,
        libc::SYS_sched_setparam,
        libc::SYS_sched_setattr,
    ] {
        rules.insert(call, vec![when(0, SeccompCmpOp::Ne, 0)?]);
    }
    // Priority and I/O priority: only of the worker itself, its `which`
    // the process and its `who` 0; any other is a group or every process
    // of the person (`PRIO_USER`), refused (two rules, either refuses;
    // review 4, major 1).
    rules.insert(
        libc::SYS_setpriority,
        vec![
            when(0, SeccompCmpOp::Ne, PRIO_PROCESS)?,
            when(1, SeccompCmpOp::Ne, 0)?,
        ],
    );
    rules.insert(
        libc::SYS_ioprio_set,
        vec![
            when(0, SeccompCmpOp::Ne, IOPRIO_WHO_PROCESS)?,
            when(1, SeccompCmpOp::Ne, 0)?,
        ],
    );
    // W^X: no mapping made or turned executable (the protection is the
    // third argument of all three).
    for call in [libc::SYS_mmap, libc::SYS_mprotect, libc::SYS_pkey_mprotect] {
        let exec = when(2, SeccompCmpOp::MaskedEq(PROT_EXEC), PROT_EXEC)?;
        rules.insert(call, vec![exec]);
    }
    Ok(rules)
}

/// The filter of [`deny_rules`], compiled: a refused call fails with
/// `EACCES`, any other is allowed.
pub(crate) fn deny_program() -> Result<BpfProgram, String> {
    let arch = TargetArch::try_from(std::env::consts::ARCH)
        .map_err(|error| format!("seccomp: {error}"))?;
    let filter = SeccompFilter::new(
        deny_rules()?,
        SeccompAction::Allow,
        SeccompAction::Errno(libc::EACCES as u32),
        arch,
    )
    .map_err(|error| format!("seccomp: {error}"))?;
    filter
        .try_into()
        .map_err(|error: seccompiler::BackendError| format!("seccomp: {error}"))
}

/// `clone3` answered `ENOSYS`, so glibc falls back to `clone`, whose flags
/// [`deny_rules`] reads (a thread yes, a process no).
pub(crate) fn clone3_program() -> Result<BpfProgram, String> {
    let arch = TargetArch::try_from(std::env::consts::ARCH)
        .map_err(|error| format!("seccomp: {error}"))?;
    let rules: BTreeMap<i64, Vec<SeccompRule>> = BTreeMap::from([(libc::SYS_clone3, Vec::new())]);
    let filter = SeccompFilter::new(
        rules,
        SeccompAction::Allow,
        SeccompAction::Errno(libc::ENOSYS as u32),
        arch,
    )
    .map_err(|error| format!("seccomp: {error}"))?;
    filter
        .try_into()
        .map_err(|error: seccompiler::BackendError| format!("seccomp: {error}"))
}

/// On x86_64 the x32 ABI numbers a syscall with bit 30 set, which no rule
/// above names: every such call is refused (security review 2, minor 5).
/// Empty elsewhere.
pub(crate) fn x32_program() -> BpfProgram {
    if !cfg!(target_arch = "x86_64") {
        return Vec::new();
    }
    const LD_W_ABS: u16 = 0x20;
    const JEQ_K: u16 = 0x15;
    const JGE_K: u16 = 0x35;
    const RET_K: u16 = 0x06;
    const ARCH_OFFSET: u32 = 4;
    const NR_OFFSET: u32 = 0;
    const AUDIT_ARCH_X86_64: u32 = 0xc000_003e;
    const X32_BIT: u32 = 0x4000_0000;
    const RET_ALLOW: u32 = 0x7fff_0000;
    const RET_ERRNO: u32 = 0x0005_0000;
    let op = |code: u16, jt: u8, jf: u8, k: u32| sock_filter { code, jt, jf, k };
    vec![
        op(LD_W_ABS, 0, 0, ARCH_OFFSET),
        // Another arch: this filter has nothing to say.
        op(JEQ_K, 0, 3, AUDIT_ARCH_X86_64),
        op(LD_W_ABS, 0, 0, NR_OFFSET),
        op(JGE_K, 0, 1, X32_BIT),
        op(RET_K, 0, 0, RET_ERRNO | libc::EACCES as u32),
        op(RET_K, 0, 0, RET_ALLOW),
    ]
}

fn restrict_syscalls() -> Result<(), String> {
    let seccomp = |error: seccompiler::Error| format!("seccomp: {error}");
    // TSYNC: every thread of the worker, not only this one.
    seccompiler::apply_filter_all_threads(&deny_program()?).map_err(seccomp)?;
    seccompiler::apply_filter_all_threads(&clone3_program()?).map_err(seccomp)?;
    let x32 = x32_program();
    if !x32.is_empty() {
        seccompiler::apply_filter_all_threads(&x32).map_err(seccomp)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review 2, blocker 1, majors 2 and 3, minor 4: the filter names every
    /// call it must refuse, and compiles for this machine.
    #[test]
    fn the_filter_refuses_signals_limits_exec_memory_memfd_and_devices() {
        let rules = deny_rules().expect("the rules build");
        for call in [
            libc::SYS_kill,
            libc::SYS_tkill,
            libc::SYS_tgkill,
            libc::SYS_pidfd_open,
            libc::SYS_pidfd_send_signal,
            libc::SYS_memfd_create,
            libc::SYS_mknodat,
            libc::SYS_execve,
            libc::SYS_socket,
            libc::SYS_connect,
            libc::SYS_io_uring_setup,
            libc::SYS_ptrace,
            libc::SYS_bpf,
            libc::SYS_userfaultfd,
        ] {
            assert!(
                rules.get(&call).is_some_and(Vec::is_empty),
                "syscall {call} is refused whatever its arguments"
            );
        }
        for call in [
            libc::SYS_prlimit64,
            libc::SYS_mmap,
            libc::SYS_mprotect,
            libc::SYS_pkey_mprotect,
            libc::SYS_clone,
        ] {
            assert_eq!(
                rules.get(&call).map(Vec::len),
                Some(1),
                "syscall {call} is refused for its arguments"
            );
        }
        let program = deny_program().expect("the filter compiles");
        assert!(!program.is_empty());
    }

    /// Threads are Python's own (Matplotlib's font-cache timer, a cell's
    /// `threading`): a `clone` with `CLONE_THREAD` passes, any other (a
    /// process) is refused, `clone3` is answered "not there" so glibc uses
    /// `clone`, and `fork`/`vfork` are refused outright.
    #[test]
    fn threads_start_and_processes_do_not() {
        let rules = deny_rules().expect("the rules build");
        assert!(rules.contains_key(&libc::SYS_clone));
        assert!(
            !rules.contains_key(&libc::SYS_clone3),
            "the ENOSYS filter's"
        );
        #[cfg(target_arch = "x86_64")]
        for call in [libc::SYS_fork, libc::SYS_vfork] {
            assert!(rules.get(&call).is_some_and(Vec::is_empty), "{call}");
        }
        assert!(!clone3_program().expect("compiles").is_empty());
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn every_x32_call_is_refused() {
        let program = x32_program();
        assert_eq!(program.len(), 6);
        assert_eq!(program[3].k, 0x4000_0000, "bit 30 is the x32 ABI");
        assert_eq!(program[4].k, 0x0005_0000 | libc::EACCES as u32);
        // Another arch jumps straight to the allow at the end.
        assert_eq!(usize::from(program[1].jf) + 2, program.len() - 1);
    }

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

    /// Review 3, blocker 2 and minor 5: the compiled filters, applied in a
    /// real process, refuse what native code past the hook would call:
    /// signals and limits on the parent (this test), its file signals, W^X,
    /// a second process, memfd, and (x86_64) any x32 call; and leave the
    /// worker's own calls alone. The child reports one bit per check.
    #[test]
    fn the_filters_hold_in_a_real_process() {
        let deny = deny_program().expect("compiles");
        let clone3 = clone3_program().expect("compiles");
        let x32 = x32_program();
        let mut report = [0_i32; 2];
        // SAFETY: a pipe of two descriptors into a two-slot array.
        assert_eq!(unsafe { libc::pipe(report.as_mut_ptr()) }, 0);
        // SAFETY: the child makes only system calls, writes its answer and
        // `_exit`s; it allocates nothing and touches no lock.
        let child = unsafe { libc::fork() };
        assert!(child >= 0, "fork");
        if child == 0 {
            // SAFETY: as above, in the child.
            unsafe { checks_in_the_child(&deny, &clone3, &x32, report[1]) };
        }
        // SAFETY: the parent's ends: close the write end, read four bytes,
        // reap the child.
        let passed = unsafe {
            libc::close(report[1]);
            let mut bits = [0_u8; 4];
            let read = libc::read(report[0], bits.as_mut_ptr().cast(), 4);
            let mut status = 0;
            libc::waitpid(child, &raw mut status, 0);
            assert_eq!(read, 4, "the child answered (status {status})");
            u32::from_ne_bytes(bits)
        };
        let names = [
            "kill(parent, 0) refused",
            "fcntl(F_SETOWN, parent) refused",
            "fcntl(F_SETSIG) refused",
            "fcntl(F_GETFL) allowed",
            "rt_sigqueueinfo refused",
            "prlimit on the parent refused",
            "prlimit on itself allowed",
            "PROT_EXEC mmap refused",
            "read-write mmap allowed",
            "fork refused",
            "clone3 answered ENOSYS",
            "memfd_create refused",
            "setpriority on the parent refused",
            "sched_setaffinity on the parent refused",
            "an x32 call refused",
            "ioctl(FIOSETOWN) refused",
            "setpriority(PRIO_USER, 0) refused",
            "setpriority(PRIO_PROCESS, 0) on itself allowed",
            "ioprio_set(IOPRIO_WHO_USER, 0) refused",
            "fchmod refused",
            "fchmodat refused",
            "utimensat refused",
            "fsetxattr refused",
            "shmget refused",
            "mq_open refused",
            "migrate_pages on the parent refused",
            "fcntl(F_SETLEASE) refused",
        ];
        for (bit, name) in names.iter().enumerate() {
            assert!(passed & (1 << bit) != 0, "{name} (passed {passed:#x})");
        }
    }

    /// The checks of [`the_filters_hold_in_a_real_process`], in the forked
    /// child; never returns.
    ///
    /// # Safety
    ///
    /// Only in a freshly forked child: it applies seccomp filters to it.
    unsafe fn checks_in_the_child(
        deny: &[sock_filter],
        clone3: &[sock_filter],
        x32: &[sock_filter],
        out: i32,
    ) -> ! {
        // SAFETY: system calls on this child only, with valid arguments.
        unsafe {
            let errno = || *libc::__errno_location();
            let refused = |result: i64| result == -1 && errno() == libc::EACCES;
            if seccompiler::apply_filter(deny).is_err()
                || seccompiler::apply_filter(clone3).is_err()
            {
                libc::_exit(100);
            }
            if !x32.is_empty() && seccompiler::apply_filter(x32).is_err() {
                libc::_exit(101);
            }
            let parent = libc::getppid();
            let mut passed = 0_u32;
            let mut mark = |bit: u32, ok: bool| {
                if ok {
                    passed |= 1 << bit;
                }
            };
            mark(0, refused(i64::from(libc::kill(parent, 0))));
            let mut fds = [0_i32; 2];
            libc::pipe(fds.as_mut_ptr());
            mark(
                1,
                refused(i64::from(libc::fcntl(fds[0], libc::F_SETOWN, parent))),
            );
            mark(2, refused(i64::from(libc::fcntl(fds[0], 10, 9))));
            mark(3, libc::fcntl(fds[0], libc::F_GETFL) != -1);
            let mut info: libc::siginfo_t = std::mem::zeroed();
            mark(
                4,
                refused(libc::syscall(
                    libc::SYS_rt_sigqueueinfo,
                    parent,
                    0,
                    &raw mut info,
                )),
            );
            let mut limit: libc::rlimit = std::mem::zeroed();
            mark(
                5,
                refused(i64::from(libc::prlimit(
                    parent,
                    libc::RLIMIT_AS,
                    std::ptr::null(),
                    &raw mut limit,
                ))),
            );
            mark(
                6,
                libc::prlimit(0, libc::RLIMIT_AS, std::ptr::null(), &raw mut limit) == 0,
            );
            let flags = libc::MAP_PRIVATE | libc::MAP_ANONYMOUS;
            let exec = libc::mmap(
                std::ptr::null_mut(),
                4096,
                libc::PROT_READ | libc::PROT_EXEC,
                flags,
                -1,
                0,
            );
            mark(7, exec == libc::MAP_FAILED && errno() == libc::EACCES);
            let rw = libc::mmap(
                std::ptr::null_mut(),
                4096,
                libc::PROT_READ | libc::PROT_WRITE,
                flags,
                -1,
                0,
            );
            mark(8, rw != libc::MAP_FAILED);
            let forked = libc::fork();
            if forked == 0 {
                libc::_exit(0);
            }
            mark(9, forked == -1 && errno() == libc::EACCES);
            mark(
                10,
                libc::syscall(libc::SYS_clone3, std::ptr::null::<u8>(), 0_usize) == -1
                    && errno() == libc::ENOSYS,
            );
            mark(
                11,
                refused(libc::syscall(libc::SYS_memfd_create, c"fill".as_ptr(), 0)),
            );
            mark(
                12,
                refused(i64::from(libc::setpriority(
                    libc::PRIO_PROCESS,
                    parent as libc::id_t,
                    0,
                ))),
            );
            let mut set: libc::cpu_set_t = std::mem::zeroed();
            libc::CPU_SET(0, &mut set);
            mark(
                13,
                refused(i64::from(libc::sched_setaffinity(
                    parent,
                    std::mem::size_of::<libc::cpu_set_t>(),
                    &raw const set,
                ))),
            );
            let x32_ok = if cfg!(target_arch = "x86_64") {
                refused(libc::syscall(libc::SYS_getpid | 0x4000_0000))
            } else {
                true
            };
            mark(14, x32_ok);
            mark(
                15,
                refused(i64::from(libc::ioctl(fds[0], 0x8901, &raw const parent))),
            );
            // Review 4: priority of the person's every process, modes,
            // times, attributes, IPC, page migration, leases.
            let nice = libc::getpriority(libc::PRIO_PROCESS, 0);
            mark(
                16,
                refused(libc::syscall(libc::SYS_setpriority, 2, 0, nice)),
            );
            mark(17, libc::syscall(libc::SYS_setpriority, 0, 0, nice) == 0);
            mark(18, refused(libc::syscall(libc::SYS_ioprio_set, 3, 0, 0)));
            mark(19, refused(libc::syscall(libc::SYS_fchmod, fds[0], 0o600)));
            mark(
                20,
                refused(libc::syscall(
                    libc::SYS_fchmodat,
                    libc::AT_FDCWD,
                    c"/".as_ptr(),
                    0o755,
                    0,
                )),
            );
            mark(
                21,
                refused(libc::syscall(
                    libc::SYS_utimensat,
                    fds[0],
                    std::ptr::null::<u8>(),
                    std::ptr::null::<u8>(),
                    0,
                )),
            );
            mark(
                22,
                refused(libc::syscall(
                    libc::SYS_fsetxattr,
                    fds[0],
                    c"user.x".as_ptr(),
                    c"v".as_ptr(),
                    1_usize,
                    0,
                )),
            );
            mark(
                23,
                refused(libc::syscall(libc::SYS_shmget, 0, 4096_usize, 0o600)),
            );
            mark(
                24,
                refused(libc::syscall(
                    libc::SYS_mq_open,
                    c"signex-test".as_ptr(),
                    libc::O_RDONLY,
                    0,
                    std::ptr::null::<u8>(),
                )),
            );
            mark(
                25,
                refused(libc::syscall(
                    libc::SYS_migrate_pages,
                    parent,
                    0_usize,
                    std::ptr::null::<u8>(),
                    std::ptr::null::<u8>(),
                )),
            );
            mark(26, refused(i64::from(libc::fcntl(fds[0], 1024, 0))));
            let bytes = passed.to_ne_bytes();
            libc::write(out, bytes.as_ptr().cast(), 4);
            libc::_exit(0);
        }
    }
}
