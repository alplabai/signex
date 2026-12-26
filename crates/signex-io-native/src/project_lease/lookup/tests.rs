//! #1924 PR B: the client side. Who holds a project is read from the registry
//! with the checks a client owes; a planted entry never makes it connect
//! anywhere but the endpoint its boot id names, and a token file that is a
//! link, wide or not a token is not read. (Unix only: it plants sockets.)

use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};

use signex_io::ProjectHolder;

use super::super::channel::{self, endpoint_name};
use super::super::files::{self, REGISTRY_DIR};
use super::super::registry::{self, Entry, FORMAT, Kind};
use super::{hold_checked, hold_with, lookup_with, remove_stale};

/// Boot ids of the right form.
const CC: &str = "cccccccccccccccc";
const EE: &str = "eeeeeeeeeeeeeeee";
const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
/// Above every system's process id limit.
const DEAD_PID: u32 = 2_000_000_000;

struct Fixture {
    _root: tempfile::TempDir,
    dir: PathBuf,
    project: PathBuf,
    /// The windows' shared locks on the project, which a running app holds.
    windows: std::cell::RefCell<Vec<std::fs::File>>,
}

fn fixture() -> Fixture {
    let root = tempfile::Builder::new()
        .prefix("snx-1924c")
        .tempdir()
        .expect("temp dir");
    let dir = root.path().join("run");
    files::prepare_dir(&dir).expect("runtime dir");
    files::prepare_dir(&dir.join(REGISTRY_DIR)).expect("registry dir");
    let project = root.path().join("P.snxprj");
    std::fs::write(&project, "{}").unwrap();
    Fixture {
        _root: root,
        dir,
        project,
        windows: std::cell::RefCell::new(Vec::new()),
    }
}

impl Fixture {
    fn entry_file(&self) -> PathBuf {
        registry::entry_path(&self.dir, &std::fs::canonicalize(&self.project).unwrap())
    }

    fn canonical(&self) -> String {
        std::fs::canonicalize(&self.project)
            .unwrap()
            .to_string_lossy()
            .into_owned()
    }

    fn entry(&self, kind: Kind, pid: u32, boot_id: &str) -> Entry {
        let socket = match kind {
            Kind::Gui => endpoint_name(&self.dir, boot_id),
            Kind::Headless => String::new(),
        };
        Entry {
            format: FORMAT,
            kind,
            project: self.canonical(),
            pid,
            socket,
            boot_id: boot_id.into(),
            protocol: None,
        }
    }

    fn plant(&self, entry: &Entry) {
        let text = serde_json::to_string(entry).unwrap();
        std::fs::write(self.entry_file(), text).unwrap();
    }

    /// An app of this process listening where its boot id says, with its
    /// token file and its entry, and its window's lock on the project.
    fn live_app(&self, boot_id: &str) -> UnixListener {
        let listener = UnixListener::bind(endpoint_name(&self.dir, boot_id)).unwrap();
        listener.set_nonblocking(true).unwrap();
        self.write_token(boot_id, 0o600);
        self.plant(&self.entry(Kind::Gui, std::process::id(), boot_id));
        self.open_in_a_window();
        listener
    }

    /// A window that has the project open: its shared lock.
    fn open_in_a_window(&self) {
        let canonical = std::fs::canonicalize(&self.project).unwrap();
        match registry::claim_shared(&self.dir, &canonical) {
            Ok(lock) => self.windows.borrow_mut().push(lock),
            Err(_) => panic!("a window could not claim the project"),
        }
    }

    /// Every window closes (or the apps crash): no lock is held any more.
    fn close_every_window(&self) {
        self.windows.borrow_mut().clear();
    }

    fn token_file(&self, boot_id: &str) -> PathBuf {
        self.dir.join(format!("{boot_id}.token"))
    }

    fn write_token(&self, boot_id: &str, mode: u32) {
        let path = self.token_file(boot_id);
        std::fs::write(&path, TOKEN).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    fn lookup(&self) -> ProjectHolder {
        lookup_with(&self.dir, &self.project, &[]).expect("a lookup")
    }
}

/// Take every connection waiting on `listener` (a liveness probe connects and
/// closes): what is left is a connection made after this call.
fn drain(listener: &UnixListener) {
    while listener.accept().is_ok() {}
}

fn nobody_connected(listener: &UnixListener) -> bool {
    matches!(
        listener.accept(),
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock
    )
}

#[test]
fn no_entry_is_free_a_live_app_is_found_and_a_live_headless_run_holds() {
    let fx = fixture();
    assert!(matches!(fx.lookup(), ProjectHolder::Free), "no entry");
    let nothing = tempfile::tempdir().unwrap();
    let absent = lookup_with(&nothing.path().join("never"), &fx.project, &[]).unwrap();
    assert!(matches!(absent, ProjectHolder::Free), "no runtime folder");

    let _app = fx.live_app(CC);
    let ProjectHolder::App(peer) = fx.lookup() else {
        panic!("a live app was not found");
    };
    assert_eq!(peer.pid, std::process::id());

    // The window closes. A headless run holds its lock: live, as long as it does.
    std::fs::remove_file(fx.entry_file()).unwrap();
    fx.close_every_window();
    let run = hold_with(&fx.dir, &fx.project, &[]).expect("a hold");
    let pid = std::process::id();
    assert!(matches!(fx.lookup(), ProjectHolder::HeadlessRun { pid: held } if held == pid));
    // A second run cannot hold what the first does.
    let why = hold_with(&fx.dir, &fx.project, &[]).unwrap_err();
    assert!(why.contains("held by another signex-cli run"), "{why}");
    drop(run);

    // Process 1 is always running, but holds no lock: its entry is a dead
    // run's whose process id was reused.
    fx.plant(&fx.entry(Kind::Headless, 1, CC));
    assert!(matches!(fx.lookup(), ProjectHolder::Stale));
}

#[test]
fn an_entry_in_a_newer_format_is_not_touched_by_a_lookup_or_a_hold() {
    let fx = fixture();
    let newer = Entry {
        format: FORMAT + 1,
        ..fx.entry(Kind::Gui, DEAD_PID, CC)
    };
    fx.plant(&newer);
    let before = std::fs::read(fx.entry_file()).unwrap();
    let why = lookup_with(&fx.dir, &fx.project, &[]).unwrap_err();
    assert!(why.contains("newer than this signex-cli reads"), "{why}");
    let why = hold_with(&fx.dir, &fx.project, &[]).unwrap_err();
    assert!(why.contains("newer format"), "{why}");
    assert_eq!(std::fs::read(fx.entry_file()).unwrap(), before);
}

/// A hold removes its entry and leaves its (empty) lock file: deleting a file
/// that is locked lets a second run lock the unlinked one.
#[test]
fn a_hold_leaves_its_lock_file_in_place() {
    let fx = fixture();
    let run = hold_with(&fx.dir, &fx.project, &[]).expect("held");
    let lock = fx
        .dir
        .join(REGISTRY_DIR)
        .join(fx.entry_file().file_name().unwrap())
        .with_extension("lock");
    assert!(lock.exists());
    drop(run);
    assert!(!fx.entry_file().exists(), "the entry outlived the run");
    assert!(lock.exists(), "the lock file was deleted");
    // And the next run holds again.
    drop(hold_with(&fx.dir, &fx.project, &[]).expect("held again"));
}

#[test]
fn an_entry_is_stale_only_when_no_window_holds_the_project_and_attachable_only_when_it_checks_out()
{
    let fx = fixture();
    let _app = fx.live_app(CC);
    let live = fx.entry(Kind::Gui, std::process::id(), CC);
    let bad = [
        (
            "a dead pid",
            Entry {
                pid: DEAD_PID,
                ..live.clone()
            },
        ),
        (
            "a malformed boot id",
            Entry {
                boot_id: "cc".into(),
                ..live.clone()
            },
        ),
        (
            "another project",
            Entry {
                project: "/another/Project.snxprj".into(),
                ..live.clone()
            },
        ),
        (
            "a socket the boot id does not name",
            Entry {
                socket: "/tmp/elsewhere.sock".into(),
                ..live.clone()
            },
        ),
        (
            "a dead headless run",
            fx.entry(Kind::Headless, DEAD_PID, EE),
        ),
    ];
    // A window holds the project: whatever the entry says, it is not stale
    // (the project is open), and nothing is attached to that does not check out.
    for (why, entry) in &bad {
        fx.plant(entry);
        assert!(
            !matches!(fx.lookup(), ProjectHolder::Stale | ProjectHolder::App(_)),
            "{why}: {:?}",
            fx.lookup()
        );
    }
    fx.plant(&live);
    assert!(matches!(fx.lookup(), ProjectHolder::App(_)), "the live app");
    // No window holds it any more: every one of those entries is stale.
    fx.close_every_window();
    for (why, entry) in &bad {
        fx.plant(entry);
        assert!(matches!(fx.lookup(), ProjectHolder::Stale), "{why}");
    }
    fx.plant(&live);
    assert!(
        matches!(fx.lookup(), ProjectHolder::Stale),
        "the app is gone"
    );
}

/// Someone has the project open but no entry says who: nothing to attach to,
/// and not free.
#[test]
fn a_held_project_with_no_entry_is_not_free() {
    let fx = fixture();
    fx.open_in_a_window();
    assert!(
        matches!(fx.lookup(), ProjectHolder::NotListening { pid: None }),
        "{:?}",
        fx.lookup()
    );
    fx.close_every_window();
    assert!(matches!(fx.lookup(), ProjectHolder::Free));
}

/// An entry is data another process wrote: whatever socket it names is never
/// connected to, not even to see if it answers.
#[test]
fn a_planted_entry_naming_another_socket_is_not_attached_to_and_that_socket_is_never_touched() {
    let fx = fixture();
    let planted_path = fx.dir.join("planted.sock");
    let planted = UnixListener::bind(&planted_path).unwrap();
    planted.set_nonblocking(true).unwrap();
    // The boot id's own endpoint is a live app, the entry names the other one.
    let _app = fx.live_app(CC);
    let entry = Entry {
        socket: planted_path.to_string_lossy().into_owned(),
        ..fx.entry(Kind::Gui, std::process::id(), CC)
    };
    fx.plant(&entry);
    assert!(matches!(fx.lookup(), ProjectHolder::NotListening { .. }));

    // A live app's entry never leads the client anywhere but its own endpoint.
    fx.plant(&fx.entry(Kind::Gui, std::process::id(), CC));
    let ProjectHolder::App(peer) = fx.lookup() else {
        panic!("a live app was not found");
    };
    channel::access(&fx.dir, &peer.boot_id).expect("the app's own endpoint is used");
    assert!(
        nobody_connected(&planted),
        "the planted socket was connected to"
    );
}

#[test]
fn a_stale_entry_is_removed_only_if_it_is_still_stale_and_a_plain_file_of_ours() {
    let fx = fixture();
    let dead = fx.entry(Kind::Gui, DEAD_PID, CC);
    fx.plant(&dead);
    assert_eq!(fx.lookup(), ProjectHolder::Stale);
    remove_stale(&fx.dir, &fx.project).expect("removed");
    assert!(!fx.entry_file().exists());

    // Rewritten by a live app between the look and the removal: kept.
    fx.plant(&dead);
    assert_eq!(fx.lookup(), ProjectHolder::Stale);
    let _app = fx.live_app(EE);
    remove_stale(&fx.dir, &fx.project).expect("left alone");
    assert!(
        fx.entry_file().exists(),
        "an entry that changed was removed"
    );

    // A link in the entry's place is not read, so it is never removed.
    fx.close_every_window();
    std::fs::remove_file(fx.entry_file()).unwrap();
    let target = fx.dir.join("precious");
    std::fs::write(&target, serde_json::to_string(&dead).unwrap()).unwrap();
    symlink(&target, fx.entry_file()).unwrap();
    assert!(matches!(fx.lookup(), ProjectHolder::Free));
    assert!(
        fx.entry_file()
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(target.exists());
}

#[test]
fn a_token_file_that_is_a_link_wide_or_not_a_token_is_not_read_and_nothing_connects() {
    let fx = fixture();
    let app = fx.live_app(CC);
    let ProjectHolder::App(peer) = fx.lookup() else {
        panic!("a live app was not found");
    };
    drain(&app);
    let refused = |why: &str, expected: &str| {
        let error = match channel::access(&fx.dir, &peer.boot_id) {
            Ok(_) => panic!("{why}: attached"),
            Err(error) => error,
        };
        assert!(error.contains(expected), "{why}: {error}");
        assert!(nobody_connected(&app), "{why}: it connected anyway");
    };

    for wide in [0o644, 0o640, 0o604] {
        fx.write_token(CC, wide);
        refused("a wide token file", "mode 0600");
    }
    fx.write_token(CC, 0o600);
    std::fs::write(fx.token_file(CC), "not a token").unwrap();
    refused("a file that is not a token", "is not a session token");

    let real = fx.dir.join("real.token");
    std::fs::write(&real, TOKEN).unwrap();
    std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::remove_file(fx.token_file(CC)).unwrap();
    symlink(&real, fx.token_file(CC)).unwrap();
    refused("a link", "cannot be opened");

    std::fs::remove_file(fx.token_file(CC)).unwrap();
    refused("no token file", "cannot be opened");
    fx.write_token(CC, 0o600);
    channel::access(&fx.dir, &peer.boot_id).expect("a private token file is read");
}

/// A runtime folder other users can enter is not trusted with anything.
#[test]
fn a_runtime_folder_with_wider_permissions_is_refused() {
    let fx = fixture();
    std::fs::set_permissions(&fx.dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    let why = lookup_with(&fx.dir, &fx.project, &[]).unwrap_err();
    assert!(why.contains("wider than 700"), "{why}");
}

#[test]
fn a_headless_hold_is_an_entry_that_dropping_it_removes_even_by_a_panic() {
    let fx = fixture();
    let hold = hold_with(&fx.dir, &fx.project, &[]).expect("held");
    let text = std::fs::read_to_string(fx.entry_file()).unwrap();
    let entry: Entry = serde_json::from_str(&text).unwrap();
    assert_eq!(
        (entry.kind, entry.pid),
        (Kind::Headless, std::process::id())
    );
    assert_eq!(entry.format, FORMAT);
    assert!(entry.socket.is_empty(), "a headless run has no endpoint");
    assert_eq!(entry.project, fx.canonical());
    assert_eq!(
        std::fs::metadata(fx.entry_file())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    assert!(matches!(fx.lookup(), ProjectHolder::HeadlessRun { .. }));
    drop(hold);
    assert!(!fx.entry_file().exists(), "the hold outlived its run");

    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _hold = hold_with(&fx.dir, &fx.project, &[]).expect("held");
        panic!("the run failed");
    }));
    assert!(unwound.is_err());
    assert!(!fx.entry_file().exists(), "an error left the project held");
}

#[test]
fn a_hold_takes_over_a_stale_entry_leaves_a_live_holder_and_never_removes_anothers() {
    let fx = fixture();
    fx.plant(&fx.entry(Kind::Gui, DEAD_PID, CC));
    let hold = hold_with(&fx.dir, &fx.project, &[]).expect("a stale entry is taken over");

    // The entry now belongs to another live run: dropping ours leaves it.
    let theirs = fx.entry(Kind::Headless, 1, EE);
    fx.plant(&theirs);
    drop(hold);
    assert_eq!(
        serde_json::from_str::<Entry>(&std::fs::read_to_string(fx.entry_file()).unwrap()).unwrap(),
        theirs
    );

    // And another live app's entry is not held over (process 1 is not us).
    let _app = fx.live_app(CC);
    fx.plant(&fx.entry(Kind::Gui, 1, CC));
    let why = hold_with(&fx.dir, &fx.project, &[]).unwrap_err();
    assert!(why.contains("also open in process"), "{why}");
    assert!(matches!(fx.lookup(), ProjectHolder::App(_)));
}

#[test]
fn the_runtime_folder_of_a_client_is_made_private() {
    let root = tempfile::Builder::new()
        .prefix("snx-1924c")
        .tempdir()
        .unwrap();
    let dir = root.path().join("fresh");
    let project = root.path().join("P.snxprj");
    std::fs::write(&project, "{}").unwrap();
    let _hold = hold_with(&dir, &project, &[]).expect("held");
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&dir), 0o700);
    assert_eq!(mode(&dir.join(REGISTRY_DIR)), 0o700);
}

/// A window opens the project between the lookup that found its entry stale
/// and the removal: the lock is held again, so the entry stays.
#[test]
fn a_stale_entry_is_kept_when_a_window_locked_the_project_since() {
    let fx = fixture();
    fx.plant(&fx.entry(Kind::Gui, DEAD_PID, CC));
    assert_eq!(fx.lookup(), ProjectHolder::Stale);
    // Only the lock changes: the entry is the one that was found.
    fx.open_in_a_window();
    remove_stale(&fx.dir, &fx.project).expect("left alone");
    assert!(
        fx.entry_file().exists(),
        "an entry of an open project was removed"
    );
}

/// A runtime folder of the same user in another place (an app started with
/// another environment): a lock held there counts, for a run and for a lookup.
#[test]
fn a_lock_held_in_another_runtime_folder_of_the_user_counts() {
    let fx = fixture();
    let other = fx._root.path().join("other-run");
    files::prepare_dir(&other).expect("the other folder");
    files::prepare_dir(&other.join(REGISTRY_DIR)).expect("its registry");
    let canonical = std::fs::canonicalize(&fx.project).unwrap();
    let alternates = [other.clone()];

    assert!(matches!(
        super::lookup_with(&fx.dir, &fx.project, &alternates),
        Ok(ProjectHolder::Free)
    ));
    let hold = hold_with(&fx.dir, &fx.project, &alternates).expect("nobody holds it");
    drop(hold);

    // A window of that other environment has the project open.
    let Ok(_window) = registry::claim_shared(&other, &canonical) else {
        panic!("a window could not claim the project");
    };
    assert!(matches!(
        super::lookup_with(&fx.dir, &fx.project, &alternates),
        Ok(ProjectHolder::NotListening { pid: None })
    ));
    let why = hold_with(&fx.dir, &fx.project, &alternates).unwrap_err();
    assert!(why.contains(&other.display().to_string()), "{why}");
    // Not seen when that folder is not among the alternates.
    assert!(hold_with(&fx.dir, &fx.project, &[]).is_ok());
}

/// Another runtime folder of the same user, prepared and private.
fn other_runtime_dir(fx: &Fixture) -> PathBuf {
    let other = fx._root.path().join("other-run");
    files::prepare_dir(&other).expect("the other folder");
    files::prepare_dir(&other.join(REGISTRY_DIR)).expect("its registry");
    other
}

/// The own lock is taken BEFORE the other folders are looked at, so a run and a
/// window that start together cannot both pass: this is checked at the point
/// between the two, where the own lock must already be held.
#[test]
fn the_windows_lock_is_taken_before_the_other_folders_are_looked_at() {
    let fx = fixture();
    let other = other_runtime_dir(&fx);
    let canonical = std::fs::canonicalize(&fx.project).unwrap();
    let own = registry::lock_path(&fx.dir, &canonical);
    let _run = hold_with(&other, &fx.project, &[]).expect("a run in the other folder");
    let mut ordered = false;

    let refused = registry::claim_checked(
        &fx.dir,
        &canonical,
        std::slice::from_ref(&other),
        || registry::claim_shared(&fx.dir, &canonical),
        || ordered = registry::lock_is_held(&own),
    );

    assert!(
        ordered,
        "the other folders were looked at before the own lock"
    );
    assert!(matches!(refused, Err(registry::ClaimFailure::Run(..))));
    assert!(
        !registry::lock_is_held(&own),
        "a refused claim kept its lock"
    );
}

/// The same for a run: its own exclusive lock first, then the other folders.
#[test]
fn the_runs_lock_is_taken_before_the_other_folders_are_looked_at() {
    let fx = fixture();
    let other = other_runtime_dir(&fx);
    let canonical = std::fs::canonicalize(&fx.project).unwrap();
    let own = registry::lock_path(&fx.dir, &canonical);
    let Ok(_window) = registry::claim_shared(&other, &canonical) else {
        panic!("a window could not claim the project");
    };
    let mut ordered = false;

    let refused = hold_checked(&fx.dir, &fx.project, std::slice::from_ref(&other), || {
        ordered = registry::lock_is_held(&own);
    });

    assert!(
        ordered,
        "the other folders were looked at before the own lock"
    );
    assert!(refused.is_err(), "a run took a project a window has open");
    assert!(!registry::lock_is_held(&own), "a refused run kept its lock");
}

/// A shared claim that fails while nothing holds the lock exclusively was a
/// reader's momentary lock: tried once more, not refused.
#[test]
fn a_claim_that_failed_without_a_run_is_tried_once_more() {
    let fx = fixture();
    let canonical = std::fs::canonicalize(&fx.project).unwrap();
    let mut attempts = 0;

    let claimed = registry::claim_checked(
        &fx.dir,
        &canonical,
        &[],
        || {
            attempts += 1;
            if attempts == 1 {
                Err(registry::LockError::Held)
            } else {
                registry::claim_shared(&fx.dir, &canonical)
            }
        },
        || {},
    );

    assert!(claimed.is_ok(), "a momentary lock refused the open");
    assert_eq!(attempts, 2);
}
