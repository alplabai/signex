//! The seccomp allow-list: its rules, and the compiled filters applied in a
//! real process (a forked child of this test), so what native code past the
//! hook would call is checked against the kernel, not a model of it.

use super::*;

/// The allow-list names none of the calls a cell must never make, and the
/// ones it narrows carry their rules.
#[test]
fn the_allow_list_leaves_out_what_a_cell_must_never_call() {
    let rules = allow_rules().expect("the rules build");
    for call in [
        libc::SYS_execve,
        libc::SYS_execveat,
        libc::SYS_socket,
        libc::SYS_socketpair,
        libc::SYS_connect,
        libc::SYS_kill,
        libc::SYS_tkill,
        libc::SYS_tgkill,
        libc::SYS_pidfd_open,
        libc::SYS_pidfd_send_signal,
        libc::SYS_rt_sigqueueinfo,
        libc::SYS_ptrace,
        libc::SYS_process_vm_readv,
        libc::SYS_memfd_create,
        libc::SYS_mknodat,
        libc::SYS_io_uring_setup,
        libc::SYS_bpf,
        libc::SYS_userfaultfd,
        libc::SYS_unshare,
        libc::SYS_setns,
        libc::SYS_mount,
        libc::SYS_fchmod,
        libc::SYS_fchmodat,
        libc::SYS_fchownat,
        libc::SYS_setxattr,
        libc::SYS_utimensat,
        libc::SYS_shmget,
        libc::SYS_mq_open,
        libc::SYS_migrate_pages,
        libc::SYS_pkey_mprotect,
        libc::SYS_ioprio_set,
        libc::SYS_sched_setaffinity,
        libc::SYS_personality,
        libc::SYS_chdir,
        libc::SYS_fchdir,
        libc::SYS_seccomp,
        libc::SYS_prctl,
        // No link of any kind: Landlock holds paths, and the write folders
        // have `REFER` among themselves (review of the 2026-11-28 rulings).
        libc::SYS_linkat,
        libc::SYS_symlinkat,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_link,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_symlink,
        // No umask: the owner's bits of every folder made stay (review of
        // PR #3276, major 1).
        libc::SYS_umask,
    ] {
        assert!(!rules.contains_key(&call), "syscall {call} is not allowed");
    }
    for (call, count) in [
        (libc::SYS_clone, 1),
        (libc::SYS_mmap, 1),
        (libc::SYS_mprotect, 1),
        (libc::SYS_fcntl, FCNTL_ALLOWED.len()),
        (libc::SYS_ioctl, IOCTL_ALLOWED.len()),
        (libc::SYS_prlimit64, 1),
        (libc::SYS_setpriority, 1),
        (libc::SYS_mkdirat, 1),
    ] {
        assert_eq!(
            rules.get(&call).map(Vec::len),
            Some(count),
            "syscall {call}"
        );
    }
    // No lock: a cell holding a read lock would stall a writer (review 5).
    for command in [
        libc::F_GETLK,
        libc::F_SETLK,
        libc::F_SETLKW,
        libc::F_OFD_GETLK,
        libc::F_OFD_SETLK,
        libc::F_OFD_SETLKW,
    ] {
        assert!(
            !FCNTL_ALLOWED.contains(&(command as u64)),
            "fcntl lock {command}"
        );
    }
    // The refused fcntl commands and ioctl requests are not among the allowed.
    for command in signex_notebook::cell::SIGNAL_OWNER_FCNTL {
        assert!(
            !FCNTL_ALLOWED.contains(&(command as u64)),
            "fcntl {command}"
        );
    }
    for request in signex_notebook::cell::SIGNAL_OWNER_IOCTL {
        assert!(
            !IOCTL_ALLOWED.contains(&(request as u64)),
            "ioctl {request}"
        );
    }
    assert!(!allow_program().expect("compiles").is_empty());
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

/// What the child checks, one bit each: a refused call fails with `EPERM`
/// exactly (an x32 call is refused by both filters, and the kernel takes the
/// allow-list's `EPERM`, installed last, over the x32 filter's `EACCES`; either refuses); an allowed one is not
/// refused.
const CHECKS: [&str; 63] = [
    // Refused.
    "kill(parent, 0) refused",
    "fcntl(F_SETOWN, parent) refused",
    "fcntl(F_SETSIG) refused",
    "rt_sigqueueinfo refused",
    "prlimit on the parent refused",
    "PROT_EXEC mmap refused",
    "fork refused",
    "memfd_create refused",
    "setpriority on the parent refused",
    "sched_setaffinity refused",
    "an x32 call refused",
    "ioctl(FIOSETOWN) refused",
    "setpriority(PRIO_USER, 0) refused",
    "ioprio_set refused",
    "fchmod refused",
    "fchmodat refused",
    "utimensat refused",
    "fsetxattr refused",
    "shmget refused",
    "mq_open refused",
    "migrate_pages refused",
    "fcntl(F_SETLEASE) refused",
    "socket refused",
    "chdir refused",
    "sync (any call not on the list) refused",
    "getpriority (not on the list) refused",
    // Allowed, as a cell needs them.
    "clone3 answered ENOSYS (glibc then uses clone)",
    "fcntl(F_GETFL) allowed",
    "prlimit on itself allowed",
    "read-write mmap allowed",
    "mprotect read-only allowed",
    "munmap allowed",
    "setpriority(PRIO_PROCESS, 0) on itself allowed",
    "write and read on a pipe allowed",
    "ioctl(FIONREAD) allowed",
    "ioctl(TCGETS) not refused (ENOTTY on a pipe)",
    "openat and close allowed",
    "newfstatat allowed",
    "getdents64 allowed",
    "getrandom allowed",
    "clock_gettime allowed",
    "nanosleep allowed",
    "getpid allowed",
    "unlinkat not refused (ENOENT)",
    "renameat2 not refused (ENOENT)",
    "dup allowed",
    "getppid allowed",
    "getpgid on the parent allowed (before a killpg the hook refuses)",
    "getsid allowed",
    "getgroups allowed",
    "getresuid allowed",
    "getresgid allowed",
    "getuid, geteuid, getgid, getegid allowed",
    "getpgrp allowed (x86_64)",
    "mprotect of a writable page to PROT_READ | PROT_EXEC refused",
    "raw fork and vfork refused (x86_64)",
    "clone(CLONE_VM | CLONE_VFORK) refused",
    "clone(CLONE_THREAD | CLONE_VM | CLONE_SIGHAND) allowed",
    "fcntl(F_SETLK) and fcntl(F_SETLKW) refused",
    "prlimit setting a limit on itself refused",
    "mkdirat of a folder without the owner's rwx (0o300) refused",
    "mkdirat with the owner's rwx (0o750) not refused (ENOENT)",
    "umask refused",
];

/// One bit each in the child's 64-bit answer.
const _: () = assert!(CHECKS.len() <= 64);

/// Review 3, blocker 2; review 4; the allow-list: the compiled filters,
/// applied in a real process, refuse what native code past the hook would
/// call (signals and limits on the parent, this test; file signals; W^X; a
/// second process; modes, times, attributes; IPC; anything not listed) and
/// let through what a cell needs.
#[test]
fn the_filters_hold_in_a_real_process() {
    let allow = allow_program().expect("compiles");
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
        unsafe { checks_in_the_child(&allow, &clone3, &x32, report[1]) };
    }
    // SAFETY: the parent's ends: close the write end, read eight bytes,
    // reap the child.
    let passed = unsafe {
        libc::close(report[1]);
        let mut bits = [0_u8; 8];
        let read = libc::read(report[0], bits.as_mut_ptr().cast(), 8);
        let mut status = 0;
        libc::waitpid(child, &raw mut status, 0);
        assert_eq!(read, 8, "the child answered (status {status})");
        u64::from_ne_bytes(bits)
    };
    for (bit, name) in CHECKS.iter().enumerate() {
        assert!(passed & (1 << bit) != 0, "{name} (passed {passed:#x})");
    }
}

/// A thread or process started by `clone` that ends at once.
extern "C" fn ends(_: *mut libc::c_void) -> libc::c_int {
    0
}

/// The checks of [`the_filters_hold_in_a_real_process`], in the forked
/// child; never returns.
///
/// # Safety
///
/// Only in a freshly forked child: it applies seccomp filters to it.
unsafe fn checks_in_the_child(
    allow: &[sock_filter],
    clone3: &[sock_filter],
    x32: &[sock_filter],
    out: i32,
) -> ! {
    // SAFETY: system calls on this child only, with valid arguments.
    unsafe {
        // Read before the filters: neither is on the list.
        let parent = libc::getppid();
        let nice = libc::getpriority(libc::PRIO_PROCESS, 0);
        let mut fds = [0_i32; 2];
        libc::pipe(fds.as_mut_ptr());
        // The order the worker applies them in: the allow-list last.
        if seccompiler::apply_filter(clone3).is_err() {
            libc::_exit(100);
        }
        if !x32.is_empty() && seccompiler::apply_filter(x32).is_err() {
            libc::_exit(101);
        }
        if seccompiler::apply_filter(allow).is_err() {
            libc::_exit(102);
        }
        let errno = || *libc::__errno_location();
        // The allow-list answers EPERM, exactly: an EACCES from elsewhere (an
        // LSM refusing execmem, Landlock) must not pass for it (review 6).
        let refused = |result: i64| result == -1 && errno() == libc::EPERM;
        let not_refused = |result: i64| result != -1 || errno() != libc::EPERM;
        let mut passed = 0_u64;
        let mut bit = 0_u32;
        let mut mark = |ok: bool| {
            if ok {
                passed |= 1 << bit;
            }
            bit += 1;
        };
        let null = std::ptr::null::<u8>();
        // Refused.
        mark(refused(i64::from(libc::kill(parent, 0))));
        mark(refused(i64::from(libc::fcntl(
            fds[0],
            libc::F_SETOWN,
            parent,
        ))));
        mark(refused(i64::from(libc::fcntl(fds[0], 10, 9))));
        let mut info: libc::siginfo_t = std::mem::zeroed();
        mark(refused(libc::syscall(
            libc::SYS_rt_sigqueueinfo,
            parent,
            0,
            &raw mut info,
        )));
        let mut limit: libc::rlimit = std::mem::zeroed();
        mark(refused(libc::syscall(
            libc::SYS_prlimit64,
            parent,
            libc::RLIMIT_AS,
            null,
            &raw mut limit,
        )));
        let flags = libc::MAP_PRIVATE | libc::MAP_ANONYMOUS;
        let exec = libc::mmap(
            std::ptr::null_mut(),
            4096,
            libc::PROT_READ | libc::PROT_EXEC,
            flags,
            -1,
            0,
        );
        mark(exec == libc::MAP_FAILED && errno() == libc::EPERM);
        let forked = libc::fork();
        if forked == 0 {
            libc::_exit(0);
        }
        mark(forked == -1 && errno() == libc::EPERM);
        mark(refused(libc::syscall(
            libc::SYS_memfd_create,
            c"fill".as_ptr(),
            0,
        )));
        mark(refused(libc::syscall(
            libc::SYS_setpriority,
            0,
            parent,
            nice,
        )));
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        libc::CPU_SET(0, &mut set);
        mark(refused(libc::syscall(
            libc::SYS_sched_setaffinity,
            0,
            std::mem::size_of::<libc::cpu_set_t>(),
            &raw const set,
        )));
        mark(if cfg!(target_arch = "x86_64") {
            libc::syscall(libc::SYS_getpid | 0x4000_0000) == -1
                && matches!(errno(), libc::EACCES | libc::EPERM)
        } else {
            true
        });
        mark(refused(i64::from(libc::ioctl(
            fds[0],
            0x8901,
            &raw const parent,
        ))));
        mark(refused(libc::syscall(libc::SYS_setpriority, 2, 0, nice)));
        mark(refused(libc::syscall(libc::SYS_ioprio_set, 3, 0, 0)));
        mark(refused(libc::syscall(libc::SYS_fchmod, fds[0], 0o600)));
        mark(refused(libc::syscall(
            libc::SYS_fchmodat,
            libc::AT_FDCWD,
            c"/".as_ptr(),
            0o755,
            0,
        )));
        mark(refused(libc::syscall(
            libc::SYS_utimensat,
            fds[0],
            null,
            null,
            0,
        )));
        mark(refused(libc::syscall(
            libc::SYS_fsetxattr,
            fds[0],
            c"user.x".as_ptr(),
            c"v".as_ptr(),
            1_usize,
            0,
        )));
        mark(refused(libc::syscall(
            libc::SYS_shmget,
            0,
            4096_usize,
            0o600,
        )));
        mark(refused(libc::syscall(
            libc::SYS_mq_open,
            c"signex-test".as_ptr(),
            libc::O_RDONLY,
            0,
            null,
        )));
        mark(refused(libc::syscall(
            libc::SYS_migrate_pages,
            parent,
            0_usize,
            null,
            null,
        )));
        mark(refused(i64::from(libc::fcntl(fds[0], 1024, 0))));
        mark(refused(libc::syscall(
            libc::SYS_socket,
            libc::AF_UNIX,
            libc::SOCK_STREAM,
            0,
        )));
        mark(refused(libc::syscall(libc::SYS_chdir, c"/".as_ptr())));
        mark(refused(libc::syscall(libc::SYS_sync)));
        mark(refused(libc::syscall(libc::SYS_getpriority, 0, 0)));
        // Allowed.
        mark(libc::syscall(libc::SYS_clone3, null, 0_usize) == -1 && errno() == libc::ENOSYS);
        mark(libc::fcntl(fds[0], libc::F_GETFL) != -1);
        mark(
            libc::syscall(
                libc::SYS_prlimit64,
                0,
                libc::RLIMIT_AS,
                null,
                &raw mut limit,
            ) == 0,
        );
        let rw = libc::mmap(
            std::ptr::null_mut(),
            4096,
            libc::PROT_READ | libc::PROT_WRITE,
            flags,
            -1,
            0,
        );
        mark(rw != libc::MAP_FAILED);
        mark(libc::mprotect(rw, 4096, libc::PROT_READ) == 0);
        mark(libc::munmap(rw, 4096) == 0);
        mark(libc::syscall(libc::SYS_setpriority, 0, 0, nice) == 0);
        let byte = [7_u8];
        let mut back = [0_u8];
        let wrote = libc::write(fds[1], byte.as_ptr().cast(), 1) == 1;
        let mut queued: libc::c_int = 0;
        let fionread = libc::ioctl(fds[0], 0x541B, &raw mut queued) == 0 && queued == 1;
        let read = libc::read(fds[0], back.as_mut_ptr().cast(), 1) == 1 && back == byte;
        mark(wrote && read);
        mark(fionread);
        let mut termios: libc::termios = std::mem::zeroed();
        mark(not_refused(i64::from(libc::ioctl(
            fds[0],
            0x5401,
            &raw mut termios,
        ))));
        let status = libc::openat(
            libc::AT_FDCWD,
            c"/proc/self/status".as_ptr(),
            libc::O_RDONLY,
        );
        mark(status >= 0 && libc::close(status) == 0);
        let mut stat: libc::stat = std::mem::zeroed();
        mark(
            libc::syscall(
                libc::SYS_newfstatat,
                libc::AT_FDCWD,
                c"/".as_ptr(),
                &raw mut stat,
                0,
            ) == 0,
        );
        let dir = libc::openat(
            libc::AT_FDCWD,
            c"/".as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY,
        );
        let mut entries = [0_u8; 512];
        mark(dir >= 0 && libc::syscall(libc::SYS_getdents64, dir, entries.as_mut_ptr(), 512) > 0);
        let mut random = [0_u8; 8];
        mark(libc::syscall(libc::SYS_getrandom, random.as_mut_ptr(), 8_usize, 0) == 8);
        let mut now: libc::timespec = std::mem::zeroed();
        mark(libc::clock_gettime(libc::CLOCK_MONOTONIC, &raw mut now) == 0);
        let nap = libc::timespec {
            tv_sec: 0,
            tv_nsec: 1000,
        };
        mark(libc::nanosleep(&raw const nap, std::ptr::null_mut()) == 0);
        mark(libc::syscall(libc::SYS_getpid) > 0);
        let gone = c"/nonexistent-signex-seccomp-test";
        mark(not_refused(libc::syscall(
            libc::SYS_unlinkat,
            libc::AT_FDCWD,
            gone.as_ptr(),
            0,
        )));
        mark(not_refused(libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            gone.as_ptr(),
            libc::AT_FDCWD,
            c"/nonexistent-signex-seccomp-test-2".as_ptr(),
            0,
        )));
        mark(libc::dup(fds[0]) >= 0);
        // The process's identity, read as a normal program reads it.
        mark(libc::syscall(libc::SYS_getppid) == i64::from(parent));
        mark(libc::syscall(libc::SYS_getpgid, parent) > 0);
        mark(libc::syscall(libc::SYS_getsid, 0) > 0);
        let mut groups: [libc::gid_t; 64] = [0; 64];
        mark(libc::syscall(libc::SYS_getgroups, 64, groups.as_mut_ptr()) >= 0);
        let mut ids: [libc::uid_t; 3] = [0; 3];
        let [r, e, s] = ids.each_mut().map(std::ptr::from_mut);
        mark(libc::syscall(libc::SYS_getresuid, r, e, s) == 0);
        mark(libc::syscall(libc::SYS_getresgid, r, e, s) == 0);
        mark(
            [
                libc::SYS_getuid,
                libc::SYS_geteuid,
                libc::SYS_getgid,
                libc::SYS_getegid,
            ]
            .into_iter()
            .all(|call| libc::syscall(call) >= 0),
        );
        #[cfg(target_arch = "x86_64")]
        mark(libc::syscall(libc::SYS_getpgrp) > 0);
        #[cfg(not(target_arch = "x86_64"))]
        mark(true);
        // Review 5, minor 2 and nits: W^X on a mapping made writable,
        // the raw process calls, a thread start, locks, limits set.
        let page = libc::mmap(
            std::ptr::null_mut(),
            4096,
            libc::PROT_READ | libc::PROT_WRITE,
            flags,
            -1,
            0,
        );
        mark(
            page != libc::MAP_FAILED
                && refused(i64::from(libc::mprotect(
                    page,
                    4096,
                    libc::PROT_READ | libc::PROT_EXEC,
                ))),
        );
        #[cfg(target_arch = "x86_64")]
        mark(refused(libc::syscall(libc::SYS_fork)) && refused(libc::syscall(libc::SYS_vfork)));
        #[cfg(not(target_arch = "x86_64"))]
        mark(true);
        const STACK: usize = 64 << 10;
        let stack = libc::mmap(
            std::ptr::null_mut(),
            STACK,
            libc::PROT_READ | libc::PROT_WRITE,
            flags,
            -1,
            0,
        );
        let top = stack.cast::<u8>().add(STACK).cast();
        let vfork = libc::CLONE_VM | libc::CLONE_VFORK | libc::SIGCHLD;
        mark(
            stack != libc::MAP_FAILED
                && refused(i64::from(libc::clone(
                    ends,
                    top,
                    vfork,
                    std::ptr::null_mut(),
                ))),
        );
        let thread = libc::CLONE_THREAD | libc::CLONE_VM | libc::CLONE_SIGHAND;
        mark(libc::clone(ends, top, thread, std::ptr::null_mut()) > 0);
        let mut lock: libc::flock = std::mem::zeroed();
        lock.l_type = libc::F_RDLCK as libc::c_short;
        let read_fd = libc::openat(
            libc::AT_FDCWD,
            c"/proc/self/status".as_ptr(),
            libc::O_RDONLY,
        );
        mark(
            read_fd >= 0
                && refused(i64::from(libc::fcntl(
                    read_fd,
                    libc::F_SETLK,
                    &raw const lock,
                )))
                && refused(i64::from(libc::fcntl(
                    read_fd,
                    libc::F_SETLKW,
                    &raw const lock,
                ))),
        );
        let mut lowered = limit;
        lowered.rlim_cur = lowered.rlim_cur.min(1 << 30);
        mark(refused(libc::syscall(
            libc::SYS_prlimit64,
            0,
            libc::RLIMIT_AS,
            &raw const lowered,
            null,
        )));
        // Review of PR #3276, major 1: no folder its owner cannot list,
        // write and enter; one with the owner's rwx reaches the kernel; no
        // umask that would take the owner's bits.
        let missing = c"/nonexistent-signex-seccomp-test/h";
        mark(refused(libc::syscall(
            libc::SYS_mkdirat,
            libc::AT_FDCWD,
            missing.as_ptr(),
            0o300,
        )));
        mark(not_refused(libc::syscall(
            libc::SYS_mkdirat,
            libc::AT_FDCWD,
            missing.as_ptr(),
            0o750,
        )));
        mark(refused(libc::syscall(libc::SYS_umask, 0o077)));
        let bytes = passed.to_ne_bytes();
        libc::write(out, bytes.as_ptr().cast(), 8);
        libc::_exit(0);
    }
}
