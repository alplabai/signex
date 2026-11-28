//! The seccomp allow-list the worker closes itself with once the libraries
//! are loaded (`docs/NOTEBOOK_CELLS.md`, "Security boundary"). A cell, and
//! native code in it past the audit hook, may make only the system calls
//! listed in [`allow_rules`], some only with the arguments named there;
//! every other call fails with `EPERM`. The list is the calls the real
//! runtime made after confinement under strace (a cell reading values,
//! computing, drawing SVG figures and running threads), plus what any
//! Python program needs on paths those runs did not take (closing a file,
//! listing a folder, random bytes, ...); each entry says why.
//!
//! `EPERM`, not killing the process: a refused call raises an `OSError`
//! the page names, and the worker still answers; a cell gains nothing by
//! retrying a call that fails. Two filters stand beside the list: `clone3`
//! answers `ENOSYS` (its flags are in memory a filter cannot read, so glibc
//! falls back to `clone`, whose flags the list reads), and on x86_64 every
//! x32-ABI call is refused.

use std::collections::BTreeMap;

use seccompiler::{
    BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter,
    SeccompRule, TargetArch, sock_filter,
};
use signex_notebook::cell::OWNER_RWX;

/// `PROT_EXEC`, the bit an executable mapping sets.
const PROT_EXEC: u64 = libc::PROT_EXEC as u64;

/// `CLONE_THREAD`, the bit that makes a `clone` a thread of this process.
const CLONE_THREAD: u64 = libc::CLONE_THREAD as u64;

/// The `fcntl` commands a cell may give: duplicate a descriptor, read and
/// set its close-on-exec and status flags. Not the commands that hand a
/// file's signals to a process (`F_SETOWN`, `F_SETSIG`, `F_SETOWN_EX`),
/// lease it (`F_SETLEASE`) or watch a folder (`F_NOTIFY`); and no lock
/// (`F_SETLK`, `F_SETLKW`, `F_GETLK`, the `F_OFD_*` ones): a read lock on a
/// project file would stall a writer that locks for the cell's whole time,
/// and the trace took none (review 5, nit). So `sqlite3` works on
/// `:memory:` only.
pub(crate) const FCNTL_ALLOWED: [u64; 6] = [
    libc::F_DUPFD as u64,
    libc::F_GETFD as u64,
    libc::F_SETFD as u64,
    libc::F_GETFL as u64,
    libc::F_SETFL as u64,
    libc::F_DUPFD_CLOEXEC as u64,
];

/// The `ioctl` requests a cell may make: whether a stream is a terminal
/// (`TCGETS`, Python's `isatty`, the one the trace saw), how much a pipe
/// holds (`FIONREAD`), and close-on-exec (`FIOCLEX`, `FIONCLEX`, Python's
/// `os.set_inheritable`). The same numbers on x86_64 and aarch64.
pub(crate) const IOCTL_ALLOWED: [u64; 4] = [0x5401, 0x541B, 0x5451, 0x5450];

/// The calls a cell may make, each with the arguments it may make it with
/// (no rule: any).
pub(crate) fn allow_rules() -> Result<BTreeMap<i64, Vec<SeccompRule>>, String> {
    let seccomp = |error: seccompiler::BackendError| format!("seccomp: {error}");
    let rule = |conditions: &[(u8, SeccompCmpOp, u64)]| {
        conditions
            .iter()
            .map(|(arg, op, value)| {
                SeccompCondition::new(*arg, SeccompCmpArgLen::Dword, op.clone(), *value)
            })
            .collect::<Result<Vec<_>, _>>()
            .and_then(SeccompRule::new)
            .map_err(seccomp)
    };
    let any = [
        // Files, in the folders Landlock allows (the trace: openat, read,
        // write, lseek, fstat, stat, lstat, statx, readlink).
        libc::SYS_read,
        libc::SYS_write,
        libc::SYS_pread64,
        libc::SYS_pwrite64,
        libc::SYS_readv,
        libc::SYS_writev,
        libc::SYS_lseek,
        libc::SYS_openat,
        // Every file opened is closed.
        libc::SYS_close,
        libc::SYS_fstat,
        libc::SYS_newfstatat,
        libc::SYS_statx,
        libc::SYS_readlinkat,
        // `os.listdir`, `os.scandir`, `glob`.
        libc::SYS_getdents64,
        // `os.getcwd`, `os.path.abspath`.
        libc::SYS_getcwd,
        // `os.access`, `os.path.exists` on some paths.
        libc::SYS_faccessat,
        libc::SYS_faccessat2,
        // `os.dup`, the standard streams' redirection in the bridge.
        libc::SYS_dup,
        libc::SYS_dup3,
        // A thread's start (the trace).
        libc::SYS_pipe2,
        // Removing, renaming and making files (and folders, below, by their
        // mode): Landlock holds them to the cell folders, the hook to
        // non-documents.
        libc::SYS_unlinkat,
        libc::SYS_renameat2,
        // `file.truncate`, `file.flush` with `os.fsync`.
        libc::SYS_ftruncate,
        libc::SYS_fsync,
        libc::SYS_fdatasync,
        // `shutil.copyfile`'s fast path between two descriptors it opened.
        libc::SYS_sendfile,
        libc::SYS_copy_file_range,
        // The kernel resumes a sleep a signal interrupted with this.
        libc::SYS_restart_syscall,
        // Memory (the trace: brk, munmap, madvise, mbind).
        libc::SYS_brk,
        libc::SYS_munmap,
        libc::SYS_madvise,
        libc::SYS_mbind,
        // `realloc` of a large block.
        libc::SYS_mremap,
        // Threads and locks (the trace: futex, gettid, rseq,
        // set_robust_list; clone3 is answered ENOSYS by its own filter).
        libc::SYS_clone3,
        libc::SYS_futex,
        libc::SYS_gettid,
        libc::SYS_rseq,
        libc::SYS_set_robust_list,
        // `os.sched_yield`, a lock's back-off.
        libc::SYS_sched_yield,
        // `os.cpu_count`, `len(os.sched_getaffinity(0))`.
        libc::SYS_sched_getaffinity,
        // `os.getpid`, `os.getppid`.
        libc::SYS_getpid,
        libc::SYS_getppid,
        // Ending (the trace: exit, exit_group).
        libc::SYS_exit,
        libc::SYS_exit_group,
        // Its own signals (the trace: rt_sigaction, rt_sigprocmask,
        // sigaltstack); returning from a handler.
        libc::SYS_rt_sigaction,
        libc::SYS_rt_sigprocmask,
        libc::SYS_rt_sigreturn,
        libc::SYS_sigaltstack,
        // Time (the trace: clock_nanosleep); `time.time`,
        // `time.perf_counter`, `time.process_time`, `time.sleep`.
        libc::SYS_clock_gettime,
        libc::SYS_clock_getres,
        libc::SYS_clock_nanosleep,
        libc::SYS_nanosleep,
        libc::SYS_gettimeofday,
        libc::SYS_getrusage,
        // `os.urandom`, `random`, `secrets`.
        libc::SYS_getrandom,
        // `os.getuid` and friends, `platform.uname`.
        libc::SYS_getuid,
        libc::SYS_geteuid,
        libc::SYS_getgid,
        libc::SYS_getegid,
        libc::SYS_uname,
        // Reading ids only, changing nothing (the escape tests and real
        // programs ask them): `os.getpgid` and
        // `os.getsid` (a cell may ask before the hook refuses a `killpg`),
        // `os.getgroups`, `os.getresuid`, `os.getresgid`.
        libc::SYS_getpgid,
        libc::SYS_getsid,
        libc::SYS_getgroups,
        libc::SYS_getresuid,
        libc::SYS_getresgid,
        // `select.poll`, `select.select` on the cell's own pipes.
        libc::SYS_ppoll,
        // The x86_64 forms of the calls above (aarch64 has only theirs).
        #[cfg(target_arch = "x86_64")]
        libc::SYS_open,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_stat,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_lstat,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_readlink,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_access,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_dup2,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_unlink,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_rename,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_renameat,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_rmdir,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_poll,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_getrlimit,
        // `os.getpgrp` (aarch64 asks getpgid(0)).
        #[cfg(target_arch = "x86_64")]
        libc::SYS_getpgrp,
    ];
    let mut rules: BTreeMap<i64, Vec<SeccompRule>> =
        any.into_iter().map(|call| (call, Vec::new())).collect();
    // A thread only: a `clone` without `CLONE_THREAD` is a process.
    let thread = (0, SeccompCmpOp::MaskedEq(CLONE_THREAD), CLONE_THREAD);
    rules.insert(libc::SYS_clone, vec![rule(&[thread])?]);
    // A folder only with the owner's read, write and enter bits: one the
    // owner cannot list would hide its files from the sweep and the write
    // quota (review of PR #3276, major 1). The mode is `mkdirat`'s third
    // argument and `mkdir`'s second. `umask` is not on the list, so the
    // worker's own (which leaves the owner's bits) holds.
    let rwx = u64::from(OWNER_RWX);
    rules.insert(
        libc::SYS_mkdirat,
        vec![rule(&[(2, SeccompCmpOp::MaskedEq(rwx), rwx)])?],
    );
    #[cfg(target_arch = "x86_64")]
    rules.insert(
        libc::SYS_mkdir,
        vec![rule(&[(1, SeccompCmpOp::MaskedEq(rwx), rwx)])?],
    );
    // W^X: no mapping made or turned executable (the trace: mmap; the
    // protection is the third argument of both).
    let no_exec = (2, SeccompCmpOp::MaskedEq(PROT_EXEC), 0);
    for call in [libc::SYS_mmap, libc::SYS_mprotect] {
        rules.insert(call, vec![rule(std::slice::from_ref(&no_exec))?]);
    }
    let one_of = |arg: u8, values: &[u64]| {
        values
            .iter()
            .map(|value| rule(&[(arg, SeccompCmpOp::Eq, *value)]))
            .collect::<Result<Vec<_>, _>>()
    };
    rules.insert(libc::SYS_fcntl, one_of(1, &FCNTL_ALLOWED)?);
    // The trace's ioctl, and the few others Python makes on its streams.
    rules.insert(libc::SYS_ioctl, one_of(1, &IOCTL_ALLOWED)?);
    // Limits and priority of the worker itself (pid 0; `which` the
    // process and `who` 0): glibc's getrlimit and `os.nice`. A limit is
    // only read (the new limit, a pointer, is NULL in all 64 bits): no
    // cell lowers or raises one (review 5, nit).
    let own_limits = [
        SeccompCondition::new(0, SeccompCmpArgLen::Dword, SeccompCmpOp::Eq, 0),
        SeccompCondition::new(2, SeccompCmpArgLen::Qword, SeccompCmpOp::Eq, 0),
    ]
    .into_iter()
    .collect::<Result<Vec<_>, _>>()
    .and_then(SeccompRule::new)
    .map_err(seccomp)?;
    rules.insert(libc::SYS_prlimit64, vec![own_limits]);
    rules.insert(
        libc::SYS_setpriority,
        vec![rule(&[(0, SeccompCmpOp::Eq, 0), (1, SeccompCmpOp::Eq, 0)])?],
    );
    Ok(rules)
}

/// The allow-list compiled: a listed call (with its arguments) is allowed,
/// any other fails with `EPERM`.
pub(crate) fn allow_program() -> Result<BpfProgram, String> {
    program(
        allow_rules()?,
        SeccompAction::Errno(libc::EPERM as u32),
        SeccompAction::Allow,
    )
}

/// `clone3` answered `ENOSYS`, so glibc falls back to `clone`, whose flags
/// [`allow_rules`] reads (a thread yes, a process no).
pub(crate) fn clone3_program() -> Result<BpfProgram, String> {
    let rules = BTreeMap::from([(libc::SYS_clone3, Vec::new())]);
    program(
        rules,
        SeccompAction::Allow,
        SeccompAction::Errno(libc::ENOSYS as u32),
    )
}

fn program(
    rules: BTreeMap<i64, Vec<SeccompRule>>,
    mismatch: SeccompAction,
    matched: SeccompAction,
) -> Result<BpfProgram, String> {
    let arch = TargetArch::try_from(std::env::consts::ARCH)
        .map_err(|error| format!("seccomp: {error}"))?;
    let filter = SeccompFilter::new(rules, mismatch, matched, arch)
        .map_err(|error| format!("seccomp: {error}"))?;
    filter
        .try_into()
        .map_err(|error: seccompiler::BackendError| format!("seccomp: {error}"))
}

/// On x86_64 the x32 ABI numbers a syscall with bit 30 set: every such call
/// is refused (security review 2, minor 5). Empty elsewhere.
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

/// Close the worker with the three filters, on every thread (TSYNC). The
/// allow-list goes in last: applying a filter takes `prctl` and `seccomp`,
/// which it does not allow.
pub(crate) fn restrict_syscalls() -> Result<(), String> {
    let seccomp = |error: seccompiler::Error| format!("seccomp: {error}");
    seccompiler::apply_filter_all_threads(&clone3_program()?).map_err(seccomp)?;
    let x32 = x32_program();
    if !x32.is_empty() {
        seccompiler::apply_filter_all_threads(&x32).map_err(seccomp)?;
    }
    seccompiler::apply_filter_all_threads(&allow_program()?).map_err(seccomp)?;
    Ok(())
}

#[cfg(test)]
#[path = "seccomp_tests.rs"]
mod tests;
