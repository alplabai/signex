//! The escape routes of the 2026-11-27 security review, pinned on the
//! policy alone so they hold in every CI run, runtime or not: the
//! `_winapi`, SQLite and `dbm` file layers (B1, B2), folder handles (B3),
//! deciding a path before touching the filesystem (M1), links (M3), the
//! device and verbatim forms (minor 1), paths that cannot be resolved
//! (minor 2), and a project folder's answer held to its cells (minor 7).
//! The same routes against the real runtime: `signex-cell-runtime`
//! `tests/escapes.rs`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use crate::cell::{
    CacheRecord, CachedCell, CellCache, FileProbe, RefusalKind, RunInputs, RunOutput,
    SandboxPolicy, Trust, TrustAnswers, TrustQuestion, TrustSession, UNREADABLE, cache_state,
    cells_in, helpers_hash, trusted_cache,
};

const PROJECT: &str = "/work/buck-3v3";

/// A filesystem as a table: what each path resolves to and which are
/// folders. It notes every path it was asked about.
#[derive(Default)]
struct TableProbe {
    real: BTreeMap<String, String>,
    folders: BTreeSet<String>,
    asked: RefCell<Vec<String>>,
}

impl TableProbe {
    /// The project, `notebook/`, `notebook/cell-output/` and `.signex/cells/`
    /// as real folders.
    fn project() -> Self {
        let mut probe = TableProbe::default();
        for folder in [
            PROJECT,
            "/work/buck-3v3/notebook",
            "/work/buck-3v3/notebook/cell-output",
            "/work/buck-3v3/.signex/cells",
        ] {
            probe.folder(folder);
        }
        probe
    }

    fn folder(&mut self, path: &str) {
        self.real.insert(path.into(), path.into());
        self.folders.insert(path.into());
    }

    fn file(&mut self, path: &str) {
        self.real.insert(path.into(), path.into());
    }

    fn link(&mut self, path: &str, target: &str) {
        self.real.insert(path.into(), target.into());
    }

    fn asked(&self) -> Vec<String> {
        self.asked.borrow().clone()
    }
}

/// `/work/p/./x/` as `/work/p/x`, as the filesystem reads it.
fn key(path: &str) -> String {
    let parts: Vec<&str> = path
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    format!("/{}", parts.join("/"))
}

impl FileProbe for TableProbe {
    fn canonical(&self, path: &str) -> Option<String> {
        self.asked.borrow_mut().push(path.to_string());
        self.real.get(&key(path)).cloned()
    }

    fn is_folder(&self, path: &str) -> bool {
        self.asked.borrow_mut().push(path.to_string());
        self.folders.contains(&key(path))
    }
}

fn policy() -> SandboxPolicy {
    SandboxPolicy::new(PROJECT).with_read_only("/opt/signex/python")
}

fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| v.to_string()).collect()
}

fn raw(probe: &TableProbe, event: &str, values: &[&str]) -> Option<RefusalKind> {
    policy()
        .check_raw_event(event, &args(values), probe)
        .err()
        .map(|refusal| refusal.kind)
}

#[test]
fn every_winapi_call_but_the_allowed_is_refused() {
    let probe = TableProbe::project();
    let board = "/work/buck-3v3/board.snxsch";
    for (event, values) in [
        (
            "_winapi.CreateFile",
            vec![board, "1073741824", "0", "0", "2"],
        ),
        ("_winapi.CreateNamedPipe", vec!["\\\\.\\pipe\\x", "3"]),
        ("_winapi.CreatePipe", vec![]),
        ("_winapi.OpenProcess", vec!["4", "1"]),
        ("_winapi.TerminateProcess", vec!["4", "1"]),
    ] {
        assert_eq!(
            raw(&probe, event, &values),
            Some(RefusalKind::UncheckedRoute),
            "{event}"
        );
    }
    assert_eq!(
        raw(
            &probe,
            "_winapi.CreateJunction",
            &["C:\\Users\\me\\.ssh", "notebook\\k"]
        ),
        Some(RefusalKind::MakeLink)
    );
    assert_eq!(
        raw(&probe, "_winapi.CreateProcess", &["cmd.exe", "/c x"]),
        Some(RefusalKind::StartProgram)
    );
    for module in ["_winapi", "_overlapped", "msvcrt"] {
        assert_eq!(
            raw(&probe, "import", &[module, "None"]),
            Some(RefusalKind::NativeCode),
            "{module}"
        );
    }
    assert!(
        probe.asked().is_empty(),
        "decided without a look: {:?}",
        probe.asked()
    );
}

#[test]
fn sqlite3_and_dbm_are_refused() {
    let probe = TableProbe::project();
    for module in [
        "sqlite3",
        "sqlite3.dbapi2",
        "_sqlite3",
        "dbm",
        "dbm.gnu",
        "_dbm",
        "_gdbm",
        "shelve",
    ] {
        assert_eq!(
            raw(&probe, "import", &[module, "None"]),
            Some(RefusalKind::NativeCode),
            "{module}"
        );
    }
    for event in ["sqlite3.enable_load_extension", "sqlite3.load_extension"] {
        assert_eq!(
            raw(&probe, event, &["<conn>", "notebook/evil.so"]),
            Some(RefusalKind::NativeCode),
            "{event}"
        );
    }
    for (event, path) in [
        ("sqlite3.connect", "/work/buck-3v3/board.snxsch"),
        ("sqlite3.connect/handle", "<conn>"),
        ("dbm.open", "notebook/store"),
    ] {
        assert_eq!(
            raw(&probe, event, &[path]),
            Some(RefusalKind::UncheckedRoute),
            "{event}"
        );
    }
}

#[test]
fn a_folder_handle_is_never_held_or_used() {
    let mut probe = TableProbe::project();
    probe.file("/work/buck-3v3/notebook/cell-output/a.csv");
    // A `dir_fd`, `src_dir_fd` or `dst_dir_fd` other than None or -1.
    for (event, values) in [
        ("os.remove", vec!["notebook/cell-output/a.csv", "3"]),
        ("os.rmdir", vec!["notebook/cell-output/x", "3"]),
        ("os.mkdir", vec!["notebook/cell-output/x", "511", "3"]),
        (
            "os.rename",
            vec![
                "notebook/cell-output/a.csv",
                "notebook/cell-output/b.csv",
                "3",
                "-1",
            ],
        ),
        (
            "os.rename",
            vec![
                "notebook/cell-output/a.csv",
                "notebook/cell-output/b.csv",
                "None",
                "3",
            ],
        ),
        ("os.chmod", vec!["notebook/cell-output/a.csv", "493", "3"]),
        (
            "os.chown",
            vec!["notebook/cell-output/a.csv", "0", "0", "3"],
        ),
        (
            "os.utime",
            vec!["notebook/cell-output/a.csv", "None", "None", "3"],
        ),
        ("os.listdir", vec!["3"]),
        ("os.scandir", vec!["3"]),
    ] {
        assert_eq!(
            raw(&probe, event, &values),
            Some(RefusalKind::FolderHandle),
            "{event} {values:?}"
        );
    }
    assert_eq!(
        raw(&probe, "os.chdir", &["notebook"]),
        Some(RefusalKind::FolderHandle)
    );
    assert_eq!(
        raw(&probe, "os.chdir", &["3"]),
        Some(RefusalKind::FolderHandle),
        "os.fchdir raises os.chdir"
    );
    // `os.open('.')` and `os.open('notebook', O_RDONLY)`: a folder opened.
    for path in [".", "notebook", "/work/buck-3v3/.signex/cells"] {
        assert_eq!(
            raw(&probe, "open", &[path, "None", "0"]),
            Some(RefusalKind::FolderHandle),
            "{path}"
        );
    }
    // The same calls with no handle stay allowed.
    for (event, values) in [
        ("os.remove", vec!["notebook/cell-output/a.csv", "None"]),
        (
            "os.rename",
            vec![
                "notebook/cell-output/a.csv",
                "notebook/cell-output/b.csv",
                "-1",
                "-1",
            ],
        ),
        ("open", vec!["notebook/cell-output/a.csv", "r", "524288"]),
        ("os.listdir", vec!["notebook"]),
    ] {
        assert_eq!(raw(&probe, event, &values), None, "{event} {values:?}");
    }
}

#[test]
fn a_path_outside_every_folder_is_decided_before_the_filesystem_is_asked() {
    let probe = TableProbe::project();
    for path in [
        "\\\\attacker\\share\\x",
        "//attacker/share/x",
        "\\\\?\\UNC\\attacker\\share\\x",
        "/etc/passwd",
        "/home/me/.ssh/id_ed25519",
        "notebook/../../outside.txt",
        "C:\\Windows\\win.ini",
    ] {
        assert_eq!(
            raw(&probe, "open", &[path, "r", "524288"]),
            Some(RefusalKind::OutsideProject),
            "{path}"
        );
        assert_eq!(policy().resolve(path, false, &probe), UNREADABLE, "{path}");
    }
    assert!(
        probe.asked().is_empty(),
        "the filesystem was asked: {:?}",
        probe.asked()
    );
    // A path inside is looked up, from the project folder.
    let mut probe = TableProbe::project();
    probe.file("/work/buck-3v3/power.snxsch");
    assert_eq!(raw(&probe, "open", &["power.snxsch", "r", "524288"]), None);
    assert!(
        probe
            .asked()
            .contains(&"/work/buck-3v3/power.snxsch".to_string())
    );
}

#[test]
fn a_link_is_never_made_and_one_found_is_followed_to_its_target() {
    let mut probe = TableProbe::project();
    for (event, values) in [
        (
            "os.symlink",
            vec![
                "../../../../.ssh/id_ed25519",
                "notebook/attachments/k.png",
                "None",
            ],
        ),
        (
            "os.symlink",
            vec![
                "notebook/cell-output/a.csv",
                "notebook/cell-output/b.csv",
                "None",
            ],
        ),
        (
            "os.link",
            vec![
                "notebook/cell-output/a.csv",
                "notebook/cell-output/b.csv",
                "-1",
                "-1",
            ],
        ),
    ] {
        assert_eq!(
            raw(&probe, event, &values),
            Some(RefusalKind::MakeLink),
            "{event} {values:?}"
        );
    }
    // A link a received project brought: read and written at its target.
    probe.link("/work/buck-3v3/notebook/k.png", "/home/me/.ssh/id_ed25519");
    probe.link("/work/buck-3v3/notebook/cell-output/out", "/home/me");
    assert_eq!(
        raw(&probe, "open", &["notebook/k.png", "rb", "524288"]),
        Some(RefusalKind::OutsideProject)
    );
    assert_eq!(
        raw(
            &probe,
            "open",
            &["notebook/cell-output/out/.bashrc", "a", "1089"]
        ),
        Some(RefusalKind::OutsideProject)
    );
}

#[test]
fn device_and_verbatim_forms_that_are_not_a_drive_or_a_share_are_outside() {
    let probe = TableProbe::default();
    let windows = SandboxPolicy::new("\\\\?\\C:\\Work\\buck-3v3");
    for path in [
        "\\\\.\\pipe\\signex",
        "\\\\?\\GLOBALROOT\\Device\\HarddiskVolume1\\x",
        "\\\\?\\Volume{1234}\\x",
        "\\\\?\\X\\notebook\\x",
        "\\??\\C:\\Work\\buck-3v3\\notebook\\x",
        "C:notebook\\x.csv",
    ] {
        for policy in [&windows, &policy()] {
            let got = policy
                .check_raw_event("open", &args(&[path, "r", "0"]), &probe)
                .err()
                .map(|refusal| refusal.kind);
            assert_eq!(got, Some(RefusalKind::OutsideProject), "{path}");
        }
    }
    assert!(probe.asked().is_empty());
}

#[test]
fn a_write_whose_folder_does_not_resolve_or_a_path_with_a_nul_is_refused() {
    let probe = TableProbe::project();
    // `notebook/cell-output/missing/` is not there: the write cannot be resolved.
    assert_eq!(
        policy().resolve("notebook/cell-output/missing/x.csv", true, &probe),
        UNREADABLE
    );
    assert_eq!(
        raw(
            &probe,
            "open",
            &["notebook/cell-output/missing/x.csv", "w", "577"]
        ),
        Some(RefusalKind::OutsideProject)
    );
    // A new file in a folder that is there is fine.
    assert_eq!(
        raw(
            &probe,
            "open",
            &["notebook/cell-output/new.csv", "w", "577"]
        ),
        None
    );
    assert_eq!(
        raw(
            &probe,
            "open",
            &["notebook/cell-output/a\0.csv", "w", "577"]
        ),
        Some(RefusalKind::OutsideProject)
    );
    assert_eq!(
        raw(&probe, "open", &[UNREADABLE, "r", "0"]),
        Some(RefusalKind::OutsideProject)
    );
}

#[test]
fn a_project_folders_answer_holds_only_for_the_cells_it_was_given_for() {
    let notebook = "#python(label: \"ripple\")[```python\nprint(1)\n```]\n";
    let pulled = "#python(label: \"ripple\")[```python\nimport os\nos.remove('x')\n```]\n";
    let added = "#python(label: \"ripple\")[```python\nprint(1)\n```]\n\
                 #python(label: \"more\")[```python\nprint(2)\n```]\n";
    let relabelled = "#python(label: \"cell-1\")[```python\nprint(1)\n```]\n";
    let hash = |text: &str| RunInputs::of_cells(&cells_in("design.snxnbk", text).0);
    let own = "/work/buck-3v3/notebook/design.snxnbk";
    let none = TrustSession::default();
    let mut answers = TrustAnswers::default();
    answers.record_project(PROJECT, &hash(notebook), true);
    assert_eq!(
        answers.to_run(own, PROJECT, &hash(notebook), none),
        (Trust::Trusted, None)
    );
    // The cells replaced by a pull or an unzip into the same folder.
    for changed in [pulled, added] {
        assert_eq!(
            answers.to_run(own, PROJECT, &hash(changed), none),
            (Trust::Unasked, Some(TrustQuestion::Project)),
            "{changed}"
        );
    }
    assert_eq!(
        hash(relabelled),
        hash(notebook),
        "a label is not what a cell runs"
    );
    // Answering again keeps the answer for the new cells only.
    answers.record_project(PROJECT, &hash(pulled), true);
    assert_eq!(
        answers.project_trust(PROJECT, &hash(pulled)),
        Trust::Trusted
    );
    assert_eq!(
        answers.project_trust(PROJECT, &hash(notebook)),
        Trust::Unasked
    );
    // An answer kept before the hash was is not read: the folder asks.
    let old: TrustAnswers =
        serde_json::from_value(serde_json::json!({ "projects": { (PROJECT): true } })).unwrap();
    assert_eq!(old.project_trust(PROJECT, &hash(notebook)), Trust::Unasked);
}

/// Caner, 2026-11-28, trust scope (a): a project folder's answer covers
/// the helper `.py` files under `notebook/` and the cached results too. A
/// changed or new helper asks again; so does a cache the app did not write,
/// and the answer then covers that one cache only.
#[test]
fn a_changed_helper_or_a_foreign_cache_asks_again() {
    let notebook = "#python(label: \"ripple\")[```python\nimport helpers\n```]\n";
    let (cells, _) = cells_in("design.snxnbk", notebook);
    let helper = |text: &str| vec![("notebook/helpers.py".to_string(), text.as_bytes().to_vec())];
    let own = "/work/buck-3v3/notebook/design.snxnbk";
    let none = TrustSession::default();
    let ours = RunInputs::new(&cells, &helper("def f(): return 1\n"), String::new());
    let mut answers = TrustAnswers::default();
    answers.record_project(PROJECT, &ours, true);
    assert_eq!(
        answers.to_run(own, PROJECT, &ours, none),
        (Trust::Trusted, None)
    );
    let asks = (Trust::Unasked, Some(TrustQuestion::Project));
    let edited = RunInputs::new(
        &cells,
        &helper("import os\nos.remove('x')\n"),
        String::new(),
    );
    assert_eq!(
        answers.to_run(own, PROJECT, &edited, none),
        asks,
        "an edited helper"
    );
    let mut more = helper("def f(): return 1\n");
    more.push(("notebook/chapters/extra.py".into(), b"x = 1\n".to_vec()));
    let added = RunInputs::new(&cells, &more, String::new());
    assert_eq!(
        answers.to_run(own, PROJECT, &added, none),
        asks,
        "a new helper"
    );
    assert_ne!(
        helpers_hash(&[]),
        String::new(),
        "an answer kept before helpers counted (helpers empty) asks once more"
    );
    // A cache the app did not write: its hash, which the answer does not
    // cover, until the person is asked about this one.
    let foreign = RunInputs {
        cache: "a foreign cache's hash".into(),
        ..ours.clone()
    };
    assert_eq!(
        answers.to_run(own, PROJECT, &foreign, none),
        asks,
        "a foreign cache"
    );
    answers.record_project(PROJECT, &foreign, true);
    assert_eq!(
        answers.to_run(own, PROJECT, &foreign, none),
        (Trust::Trusted, None)
    );
    assert_eq!(
        answers.to_run(own, PROJECT, &ours, none),
        (Trust::Trusted, None),
        "once the run wrote its own cache"
    );
    let another = RunInputs {
        cache: "another foreign cache".into(),
        ..ours
    };
    assert_eq!(answers.to_run(own, PROJECT, &another, none), asks);
}

/// Caner, 2026-11-28: a cached result is printed only from the cache file
/// the app wrote, with the helpers it ran with. A cache edited on disk (or
/// brought by a pull), or one whose helpers changed since, is dropped, not
/// printed; and its state names it, so the run asks again.
#[test]
fn a_cache_edited_on_disk_is_dropped_not_printed() {
    let mut cache = CellCache::default();
    let printed = RunOutput {
        stdout: "1.02 A\n".into(),
        ..RunOutput::default()
    };
    cache.insert(
        "ripple",
        CachedCell {
            source_hash: "s".into(),
            runtime: "Python 3.12.7".into(),
            inputs: vec![],
            output: printed,
            ran_at: "2026-11-28T10:00".into(),
        },
    );
    let written = cache.to_bytes().unwrap();
    let helpers = helpers_hash(&[]);
    let record = CacheRecord::of(&written, &helpers);
    let kept = trusted_cache(Some(&written), Some(&record), &helpers);
    assert_eq!(kept.len(), 1, "the app's own cache prints");
    assert_eq!(cache_state(Some(&written), Some(&record)), "");
    assert_eq!(
        cache_state(None, Some(&record)),
        "",
        "no cache, nothing to ask"
    );
    let edited = String::from_utf8(written.clone())
        .unwrap()
        .replace("1.02 A", "0.10 A")
        .into_bytes();
    assert!(trusted_cache(Some(&edited), Some(&record), &helpers).is_empty());
    assert_ne!(cache_state(Some(&edited), Some(&record)), "");
    // Brought with the project: no record at all.
    assert!(trusted_cache(Some(&written), None, &helpers).is_empty());
    assert_ne!(cache_state(Some(&written), None), "");
    // The app's own file, but a helper changed since it was written.
    let changed = helpers_hash(&[("notebook/helpers.py".into(), b"x = 2\n".to_vec())]);
    assert!(trusted_cache(Some(&written), Some(&record), &changed).is_empty());
}

/// Review 2, blocker 1: no cell signals or limits a process, the app (its
/// parent) or every process the person owns (`os.kill(-1, 9)`).
#[test]
fn signalling_or_limiting_a_process_is_refused() {
    let probe = TableProbe::project();
    for (event, values) in [
        ("os.kill", vec!["4242", "9"]),
        ("os.kill", vec!["-1", "0"]),
        ("os.killpg", vec!["4242", "9"]),
        ("signal.pthread_kill", vec!["140000", "9"]),
        ("signal.pidfd_send_signal", vec!["5", "9"]),
        ("resource.prlimit", vec!["4242", "9", "(0, 0)"]),
        ("resource.setrlimit", vec!["9", "(0, 0)"]),
    ] {
        assert_eq!(
            raw(&probe, event, &values),
            Some(RefusalKind::OtherProcess),
            "{event} {values:?}"
        );
        assert!(crate::cell::rules_on(event), "{event}");
    }
}

/// Review 2, major 2: an `mmap` is refused whatever its protection (its
/// audit event does not carry it); the OS layer refuses executable memory.
#[test]
fn a_memory_map_is_refused() {
    let probe = TableProbe::project();
    assert_eq!(
        raw(&probe, "mmap.__new__", &["-1", "4096", "0", "0"]),
        Some(RefusalKind::NativeCode)
    );
    assert!(crate::cell::rules_on("mmap.__new__"));
}

/// Review 3, blocker 2: an `fcntl` or `ioctl` that hands a file's signals
/// to a process (then `O_ASYNC` and a write signal the app) is refused on
/// every kernel; other commands stay allowed.
#[test]
fn handing_a_files_signals_to_a_process_is_refused() {
    let probe = TableProbe::project();
    for (event, command) in [
        ("fcntl.fcntl", "8"),
        ("fcntl.fcntl", "10"),
        ("fcntl.fcntl", "15"),
        // F_SETLEASE and F_NOTIFY (review 4, nit).
        ("fcntl.fcntl", "1024"),
        ("fcntl.fcntl", "1026"),
        ("fcntl.ioctl", "35073"),
        ("fcntl.ioctl", "35074"),
        ("fcntl.fcntl", "<a command the hook cannot read>"),
    ] {
        assert_eq!(
            raw(&probe, event, &["3", command, "4242"]),
            Some(RefusalKind::OtherProcess),
            "{event} {command}"
        );
        assert!(crate::cell::rules_on(event));
    }
    // F_GETFL, F_SETFL, F_GETFD: what libraries use.
    for command in ["3", "4", "1"] {
        assert_eq!(
            raw(&probe, "fcntl.fcntl", &["3", command, "0"]),
            None,
            "{command}"
        );
    }
}

/// Review 3, minor 3: a cell starts at most 64 threads.
#[test]
fn a_cell_starts_at_most_64_threads() {
    use crate::cell::{MAX_CELL_THREADS, THREAD_EVENT, may_start_thread};
    assert_eq!(MAX_CELL_THREADS, 64);
    assert!(may_start_thread(0) && may_start_thread(63));
    assert!(!may_start_thread(64) && !may_start_thread(u32::MAX));
    assert!(
        crate::cell::rules_on(THREAD_EVENT),
        "the hook sees each one"
    );
}

/// Review 4, major 3: a file inside a folder named `*.snx*` belongs to a
/// Signex document: not written, in any case or Windows form.
#[test]
fn a_file_inside_a_signex_document_folder_is_not_written() {
    let mut probe = TableProbe::project();
    probe.folder("/work/buck-3v3/notebook/cell-output/parts.snxlib");
    probe.folder("/work/buck-3v3/notebook/cell-output/c.SNXQ");
    probe.folder("/work/buck-3v3/notebook/cell-output/c.SNXQ.");
    for path in [
        "notebook/cell-output/parts.snxlib/f0",
        "notebook/cell-output/c.SNXQ/f0",
        "notebook/cell-output/c.SNXQ./f1",
    ] {
        assert_eq!(
            raw(&probe, "open", &[path, "wb", "577"]),
            Some(RefusalKind::WriteNotAllowed),
            "{path}"
        );
    }
    // Reading it stays allowed, and a plain folder is still written.
    assert_eq!(
        raw(
            &probe,
            "open",
            &["notebook/cell-output/parts.snxlib/f0", "rb", "0"]
        ),
        None
    );
    assert_eq!(
        raw(
            &probe,
            "open",
            &["notebook/cell-output/plots.csv", "w", "577"]
        ),
        None
    );
    // The project folder's own name does not count.
    let named = SandboxPolicy::new("/work/board.snxprj-files");
    assert!(
        named
            .check_event(
                "open",
                &args(&["/work/board.snxprj-files/notebook/cell-output/a.csv", "w"])
            )
            .is_ok()
    );
}

/// Review 4, major 5: renaming or moving a folder (a chapters folder) is
/// refused; a file still moves.
#[test]
fn renaming_a_folder_is_refused() {
    let mut probe = TableProbe::project();
    probe.folder("/work/buck-3v3/notebook/chapters");
    probe.folder("/work/buck-3v3/notebook/cell-output/plots");
    probe.file("/work/buck-3v3/notebook/a.csv");
    probe.file("/work/buck-3v3/notebook/cell-output/a.csv");
    for event in ["os.rename", "shutil.move"] {
        for [from, to] in [
            ["notebook/chapters", "notebook/zz"],
            ["notebook/cell-output/plots", "notebook/cell-output/zz"],
        ] {
            assert_eq!(
                raw(&probe, event, &[from, to, "-1", "-1"]),
                Some(RefusalKind::MoveFolder),
                "{event} {from}"
            );
        }
    }
    // A file still moves inside the folder a cell writes in (before
    // Caner's 2026-11-28 narrowing, `notebook/a.csv` moved too; now
    // that is refused).
    assert_eq!(
        raw(
            &probe,
            "os.rename",
            &[
                "notebook/cell-output/a.csv",
                "notebook/cell-output/b.csv",
                "-1",
                "-1"
            ]
        ),
        None
    );
    assert_eq!(
        raw(
            &probe,
            "os.rename",
            &["notebook/a.csv", "notebook/b.csv", "-1", "-1"]
        ),
        Some(RefusalKind::WriteNotAllowed)
    );
}

/// Review of PR #3276, major 1: a folder its owner cannot list, write and
/// enter would hide its files from the sweep and the write quota, so no
/// cell makes one, and no cell changes a mode; a folder with the owner's
/// rwx (whatever else) is still made.
#[test]
fn a_folder_its_owner_cannot_enter_and_a_mode_change_are_refused() {
    let probe = TableProbe::project();
    let folder = "notebook/cell-output/h";
    // 0o300, 0o500, 0o600, 0, and a mode that is not a number.
    for mode in ["192", "320", "384", "0", "x"] {
        assert_eq!(
            raw(&probe, "os.mkdir", &[folder, mode, "-1"]),
            Some(RefusalKind::Mode),
            "mode {mode}"
        );
    }
    // 0o700, 0o777 (Python's default), 0o755, and no mode given.
    for mode in ["448", "511", "493", "None"] {
        assert_eq!(
            raw(&probe, "os.mkdir", &[folder, mode, "-1"]),
            None,
            "mode {mode}"
        );
    }
    assert_eq!(raw(&probe, "os.mkdir", &[folder]), None);
    assert_eq!(
        raw(
            &probe,
            "os.chmod",
            &["notebook/cell-output/a.csv", "448", "-1"]
        ),
        Some(RefusalKind::Mode)
    );
}
