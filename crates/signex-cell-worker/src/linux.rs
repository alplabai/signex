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
use signex_notebook::cell::CELL_WRITE_FOLDERS;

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

pub(crate) fn close(request: &WorkerRequest) -> Result<(), String> {
    if is_root() {
        return Err(
            "cells do not run as root: the process limits do not hold a root worker".into(),
        );
    }
    let threads = settled_thread_count();
    if threads != Some(1) {
        let count = threads.map_or_else(|| "an unknown number of".to_string(), |n| n.to_string());
        return Err(format!(
            "the worker has {count} threads where it must have one; cells do not run"
        ));
    }
    restrict_files(request)?;
    restrict_syscalls()
}

/// Root may raise its own limits (`RLIMIT_NPROC` does not hold it).
fn is_root() -> bool {
    // SAFETY: geteuid only reads the process's credentials.
    unsafe { libc::geteuid() == 0 }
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
        return Err(
            "this kernel's Landlock does not hold the cell's files in full (it needs \
             Landlock ABI 3, Linux 6.2 or later); cells do not run"
                .to_string(),
        );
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
}
