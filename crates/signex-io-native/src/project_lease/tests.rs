//! The `ProjectLease` port through its trait: what every adapter owes, run
//! against the native one and one in memory, and the native one's files.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use signex_io::{
    ChannelAccess, ChannelToken, LeaseFence, OpenProjects, ProjectClaim, ProjectHold,
    ProjectHolder, ProjectLease, Reply, RunningApp, StoreKey,
};

use super::NativeProjectLease;
use crate::tests_ports::answer;

const BOOT: &str = "cccccccccccccccc";
const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn key(path: &Path) -> StoreKey {
    StoreKey::root(path.as_os_str().as_encoded_bytes()).expect("a path is a key")
}

/// The windows on each project, or `-1` for the one headless run.
type Holders = Arc<Mutex<BTreeMap<String, i32>>>;

/// A lease in memory: the same rules with no file.
#[derive(Default)]
struct MemoryLease(Holders);

#[derive(Debug)]
struct MemoryHold {
    holders: Holders,
    project: String,
    step: i32,
}

impl ProjectHold for MemoryHold {
    fn fence(&self) -> LeaseFence {
        LeaseFence(0)
    }
}

impl Drop for MemoryHold {
    fn drop(&mut self) {
        if let Some(count) = self.holders.lock().unwrap().get_mut(&self.project) {
            *count -= self.step;
        }
    }
}

impl MemoryLease {
    /// Take `step` (a window 1, a run -1) when `allowed` of the count now.
    fn take(
        &self,
        project: &StoreKey,
        step: i32,
        allowed: fn(i32) -> bool,
    ) -> Option<Box<dyn ProjectHold>> {
        let project = project.to_string();
        let mut holders = self.0.lock().unwrap();
        let count = holders.entry(project.clone()).or_default();
        allowed(*count).then(|| {
            *count += step;
            Box::new(MemoryHold {
                holders: Arc::clone(&self.0),
                project,
                step,
            }) as Box<dyn ProjectHold>
        })
    }
}

impl ProjectLease for MemoryLease {
    fn look_up(&self, project: StoreKey, reply: Reply<Result<ProjectHolder, String>>) {
        let count = self.0.lock().unwrap().get(&project.to_string()).copied();
        reply.send(Ok(match count.unwrap_or(0) {
            0 => ProjectHolder::Free,
            -1 => ProjectHolder::HeadlessRun {
                pid: std::process::id(),
            },
            _ => ProjectHolder::NotListening { pid: None },
        }));
    }

    fn remove_stale(&self, _project: StoreKey, reply: Reply<Result<(), String>>) {
        reply.send(Ok(()));
    }

    fn hold(&self, project: StoreKey, reply: Reply<Result<Box<dyn ProjectHold>, String>>) {
        let held = self.take(&project, -1, |count| count == 0);
        reply.send(held.ok_or_else(|| "held".to_string()));
    }

    fn claim(&self, project: StoreKey, reply: Reply<ProjectClaim>) {
        reply.send(match self.take(&project, 1, |count| count >= 0) {
            Some(hold) => ProjectClaim::Held(hold),
            None => ProjectClaim::HeldByRun {
                pid: Some(std::process::id()),
                listing: String::new(),
            },
        });
    }

    fn list(&self, _open: OpenProjects, reply: Reply<Result<(), String>>) {
        reply.send(Ok(()));
    }

    fn open_channel(&self, _boot: String, _: ChannelToken, reply: Reply<Result<String, String>>) {
        reply.send(Err("nothing to listen at".to_string()));
    }

    fn protect_channel(&self, _boot: String, reply: Reply<Result<(), String>>) {
        reply.send(Err("nothing listens".to_string()));
    }

    fn channel_access(&self, _app: RunningApp, reply: Reply<Result<ChannelAccess, String>>) {
        reply.send(Err("nothing listens".to_string()));
    }

    fn close_channel(&self, _boot: String, _listing: bool, reply: Reply<Vec<String>>) {
        reply.send(Vec::new());
    }
}

/// A run excludes every other holder, windows share, and a drop releases.
fn excludes_shares_and_releases(lease: &dyn ProjectLease, project: &StoreKey) {
    let hold = || answer(|reply| lease.hold(project.clone(), reply)).expect("answered");
    let claim = || answer(|reply| lease.claim(project.clone(), reply)).expect("answered");
    let holder = || {
        answer(|reply| lease.look_up(project.clone(), reply))
            .expect("answered")
            .expect("looked up")
    };

    assert_eq!(holder(), ProjectHolder::Free);
    let run = hold().expect("nobody has it");
    assert!(hold().is_err(), "two runs hold one project");
    let us = std::process::id();
    assert!(matches!(claim(), ProjectClaim::HeldByRun { pid: Some(pid), .. } if pid == us));
    assert_eq!(holder(), ProjectHolder::HeadlessRun { pid: us });
    drop(run);
    assert_eq!(holder(), ProjectHolder::Free);

    let (ProjectClaim::Held(first), ProjectClaim::Held(second)) = (claim(), claim()) else {
        panic!("two windows could not share the project");
    };
    assert_eq!(first.fence(), second.fence());
    assert!(hold().is_err(), "a run took a project two windows have");
    drop(first);
    assert!(hold().is_err(), "a run took a project one window has");
    assert_eq!(holder(), ProjectHolder::NotListening { pid: None });
    drop(second);
    assert!(hold().is_ok(), "nobody has it any more");
}

#[test]
fn a_run_excludes_every_holder_windows_share_and_a_drop_releases_on_every_adapter() {
    let root = tempfile::tempdir().expect("a temp folder");
    let project = root.path().join("P.snxprj");
    std::fs::write(&project, "{}").expect("a project file");
    let native = NativeProjectLease::in_folder(root.path().join("run"), Vec::new());

    excludes_shares_and_releases(&native, &key(&project));
    excludes_shares_and_releases(&MemoryLease::default(), &key(&project));
}

/// A project whose path does not resolve is claimed by nobody and says so.
#[test]
fn a_claim_of_a_project_that_is_not_there_is_unresolved() {
    let root = tempfile::tempdir().expect("a temp folder");
    let native = NativeProjectLease::in_folder(root.path().join("run"), Vec::new());
    let gone = key(&root.path().join("Gone.snxprj"));
    let claim = answer(|reply| native.claim(gone, reply)).expect("answered");
    assert!(matches!(claim, ProjectClaim::Unresolved), "{claim:?}");
}

/// The channel of a boot is its token file and endpoint, both gone once it
/// closes. The close waits for a listing in progress.
#[test]
fn a_channel_keeps_its_token_until_it_closes_and_the_close_waits_for_a_listing() {
    let root = tempfile::tempdir().expect("a temp folder");
    let dir = root.path().join("run");
    let native = NativeProjectLease::in_folder(dir.clone(), Vec::new());
    let opened = answer(|reply| native.open_channel(BOOT.into(), ChannelToken::new(TOKEN), reply));
    let endpoint = opened.expect("answered").expect("opened");
    assert!(endpoint.contains(BOOT), "{endpoint}");
    let token = dir.join(format!("{BOOT}.token"));
    assert_eq!(std::fs::read_to_string(&token).expect("a token"), TOKEN);

    std::thread::scope(|scope| {
        let listing = native.listed.lock().expect("the listing lock");
        let closing =
            scope.spawn(|| answer(|reply| native.close_channel(BOOT.into(), true, reply)));
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(!closing.is_finished(), "it closed during a listing");
        assert!(token.exists());
        drop(listing);
        assert_eq!(closing.join().expect("closed"), Ok(Vec::new()));
    });
    assert!(!token.exists(), "the token outlived its channel");
}

/// A boot id names files: one of another form reaches none.
#[test]
fn an_app_whose_id_is_not_a_boot_id_is_not_attached_to() {
    let root = tempfile::tempdir().expect("a temp folder");
    let native = NativeProjectLease::in_folder(root.path().join("run"), Vec::new());
    std::fs::write(root.path().join("evil.token"), TOKEN).expect("a planted token");
    let app = RunningApp {
        pid: 1,
        boot_id: "../evil".into(),
        protocol: None,
    };
    let access = answer(|reply| native.channel_access(app, reply)).expect("answered");
    assert!(access.is_err(), "{access:?}");
}

/// An app found in another runtime folder of the user keeps its token there.
#[cfg(unix)]
#[test]
fn the_token_of_an_app_in_another_runtime_folder_is_read_there() {
    let root = tempfile::tempdir().expect("a temp folder");
    let other = root.path().join("other-run");
    let theirs = NativeProjectLease::in_folder(other.clone(), Vec::new());
    let endpoint =
        answer(|reply| theirs.open_channel(BOOT.into(), ChannelToken::new(TOKEN), reply))
            .expect("answered")
            .expect("opened");
    let _listening = std::os::unix::net::UnixListener::bind(&endpoint).expect("a socket");

    let ours = NativeProjectLease::in_folder(root.path().join("run"), vec![other]);
    let app = RunningApp {
        pid: 1,
        boot_id: BOOT.into(),
        protocol: None,
    };
    let access = answer(|reply| ours.channel_access(app, reply))
        .expect("answered")
        .expect("its own token");
    assert_eq!(access.endpoint, endpoint);
    assert_eq!(access.token.as_str(), TOKEN);
}
