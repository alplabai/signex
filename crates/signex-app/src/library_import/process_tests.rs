//! The converter's process group is only signalled while the converter
//! itself still holds it (#3784): an exit is seen without reaping, so the
//! group kill that follows a run can never reach a group id the system has
//! handed out again.

use std::time::{Duration, Instant};

use super::process::{ProcessGroup, Running};
use super::run_tests::sh;

/// Whether `pid` is our child that has exited and is not yet reaped.
fn unreaped(pid: u32) -> bool {
    let id = libc::id_t::try_from(pid).expect("pid fits id_t");
    // SAFETY: a zeroed siginfo_t is a valid out-buffer for waitid.
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    let options = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
    // SAFETY: waitid only writes `info`; WNOWAIT leaves the child unreaped.
    let found = unsafe { libc::waitid(libc::P_PID, id, &mut info, options) };
    // SAFETY: waitid filled `info` (or it is still zeroed).
    found == 0 && unsafe { info.si_pid() } != 0
}

/// Start `body` as a fake converter and wait until `try_wait` reports its
/// exit; hands back the run and the converter's pid.
fn exited(dir: &std::path::Path, body: &str) -> (Running, u32, std::process::ExitStatus) {
    let command = sh(dir, body);
    let mut running =
        Running::spawn(&command, &command.leading_args, dir, 1 << 16).expect("converter starts");
    let group = ProcessGroup::default();
    running.publish(&group);
    let pid = group.current().expect("published while it runs");
    let started = Instant::now();
    let status = loop {
        if let Some(status) = running.try_wait().expect("try_wait") {
            break status;
        }
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "converter never exited"
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(
        group.current().is_none(),
        "unpublished once its exit is seen"
    );
    (running, pid, status)
}

/// Seeing the converter exit must not reap it: until the group kill that
/// follows, its pid holds the group id, so that id cannot be reused.
#[test]
fn an_exited_converter_is_not_reaped_before_its_group_is_killed() {
    let dir = tempfile::tempdir().unwrap();
    let (running, pid, status) = exited(dir.path(), "exit 3\n");
    assert_eq!(status.code(), Some(3), "the exit status is the converter's");
    assert!(
        unreaped(pid),
        "the exited converter is still unreaped, holding its group id"
    );
    running.kill_group();
    drop(running);
}

/// Once the run is done with it, the converter is reaped: no zombie is
/// left behind.
#[test]
fn a_finished_run_leaves_no_unreaped_converter() {
    let dir = tempfile::tempdir().unwrap();
    let (mut running, pid, _) = exited(dir.path(), "exit 0\n");
    running.drain_after_exit(&mut |_| {});
    running.kill_group();
    drop(running);
    assert!(!unreaped(pid), "reaped by the time the run lets go of it");
}
