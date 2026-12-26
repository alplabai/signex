use super::*;

fn owner(pid: u32, boot: &str) -> Owner {
    Owner {
        pid,
        boot_id: boot.into(),
        endpoint: format!("/run/{boot}.sock"),
        protocol: Some("signex-agent/1".into()),
    }
}

/// A scratch folder only this user can enter, as the runtime folder is
/// (the registry write refuses one others can enter).
fn scratch() -> tempfile::TempDir {
    let dir = tempfile::Builder::new()
        .prefix("snx-1924-registry")
        .tempdir()
        .expect("temp dir");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    dir
}

#[cfg(unix)]
fn private_scratch() -> tempfile::TempDir {
    scratch()
}

fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir.join(REGISTRY_DIR))
        .unwrap()
        .flatten()
        .map(|item| item.file_name().to_string_lossy().into_owned())
        // The entries; a project's (empty) lock file stays once made.
        .filter(|name| name.ends_with(".json"))
        .collect();
    names.sort();
    names
}

fn project(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, "{}").unwrap();
    path
}

#[test]
fn an_entry_is_named_from_the_canonical_path_and_holds_pid_socket_and_boot_id() {
    let dir = scratch();
    let a = project(dir.path(), "a.snxprj");
    sync(dir.path(), &owner(41, "bb"), std::slice::from_ref(&a)).expect("written");

    let canonical = std::fs::canonicalize(&a).unwrap();
    let name = entry_file_name(&canonical);
    assert_eq!(name.len(), 32 + ".json".len());
    assert_eq!(entries(dir.path()), std::slice::from_ref(&name));
    let text = std::fs::read_to_string(dir.path().join(REGISTRY_DIR).join(&name)).unwrap();
    let entry: Entry = serde_json::from_str(&text).unwrap();
    assert_eq!(
        entry,
        Entry {
            format: FORMAT,
            kind: Kind::Gui,
            project: canonical.to_string_lossy().into_owned(),
            pid: 41,
            socket: "/run/bb.sock".into(),
            boot_id: "bb".into(),
            protocol: Some("signex-agent/1".into()),
        }
    );
    // The name holds a digest, not the path.
    assert!(!name.contains("snxprj"));
    // The same project reached through a link has the same entry.
    #[cfg(unix)]
    {
        let link = dir.path().join("link.snxprj");
        std::os::unix::fs::symlink(&a, &link).unwrap();
        let linked = std::fs::canonicalize(&link).unwrap();
        assert_eq!(entry_file_name(&linked), name);
    }
}

#[cfg(unix)]
#[test]
fn an_entry_file_is_private() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = scratch();
    let a = project(dir.path(), "a.snxprj");
    sync(dir.path(), &owner(41, "bb"), &[a]).unwrap();
    let registry = dir.path().join(REGISTRY_DIR);
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&registry), 0o700);
    let entry = registry.join(&entries(dir.path())[0]);
    assert_eq!(mode(&entry), 0o600);
}

#[test]
fn a_closed_project_loses_its_entry() {
    let dir = scratch();
    let (a, b) = (
        project(dir.path(), "a.snxprj"),
        project(dir.path(), "b.snxprj"),
    );
    let ours = owner(41, "bb");
    sync(dir.path(), &ours, &[a.clone(), b.clone()]).unwrap();
    assert_eq!(entries(dir.path()).len(), 2);

    sync(dir.path(), &ours, std::slice::from_ref(&a)).unwrap();
    assert_eq!(entries(dir.path()).len(), 1, "b's entry is gone");

    sync(dir.path(), &ours, &[]).unwrap();
    assert!(entries(dir.path()).is_empty(), "no project, no entry");
}

#[cfg(unix)]
fn entry_pid(dir: &Path, project: &Path) -> u32 {
    let name = entry_file_name(&std::fs::canonicalize(project).unwrap());
    read_entry(&dir.join(REGISTRY_DIR).join(name))
        .expect("an entry")
        .pid
}

/// Process 1 (init, launchd) is always running and is not this process.
#[cfg(unix)]
#[test]
fn a_live_other_instance_keeps_its_entry_and_our_close_does_not_remove_it() {
    let dir = scratch();
    let a = project(dir.path(), "a.snxprj");
    // Its process runs and the socket its boot id names answers.
    let (theirs, _listening) = listening_owner(dir.path(), 1, CC);
    let ours = owner(41, "bb");
    sync(dir.path(), &theirs, std::slice::from_ref(&a)).unwrap();

    let why = sync(dir.path(), &ours, std::slice::from_ref(&a)).unwrap_err();
    assert!(why.contains("also open in process 1"), "{why}");
    assert_eq!(entry_pid(dir.path(), &a), 1, "theirs is kept");

    // Our project closes, and the exit: theirs is still there.
    sync(dir.path(), &ours, &[]).unwrap();
    remove_all(dir.path(), &ours).unwrap();
    assert_eq!(entry_pid(dir.path(), &a), 1);
}

/// The process id of an entry can belong to an unrelated process by now
/// (here, process 1); a socket that refuses a connection shows it.
#[cfg(unix)]
#[test]
fn an_entry_whose_process_id_was_reused_and_whose_socket_is_dead_is_taken_over() {
    let dir = scratch();
    let a = project(dir.path(), "a.snxprj");
    // A socket file whose listener is gone refuses a connection.
    let (reused, listener) = listening_owner(dir.path(), 1, EE);
    drop(listener);
    sync(dir.path(), &reused, std::slice::from_ref(&a)).unwrap();
    assert!(pid_alive(1));
    assert!(!endpoint_answers(&reused.endpoint));

    sync(dir.path(), &owner(41, "bb"), std::slice::from_ref(&a)).expect("taken over");
    assert_eq!(entry_pid(dir.path(), &a), 41);
}

/// An entry file is data another process wrote: what it names is not
/// probed unless it is exactly the endpoint its boot id gives here.
#[cfg(unix)]
#[test]
fn an_entry_that_names_any_other_socket_or_a_malformed_boot_id_is_stale() {
    let dir = scratch();
    let a = project(dir.path(), "a.snxprj");
    // A live process, and a socket that answers, but not the boot id's.
    let (answering, _listener) = listening_owner(dir.path(), 1, CC);
    let planted = Owner {
        boot_id: EE.into(),
        ..answering.clone()
    };
    let planted_entry = Entry {
        format: FORMAT,
        kind: Kind::Gui,
        project: "p".into(),
        pid: 1,
        socket: planted.endpoint.clone(),
        boot_id: planted.boot_id.clone(),
        protocol: None,
    };
    assert!(!entry_is_live(dir.path(), &planted_entry), "another socket");
    let live_entry = Entry {
        boot_id: CC.into(),
        ..planted_entry
    };
    assert!(entry_is_live(dir.path(), &live_entry), "its own socket");
    // The same socket under a boot id of the wrong form.
    let (odd, _odd_listener) = listening_owner(dir.path(), 1, "cc");
    let odd_entry = Entry {
        socket: odd.endpoint.clone(),
        boot_id: "cc".into(),
        ..live_entry
    };
    assert!(
        !entry_is_live(dir.path(), &odd_entry),
        "a malformed boot id"
    );

    sync(dir.path(), &planted, std::slice::from_ref(&a)).unwrap();
    sync(dir.path(), &owner(41, "bb"), std::slice::from_ref(&a)).expect("taken over");
    assert_eq!(entry_pid(dir.path(), &a), 41);
}

/// A full backlog cannot be driven the same way on every system (macOS
/// answers `ECONNREFUSED`, Linux `EAGAIN`), so the reading of the connect's
/// result is tested alone.
#[cfg(unix)]
#[test]
fn a_connect_that_would_block_means_a_peer_is_there_and_a_refusal_does_not() {
    assert!(connect_answered(true, None));
    assert!(connect_answered(false, Some(libc::EAGAIN)));
    assert!(connect_answered(false, Some(libc::EINPROGRESS)));
    assert!(!connect_answered(false, Some(libc::ECONNREFUSED)));
    assert!(!connect_answered(false, Some(libc::ENOENT)));
    assert!(!connect_answered(false, None));
}

#[cfg(unix)]
#[test]
fn a_socket_answers_only_while_something_listens() {
    let dir = scratch();
    let (live, listener) = listening_owner(dir.path(), 1, CC);
    assert!(endpoint_answers(&live.endpoint));
    drop(listener);
    assert!(!endpoint_answers(&live.endpoint), "a dead socket file");
    assert!(!endpoint_answers(
        &dir.path().join("none").to_string_lossy()
    ));
    assert!(
        !endpoint_answers(&"x".repeat(500)),
        "too long for a socket path"
    );
}

/// Boot ids of the right form.
#[cfg(unix)]
const CC: &str = "cccccccccccccccc";
#[cfg(unix)]
const EE: &str = "eeeeeeeeeeeeeeee";

/// An instance `pid` / `boot` listening on the socket its boot id names
/// in `dir`.
#[cfg(unix)]
fn listening_owner(dir: &Path, pid: u32, boot: &str) -> (Owner, std::os::unix::net::UnixListener) {
    let socket = endpoint_name(dir, boot);
    let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let owner = Owner {
        pid,
        boot_id: boot.into(),
        endpoint: socket,
        protocol: Some("signex-agent/1".into()),
    };
    (owner, listener)
}

#[test]
fn an_entry_written_before_kinds_existed_reads_as_a_gui_holder() {
    let old = r#"{"format":1,"project":"/p","pid":7,"socket":"/s","boot_id":"bb"}"#;
    let entry: Entry = serde_json::from_str(old).unwrap();
    assert_eq!(entry.kind, Kind::Gui);
    assert_eq!(entry.protocol, None, "nor did it name a wire version");
    let written = serde_json::to_value(&entry).unwrap();
    assert_eq!(written["kind"], "gui");
    let headless = Entry {
        kind: Kind::Headless,
        ..entry
    };
    assert_eq!(serde_json::to_value(&headless).unwrap()["kind"], "headless");
}

/// Write the entry of a headless run `pid` of `format` for the project `a`.
#[cfg(unix)]
fn plant_headless(dir: &Path, a: &Path, pid: u32, format: u32) -> PathBuf {
    let registry = dir.join(REGISTRY_DIR);
    files::prepare_dir(&registry).unwrap();
    let canonical = std::fs::canonicalize(a).unwrap();
    let entry = Entry {
        format,
        kind: Kind::Headless,
        project: canonical.to_string_lossy().into_owned(),
        pid,
        socket: String::new(),
        boot_id: CC.into(),
        protocol: None,
    };
    let path = registry.join(entry_file_name(&canonical));
    std::fs::write(&path, serde_json::to_string(&entry).unwrap()).unwrap();
    path
}

/// The headless run's lock on the project `a`, held by this test.
#[cfg(unix)]
fn hold_lock(dir: &Path, a: &Path) -> std::fs::File {
    let canonical = std::fs::canonicalize(a).unwrap();
    acquire_lock(&lock_path(dir, &canonical)).expect("a lock")
}

/// A headless entry is live while its lock is held, whatever its pid
/// says: process 1 is always running, and holds nothing here.
#[cfg(unix)]
#[test]
fn a_headless_hold_is_live_while_its_lock_is_held_and_stale_once_it_is_not() {
    let dir = private_scratch();
    files::prepare_dir(&dir.path().join(REGISTRY_DIR)).unwrap();
    let a = project(dir.path(), "a.snxprj");
    let canonical = std::fs::canonicalize(&a).unwrap();
    let entry = plant_headless(dir.path(), &a, 1, FORMAT);
    let lock = hold_lock(dir.path(), &a);
    assert_eq!(held_by_headless(dir.path(), &canonical), Some((1, entry)));
    // A window cannot open what a run holds.
    assert!(matches!(
        claim_shared(dir.path(), &canonical),
        Err(LockError::Held)
    ));
    assert_eq!(headless_holder(dir.path(), &canonical).0, 1);

    // The holder is gone: the kernel dropped its lock. Its pid is reused
    // (process 1 runs), which makes no difference.
    drop(lock);
    assert!(pid_alive(1));
    assert_eq!(held_by_headless(dir.path(), &canonical), None);
    sync(dir.path(), &owner(41, "bb"), std::slice::from_ref(&a)).expect("taken over");
    assert_eq!(entry_pid(dir.path(), &a), 41);
    // An app's entry is never a headless hold.
    assert_eq!(held_by_headless(dir.path(), &canonical), None);
}

/// Any number of windows share a project; a headless run shares it with
/// none, in either order.
#[cfg(unix)]
#[test]
fn windows_share_a_project_and_a_headless_run_shares_it_with_none() {
    let dir = private_scratch();
    let a = project(dir.path(), "a.snxprj");
    let canonical = std::fs::canonicalize(&a).unwrap();
    let window = || match claim_shared(dir.path(), &canonical) {
        Ok(lock) => lock,
        Err(_) => panic!("a window could not claim the project"),
    };
    let exclusive = || {
        acquire_lock_with(
            &lock_path(dir.path(), &canonical),
            Lock::Exclusive,
            1,
            std::time::Duration::ZERO,
            || {},
        )
    };
    let (first, second) = (window(), window());
    assert!(lock_is_held(&lock_path(dir.path(), &canonical)));
    assert!(
        matches!(exclusive(), Err(LockError::Held)),
        "a run took an open project"
    );
    // One window closes: the project is still open in the other.
    drop(first);
    assert!(lock_is_held(&lock_path(dir.path(), &canonical)));
    assert!(
        matches!(exclusive(), Err(LockError::Held)),
        "a gap while one window is open"
    );
    drop(second);
    let run = exclusive().ok().expect("the run, with no window");
    // And a window cannot open what a run holds.
    assert!(matches!(
        claim_shared(dir.path(), &canonical),
        Err(LockError::Held)
    ));
    drop(run);
}

/// The same-file check is part of acquiring: a lock taken on a file that
/// was replaced meanwhile is not returned.
#[cfg(unix)]
#[test]
fn a_lock_on_a_file_replaced_meanwhile_is_not_returned() {
    let dir = private_scratch();
    files::prepare_dir(&dir.path().join(REGISTRY_DIR)).unwrap();
    let a = project(dir.path(), "a.snxprj");
    let path = lock_path(dir.path(), &std::fs::canonicalize(&a).unwrap());
    let swapped = std::cell::Cell::new(false);
    let file = acquire_lock_with(&path, Lock::Exclusive, 3, std::time::Duration::ZERO, || {
        if !swapped.replace(true) {
            std::fs::remove_file(&path).unwrap();
            std::fs::write(&path, "").unwrap();
        }
    })
    .ok()
    .expect("the second attempt locks the new file");
    assert!(names_same_file(&file, &path), "a lock on an unlinked file");
}

/// Writes reach the worker out of order: an older list never follows a
/// newer one.
#[test]
fn an_older_registry_write_never_follows_a_newer_one() {
    let dir = scratch();
    let (a, b) = (
        project(dir.path(), "a.snxprj"),
        project(dir.path(), "b.snxprj"),
    );
    let ours = owner(41, "bb");
    let applied = std::sync::Mutex::new(0_u64);
    sync_in_order(dir.path(), &ours, &[a.clone(), b], 2, &applied).unwrap();
    assert_eq!(entries(dir.path()).len(), 2);
    // The older write (one project fewer) arrives late and is dropped.
    sync_in_order(dir.path(), &ours, &[a], 1, &applied).unwrap();
    assert_eq!(
        entries(dir.path()).len(),
        2,
        "an older list removed an entry"
    );
}

/// With agent connections off no listener makes the runtime folder: the
/// listing makes it, or nothing is listed on a fresh boot.
#[test]
fn the_registry_write_makes_the_runtime_folder() {
    let root = scratch();
    let dir = root.path().join("not-made-yet");
    let a = project(root.path(), "a.snxprj");
    sync(&dir, &owner(41, "bb"), std::slice::from_ref(&a)).expect("written");
    assert_eq!(entries(&dir).len(), 1);
}

/// A second holder cannot take the lock, and the file is not a lock when
/// it is a link.
#[cfg(unix)]
#[test]
fn the_lock_is_exclusive_and_never_taken_through_a_link() {
    let dir = scratch();
    files::prepare_dir(&dir.path().join(REGISTRY_DIR)).unwrap();
    let a = project(dir.path(), "a.snxprj");
    let first = hold_lock(dir.path(), &a);
    let canonical = std::fs::canonicalize(&a).unwrap();
    let second = acquire_lock(&lock_path(dir.path(), &canonical)).unwrap_err();
    assert!(
        second.contains("held by another signex-cli run"),
        "{second}"
    );
    drop(first);

    let path = lock_path(dir.path(), &canonical);
    std::fs::remove_file(&path).unwrap();
    let target = dir.path().join("elsewhere");
    std::fs::write(&target, "x").unwrap();
    std::os::unix::fs::symlink(&target, &path).unwrap();
    assert!(acquire_lock(&path).is_err(), "a link was locked");
    assert!(!lock_is_held(&path));
}

/// The window's claim runs inside the update: one attempt, no waiting (the
/// CLI's `acquire_lock` is the one that waits out a reader's momentary lock).
#[cfg(unix)]
#[test]
fn the_windows_claim_does_not_wait_inside_the_update() {
    let dir = scratch();
    files::prepare_dir(&dir.path().join(REGISTRY_DIR)).unwrap();
    let a = project(dir.path(), "a.snxprj");
    let _run = hold_lock(dir.path(), &a);
    let canonical = std::fs::canonicalize(&a).unwrap();
    // The retries would sleep 4 x 20 ms; the quickest of a few tries is
    // far under that unless the claim waits.
    let quickest = (0..3)
        .map(|_| {
            let started = std::time::Instant::now();
            assert!(matches!(
                claim_shared(dir.path(), &canonical),
                Err(LockError::Held)
            ));
            started.elapsed()
        })
        .min()
        .unwrap();
    assert!(quickest < LOCK_PAUSE * 3, "the claim waited: {quickest:?}");
    // A reader's momentary lock does not make a shared claim fail for good:
    // with nobody holding it, it is taken at once.
    drop(_run);
    assert!(claim_shared(dir.path(), &canonical).is_ok());
}

/// A lock on a file that was deleted or replaced is a lock on nothing: the
/// path must still name the locked file, or the attempt is not a hold.
#[cfg(unix)]
#[test]
fn a_lock_counts_only_while_the_path_still_names_the_locked_file() {
    let dir = private_scratch();
    files::prepare_dir(&dir.path().join(REGISTRY_DIR)).unwrap();
    let a = project(dir.path(), "a.snxprj");
    let path = lock_path(dir.path(), &std::fs::canonicalize(&a).unwrap());
    let lock = acquire_lock(&path).expect("a lock");
    assert!(names_same_file(&lock, &path));
    assert!(lock_is_held(&path));

    // What an earlier version did on drop: delete the file while locked.
    std::fs::remove_file(&path).unwrap();
    assert!(
        !names_same_file(&lock, &path),
        "a deleted file is still named"
    );
    std::fs::write(&path, "").unwrap();
    assert!(
        !names_same_file(&lock, &path),
        "a replaced file is still named"
    );
    assert!(
        !lock_is_held(&path),
        "a lock on the old file holds the new one"
    );
}

/// A reader's momentary lock must not make a starting run think the
/// project is held: the attempt is repeated a few times. The reader lets
/// go when the run's first attempt has found it held, not after a wall
/// clock wait, so a slow runner cannot reorder the two (#2955).
#[cfg(unix)]
#[test]
fn a_readers_momentary_lock_does_not_fail_a_starting_run() {
    let dir = private_scratch();
    files::prepare_dir(&dir.path().join(REGISTRY_DIR)).unwrap();
    let a = project(dir.path(), "a.snxprj");
    let path = lock_path(dir.path(), &std::fs::canonicalize(&a).unwrap());
    drop(acquire_lock(&path).unwrap());

    let reader = std::fs::File::open(&path).unwrap();
    reader.try_lock().expect("the reader's lock");
    // One attempt finds it held.
    let once = acquire_lock_with(&path, Lock::Exclusive, 1, std::time::Duration::ZERO, || {});
    assert!(matches!(once.unwrap_err(), LockError::Held));
    // The run's own attempts (as `acquire_lock` makes them) outlast it.
    let mut reader = Some(reader);
    let mut found_held = 0;
    let held = acquire_lock_observed(
        &path,
        Lock::Exclusive,
        LOCK_ATTEMPTS,
        LOCK_PAUSE,
        || {},
        || {
            found_held += 1;
            drop(reader.take());
        },
    );
    assert!(held.is_ok(), "a reader's momentary lock failed the run");
    assert_eq!(found_held, 1, "the run tried again only while it was held");
    drop(held);
    assert!(acquire_lock(&path).is_ok());
}

/// An entry in a format newer than this app's is not its to judge: it is
/// no hold, is not replaced and is not removed.
#[cfg(unix)]
#[test]
fn an_entry_in_a_newer_format_is_left_alone_by_every_reader() {
    let dir = scratch();
    let a = project(dir.path(), "a.snxprj");
    let canonical = std::fs::canonicalize(&a).unwrap();
    let entry = plant_headless(dir.path(), &a, std::process::id(), FORMAT + 1);
    let before = std::fs::read(&entry).unwrap();
    let _lock = hold_lock(dir.path(), &a);

    assert_eq!(held_by_headless(dir.path(), &canonical), None);
    let why = sync(dir.path(), &owner(41, "bb"), std::slice::from_ref(&a)).unwrap_err();
    assert!(why.contains("newer format"), "{why}");
    // Its pid and boot id are the ones of this run: still not removed.
    let ours = Owner {
        pid: std::process::id(),
        boot_id: CC.into(),
        endpoint: String::new(),
        protocol: None,
    };
    remove_all(dir.path(), &ours).unwrap();
    assert_eq!(std::fs::read(&entry).unwrap(), before);
}

/// The GUI reads the registry on the update thread: a runtime folder that
/// is not private, and an entry that is a link or a FIFO, hold nothing and
/// block nothing.
#[cfg(unix)]
#[test]
fn the_registry_is_read_only_from_a_private_folder_and_plain_entries() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = private_scratch();
    files::prepare_dir(&dir.path().join(REGISTRY_DIR)).unwrap();
    let a = project(dir.path(), "a.snxprj");
    let canonical = std::fs::canonicalize(&a).unwrap();
    let entry = plant_headless(dir.path(), &a, 1, FORMAT);
    let _lock = hold_lock(dir.path(), &a);
    assert!(held_by_headless(dir.path(), &canonical).is_some());

    // A folder others can enter is not trusted.
    let mode = |bits| std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(bits));
    mode(0o755).unwrap();
    assert_eq!(held_by_headless(dir.path(), &canonical), None);
    mode(0o700).unwrap();

    // A link in the entry's place is not followed.
    let plain = std::fs::read(&entry).unwrap();
    std::fs::remove_file(&entry).unwrap();
    let target = dir.path().join("target.json");
    std::fs::write(&target, &plain).unwrap();
    std::os::unix::fs::symlink(&target, &entry).unwrap();
    assert_eq!(held_by_headless(dir.path(), &canonical), None);
    assert!(read_entry(&entry).is_none());

    // A FIFO is not opened for reading: this returns instead of hanging.
    std::fs::remove_file(&entry).unwrap();
    let fifo = std::ffi::CString::new(entry.to_str().unwrap()).unwrap();
    // SAFETY: a valid NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    assert_eq!(held_by_headless(dir.path(), &canonical), None);
    assert!(read_entry(&entry).is_none());
}

#[test]
fn a_boot_id_has_one_form() {
    assert!(is_boot_id("0123456789abcdef"));
    assert!(!is_boot_id("0123456789ABCDEF"));
    assert!(!is_boot_id("0123456789abcde"));
    assert!(!is_boot_id("0123456789abcdef0"));
    assert!(!is_boot_id("../../etc/passwd"));
    assert!(!is_boot_id(""));
}

#[cfg(unix)]
#[test]
fn the_entry_of_a_process_that_is_gone_is_taken_over() {
    let dir = scratch();
    let a = project(dir.path(), "a.snxprj");
    // Above every system's process id limit, so no process has it.
    let dead = 2_000_000_000;
    assert!(!pid_alive(dead));
    assert!(pid_alive(std::process::id()));
    sync(dir.path(), &owner(dead, "dd"), std::slice::from_ref(&a)).unwrap();

    sync(dir.path(), &owner(41, "bb"), std::slice::from_ref(&a)).expect("taken over");
    assert_eq!(entry_pid(dir.path(), &a), 41);
}

#[test]
fn only_a_live_process_that_is_not_us_keeps_an_entry() {
    let ours = owner(41, "bb");
    let entry = |pid: u32, boot: &str| Entry {
        format: FORMAT,
        kind: Kind::Gui,
        project: "p".into(),
        pid,
        socket: "s".into(),
        boot_id: boot.into(),
        protocol: None,
    };
    let live = |_: &Entry| true;
    let gone = |_: &Entry| false;
    assert!(may_take_over(None, &ours, live), "no entry");
    assert!(
        may_take_over(Some(&entry(41, "zz")), &ours, live),
        "our process"
    );
    assert!(
        may_take_over(Some(&entry(7, "bb")), &ours, live),
        "our boot id"
    );
    assert!(
        may_take_over(Some(&entry(7, "cc")), &ours, gone),
        "a dead process"
    );
    assert!(
        !may_take_over(Some(&entry(7, "cc")), &ours, live),
        "a live one"
    );
}

#[test]
fn exit_removes_every_entry_of_this_run_and_none_of_another() {
    let dir = scratch();
    let (a, b) = (
        project(dir.path(), "a.snxprj"),
        project(dir.path(), "b.snxprj"),
    );
    let (ours, theirs) = (owner(41, "bb"), owner(42, "cc"));
    sync(dir.path(), &theirs, std::slice::from_ref(&b)).unwrap();
    sync(dir.path(), &ours, std::slice::from_ref(&a)).unwrap();
    assert_eq!(entries(dir.path()).len(), 2);

    remove_all(dir.path(), &ours).unwrap();
    let left = entries(dir.path());
    assert_eq!(left, [entry_file_name(&std::fs::canonicalize(&b).unwrap())]);
    // Nothing to remove where no registry was ever made.
    remove_all(&dir.path().join("none"), &ours).unwrap();
}

#[test]
fn a_project_that_cannot_be_resolved_is_reported_and_the_rest_is_written() {
    let dir = scratch();
    let a = project(dir.path(), "a.snxprj");
    let missing = dir.path().join("gone.snxprj");
    let why = sync(dir.path(), &owner(41, "bb"), &[missing, a]).unwrap_err();
    assert!(why.contains("gone.snxprj"), "{why}");
    assert_eq!(entries(dir.path()).len(), 1);
}

/// A project that fails to resolve for a moment is still open: its entry is
/// not removed with the entries of the closed ones.
#[test]
fn a_project_that_fails_to_resolve_keeps_its_registry_entry() {
    let dir = scratch();
    let a = project(dir.path(), "a.snxprj");
    let ours = owner(41, "bb");
    sync(dir.path(), &ours, std::slice::from_ref(&a)).unwrap();
    assert_eq!(entries(dir.path()).len(), 1);

    let moved = dir.path().join("a.away");
    std::fs::rename(&a, &moved).unwrap();
    assert!(sync(dir.path(), &ours, std::slice::from_ref(&a)).is_err());
    assert_eq!(entries(dir.path()).len(), 1, "the open project's entry");

    std::fs::rename(&moved, &a).unwrap();
    sync(dir.path(), &ours, &[]).unwrap();
    assert!(entries(dir.path()).is_empty(), "a closed project's entry");
}
