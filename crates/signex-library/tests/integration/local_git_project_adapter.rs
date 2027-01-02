//! v0.22 Phase 8.1 — `LocalGitProjectAdapter` integration tests.
//!
//! Mirrors `local_git_adapter.rs`'s 9-scenario coverage at the
//! project-scope level. Each test creates a tempdir representing a
//! project root (containing a fake `.snxprj` + sibling `.snxsch` /
//! `.snxpcb`) and walks the adapter through realistic save +
//! commit + history + restore flows.
//!
//! These exercise the public API only — internal helpers like
//! `commit_touches_path` are tested indirectly via `file_history`.

#![cfg(feature = "local-git")]

use std::fs;
use std::path::Path;

use signex_library::adapters::local_git_project::LocalGitProjectAdapter;
use tempfile::TempDir;

fn write_file(root: &Path, rel: &str, content: &str) {
    signex_library::git_identity::test_identity::install();
    let abs = root.join(rel);
    if let Some(parent) = abs.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&abs, content).unwrap();
}

fn read_file(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(rel)).unwrap()
}

#[test]
fn open_or_init_creates_dot_git_directory() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    assert!(!root.join(".git").exists());

    let _adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();
    assert!(
        root.join(".git").is_dir(),
        ".git directory should be created on first open"
    );
}

#[test]
fn open_or_init_is_idempotent_on_existing_repo() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();

    let _a1 = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();
    // Open a second time — must not blow away history or fail.
    let _a2 = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();
    assert!(root.join(".git").is_dir());
}

#[test]
fn open_or_init_fails_when_root_is_not_a_directory() {
    let tmp = TempDir::new().unwrap();
    let file_path = tmp.path().join("not-a-dir.txt");
    fs::write(&file_path, "x").unwrap();

    let err = LocalGitProjectAdapter::open_or_init(file_path).unwrap_err();
    assert!(format!("{err:?}").contains("not a directory"));
}

#[test]
fn commit_path_creates_first_commit_on_unborn_head() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();

    write_file(&root, "my.snxprj", "[project]\nname = \"my\"\n");
    let oid = adapter
        .commit_path(Path::new("my.snxprj"), "Initial commit")
        .unwrap()
        .expect("first commit");
    assert_ne!(oid.to_string(), "0000000000000000000000000000000000000000");

    // History should now have one entry.
    let entries = adapter.file_history(Path::new("my.snxprj"), 10).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].subject, "Initial commit");
}

#[test]
fn commit_path_chains_subsequent_commits() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();

    write_file(&root, "my.snxprj", "v1");
    adapter.commit_path(Path::new("my.snxprj"), "v1").unwrap();
    write_file(&root, "my.snxprj", "v2");
    adapter.commit_path(Path::new("my.snxprj"), "v2").unwrap();
    write_file(&root, "my.snxprj", "v3");
    adapter.commit_path(Path::new("my.snxprj"), "v3").unwrap();

    let entries = adapter.file_history(Path::new("my.snxprj"), 10).unwrap();
    assert_eq!(entries.len(), 3);
    // Newest first.
    assert_eq!(entries[0].subject, "v3");
    assert_eq!(entries[1].subject, "v2");
    assert_eq!(entries[2].subject, "v1");
}

/// #149: re-saving identical content makes no commit and returns `None`.
#[test]
fn commit_path_skips_unchanged_tree() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();

    write_file(&root, "my.snxprj", "v1");
    let first = adapter.commit_path(Path::new("my.snxprj"), "v1").unwrap();
    assert!(first.is_some());
    write_file(&root, "my.snxprj", "v1");
    assert_eq!(
        adapter
            .commit_path(Path::new("my.snxprj"), "again")
            .unwrap(),
        None
    );
    let head = git2::Repository::open(&root)
        .unwrap()
        .head()
        .unwrap()
        .target()
        .unwrap();
    assert_eq!(Some(head), first, "HEAD must not move on an unchanged save");

    write_file(&root, "my.snxprj", "v2");
    assert!(
        adapter
            .commit_path(Path::new("my.snxprj"), "v2")
            .unwrap()
            .is_some()
    );
    let entries = adapter.file_history(Path::new("my.snxprj"), 10).unwrap();
    assert_eq!(entries.len(), 2);
}

#[test]
fn file_history_filters_by_path() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();

    // Two unrelated files.
    write_file(&root, "main.snxsch", "schematic v1");
    adapter
        .commit_path(Path::new("main.snxsch"), "sch v1")
        .unwrap();
    write_file(&root, "board.snxpcb", "pcb v1");
    adapter
        .commit_path(Path::new("board.snxpcb"), "pcb v1")
        .unwrap();
    write_file(&root, "main.snxsch", "schematic v2");
    adapter
        .commit_path(Path::new("main.snxsch"), "sch v2")
        .unwrap();

    let sch_history = adapter.file_history(Path::new("main.snxsch"), 10).unwrap();
    assert_eq!(sch_history.len(), 2);
    assert_eq!(sch_history[0].subject, "sch v2");
    assert_eq!(sch_history[1].subject, "sch v1");

    let pcb_history = adapter.file_history(Path::new("board.snxpcb"), 10).unwrap();
    assert_eq!(pcb_history.len(), 1);
    assert_eq!(pcb_history[0].subject, "pcb v1");
}

#[test]
fn file_history_respects_limit() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();

    for i in 0..5 {
        write_file(&root, "x.snxsch", &format!("v{i}"));
        adapter
            .commit_path(Path::new("x.snxsch"), &format!("commit {i}"))
            .unwrap();
    }
    let entries = adapter.file_history(Path::new("x.snxsch"), 3).unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].subject, "commit 4");
    assert_eq!(entries[2].subject, "commit 2");
}

#[test]
fn file_history_empty_on_unborn_head() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();
    // Just init'd — no commits yet.
    let entries = adapter.file_history(Path::new("x.snxsch"), 10).unwrap();
    assert!(entries.is_empty());
}

#[test]
fn restore_at_round_trips_a_prior_version() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();

    write_file(&root, "sheet.snxsch", "version-A content");
    let oid_a = adapter
        .commit_path(Path::new("sheet.snxsch"), "A")
        .unwrap()
        .expect("commit A");
    write_file(&root, "sheet.snxsch", "version-B content");
    let _oid_b = adapter.commit_path(Path::new("sheet.snxsch"), "B").unwrap();

    // Working tree currently shows B.
    assert_eq!(read_file(&root, "sheet.snxsch"), "version-B content");

    // Restore A — file content reverts.
    adapter
        .restore_at(Path::new("sheet.snxsch"), oid_a)
        .unwrap();
    assert_eq!(read_file(&root, "sheet.snxsch"), "version-A content");
}

#[cfg(unix)]
#[test]
fn restore_at_writes_through_a_symlinked_sheet_and_keeps_the_link() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("proj");
    fs::create_dir(&root).unwrap();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();
    write_file(&root, "sheet.snxsch", "version-A content");
    let oid_a = adapter
        .commit_path(Path::new("sheet.snxsch"), "A")
        .unwrap()
        .expect("commit A");
    write_file(&root, "sheet.snxsch", "version-B content");
    // The sheet in the project is a link to a file kept elsewhere.
    let real = tmp.path().join("elsewhere.snxsch");
    fs::rename(root.join("sheet.snxsch"), &real).unwrap();
    std::os::unix::fs::symlink(&real, root.join("sheet.snxsch")).unwrap();

    adapter
        .restore_at(Path::new("sheet.snxsch"), oid_a)
        .unwrap();

    assert!(
        fs::symlink_metadata(root.join("sheet.snxsch"))
            .unwrap()
            .file_type()
            .is_symlink(),
        "the link must survive a restore"
    );
    assert_eq!(fs::read_to_string(&real).unwrap(), "version-A content");
}

#[test]
fn restore_at_refuses_to_recreate_a_folder_that_is_gone() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();
    write_file(&root, "Sheets/a.snxsch", "version-A content");
    let oid_a = adapter
        .commit_path(Path::new("Sheets/a.snxsch"), "A")
        .unwrap()
        .expect("commit A");
    fs::remove_dir_all(root.join("Sheets")).unwrap();

    let result = adapter.restore_at(Path::new("Sheets/a.snxsch"), oid_a);

    assert!(result.is_err(), "the restore must be refused");
    assert!(
        !root.join("Sheets").exists(),
        "the folder must not be re-created"
    );
}

#[test]
fn commit_path_with_bytes_records_those_bytes_even_when_the_file_changed_after() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();
    write_file(&root, "sheet.snxsch", "base");
    adapter
        .commit_path(Path::new("sheet.snxsch"), "base")
        .unwrap();

    // The save wrote "saved"; an external edit then replaced the file.
    write_file(&root, "sheet.snxsch", "external edit");
    let oid = adapter
        .commit_path_with_bytes(Path::new("sheet.snxsch"), b"saved", "Save sheet.snxsch")
        .unwrap()
        .expect("the bytes differ from HEAD, so a commit is made");

    let repo = git2::Repository::open(&root).unwrap();
    let tree = repo.find_commit(oid).unwrap().tree().unwrap();
    let blob = repo
        .find_blob(tree.get_path(Path::new("sheet.snxsch")).unwrap().id())
        .unwrap();
    assert_eq!(blob.content(), b"saved");
    assert_eq!(read_file(&root, "sheet.snxsch"), "external edit");
    // Same bytes again: nothing to commit.
    assert!(
        adapter
            .commit_path_with_bytes(Path::new("sheet.snxsch"), b"saved", "again")
            .unwrap()
            .is_none()
    );
}

/// Make the file look old, as one written long before the commit: git trusts
/// a stat cache entry only once its mtime is older than the index (otherwise
/// it re-hashes the "racily clean" file and would hide the bug under test).
fn age_file(root: &Path, rel: &str) {
    let file = fs::File::options()
        .write(true)
        .open(root.join(rel))
        .unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    file.set_modified(old).unwrap();
}

/// Status of `rel` against HEAD and the index.
fn status_of(root: &Path, rel: &str) -> git2::Status {
    git2::Repository::open(root)
        .unwrap()
        .status_file(Path::new(rel))
        .unwrap()
}

#[test]
fn a_byte_commit_whose_file_changed_afterwards_leaves_the_file_reported_modified() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();
    write_file(&root, "sheet.snxsch", "base");
    adapter
        .commit_path(Path::new("sheet.snxsch"), "base")
        .unwrap();

    // A later write replaced the saved bytes before the commit ran.
    write_file(&root, "sheet.snxsch", "restored revision!");
    age_file(&root, "sheet.snxsch");
    adapter
        .commit_path_with_bytes(Path::new("sheet.snxsch"), b"saved", "Save")
        .unwrap()
        .expect("a commit");

    let status = status_of(&root, "sheet.snxsch");
    assert!(
        status.contains(git2::Status::WT_MODIFIED),
        "git must see the file differs from the commit, got {status:?}"
    );
    assert!(!status.intersects(git2::Status::INDEX_MODIFIED | git2::Status::INDEX_NEW));
}

#[test]
fn a_byte_commit_whose_file_still_matches_leaves_the_file_clean() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();
    write_file(&root, "sheet.snxsch", "base");
    adapter
        .commit_path(Path::new("sheet.snxsch"), "base")
        .unwrap();

    write_file(&root, "sheet.snxsch", "saved");
    adapter
        .commit_path_with_bytes(Path::new("sheet.snxsch"), b"saved", "Save")
        .unwrap()
        .expect("a commit");

    assert_eq!(status_of(&root, "sheet.snxsch"), git2::Status::CURRENT);
}

#[test]
fn restore_at_returns_the_bytes_it_wrote() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();
    write_file(&root, "sheet.snxsch", "version-A content");
    let oid_a = adapter
        .commit_path(Path::new("sheet.snxsch"), "A")
        .unwrap()
        .expect("commit A");
    write_file(&root, "sheet.snxsch", "version-B content");
    adapter.commit_path(Path::new("sheet.snxsch"), "B").unwrap();

    let restored = adapter
        .restore_at(Path::new("sheet.snxsch"), oid_a)
        .unwrap();

    assert_eq!(restored, b"version-A content");
}

#[test]
fn write_gitattributes_writes_the_v022_spec_with_lfs_off() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();

    adapter.write_gitattributes(false).unwrap();
    let body = fs::read_to_string(root.join(".gitattributes")).unwrap();
    assert!(body.contains("*.snxsch\ttext eol=lf"));
    assert!(body.contains("*.snxpcb\ttext eol=lf"));
    assert!(body.contains("*.snxprj\ttext eol=lf"));
    assert!(body.contains("*.step\tbinary"));
    assert!(body.contains("*.pdf\tbinary"));
    assert!(
        !body.contains("filter=lfs"),
        "LFS line must not appear when use_lfs=false"
    );
}

#[test]
fn write_gitattributes_includes_lfs_filter_when_use_lfs_is_on() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();

    adapter.write_gitattributes(true).unwrap();
    let body = fs::read_to_string(root.join(".gitattributes")).unwrap();
    assert!(
        body.contains("assets/3d-models/** filter=lfs diff=lfs merge=lfs -text"),
        "LFS line must appear when use_lfs=true; got:\n{body}"
    );
}

#[test]
fn restore_at_from_sha_round_trips_via_string_oid() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();

    write_file(&root, "x.snxsch", "v1");
    let oid_a = adapter
        .commit_path(Path::new("x.snxsch"), "v1")
        .unwrap()
        .expect("commit v1");
    write_file(&root, "x.snxsch", "v2");
    adapter.commit_path(Path::new("x.snxsch"), "v2").unwrap();

    // Restore by string SHA — what the History panel hands us.
    adapter
        .restore_at_from_sha(Path::new("x.snxsch"), &oid_a.to_string())
        .unwrap();
    assert_eq!(read_file(&root, "x.snxsch"), "v1");
}

#[test]
fn restore_at_from_sha_rejects_invalid_sha() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();

    let err = adapter
        .restore_at_from_sha(Path::new("x.snxsch"), "not-a-sha")
        .unwrap_err();
    assert!(format!("{err:?}").contains("invalid sha"));
}

#[test]
fn write_gitattributes_merges_into_an_existing_file_and_is_idempotent() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();

    fs::write(root.join(".gitattributes"), "user-rule text").unwrap();
    adapter.write_gitattributes(false).unwrap();
    let once = fs::read_to_string(root.join(".gitattributes")).unwrap();
    assert!(once.starts_with("# >>> signex (managed) >>>\n"), "{once}");
    assert!(once.ends_with("\n\nuser-rule text"), "{once}");
    assert!(once.contains("*.snxsch"));

    adapter.write_gitattributes(false).unwrap();
    assert_eq!(
        fs::read_to_string(root.join(".gitattributes")).unwrap(),
        once
    );
}

#[test]
fn commit_external_change_creates_a_user_edit_commit() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();

    write_file(&root, "sheet.snxsch", "in-app edit");
    adapter
        .commit_path(Path::new("sheet.snxsch"), "in-app save")
        .unwrap();

    // Simulate the user editing the file in a text editor outside
    // of Signex.
    write_file(&root, "sheet.snxsch", "out-of-app edit");
    let abs = root.join("sheet.snxsch");
    let _oid = adapter.commit_external_change(&abs, "").unwrap();

    let entries = adapter.file_history(Path::new("sheet.snxsch"), 10).unwrap();
    assert_eq!(entries.len(), 2);
    assert!(
        entries[0].subject.contains("User edit (out of app)"),
        "got subject: {}",
        entries[0].subject
    );
}

#[test]
fn commit_path_rejects_absolute_rel_path() {
    // v0.23 — `commit_path` guards against `rel_path` escaping the
    // project root. An absolute path would land git2's `add_path`
    // outside the working tree and corrupt the index.
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();

    let abs_path = if cfg!(windows) {
        Path::new("C:\\Windows\\System32\\drivers\\etc\\hosts")
    } else {
        Path::new("/etc/passwd")
    };
    let err = adapter
        .commit_path(abs_path, "should fail")
        .expect_err("absolute rel_path must be rejected");
    let msg = format!("{err}");
    assert!(
        msg.contains("project-relative") || msg.contains("`..`"),
        "expected guard message, got {msg}"
    );
}

#[test]
fn commit_path_rejects_parent_dir_traversal() {
    // v0.23 — `..` components in `rel_path` would break out of the
    // project root. Reject them in the guard.
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();

    let err = adapter
        .commit_path(Path::new("../escape.txt"), "should fail")
        .expect_err("parent-dir rel_path must be rejected");
    let msg = format!("{err}");
    assert!(
        msg.contains("project-relative") || msg.contains("`..`"),
        "expected guard message, got {msg}"
    );
}

#[test]
fn commit_path_populates_history_diff_stats() {
    // v0.23 — file_history rows now carry `additions`, `deletions`,
    // and `files_changed` populated from `Diff::stats`. v0.22 left
    // them empty, which made the History panel unable to render
    // change summaries.
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();

    // First commit — 3 lines added (root commit path counts newlines).
    write_file(&root, "main.snxsch", "line1\nline2\nline3\n");
    adapter.commit_path(Path::new("main.snxsch"), "v1").unwrap();

    // Second commit — 2 lines added, 1 deleted relative to the first.
    write_file(
        &root,
        "main.snxsch",
        "line1\nline2_modified\nline4\nline5\n",
    );
    adapter.commit_path(Path::new("main.snxsch"), "v2").unwrap();

    let entries = adapter.file_history(Path::new("main.snxsch"), 10).unwrap();
    assert_eq!(entries.len(), 2, "expected two commits in history");
    let v2 = &entries[0]; // newest first
    assert_eq!(v2.files_changed, vec!["main.snxsch".to_string()]);
    // Diff stats are non-zero — exact counts depend on git2's diff
    // algorithm (one modification + two additions = 3 inserts, 1
    // deletion in the typical line-based diff). Assert non-empty.
    assert!(
        v2.additions > 0,
        "expected v2 additions > 0, got {}",
        v2.additions
    );
    assert!(
        v2.deletions > 0,
        "expected v2 deletions > 0, got {}",
        v2.deletions
    );

    let v1 = &entries[1];
    assert_eq!(v1.files_changed, vec!["main.snxsch".to_string()]);
    // Root commit — additions = newline count of initial blob (3).
    assert_eq!(v1.additions, 3);
    assert_eq!(v1.deletions, 0);
}

#[test]
fn file_history_caps_walker_iterations_for_dos_protection() {
    // v0.23 — the walker visits at most `10 * limit` commits before
    // giving up so a fork that rarely touches `rel_path` doesn't
    // hang the History panel. Empty result on a never-committed
    // path even when the graph has plenty of commits.
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();

    // 30 commits to a different file. The walker should give up
    // before scanning all 30 when looking for `untouched.snxsch`.
    for i in 0..30 {
        write_file(&root, "other.snxsch", &format!("v{i}\n"));
        adapter
            .commit_path(Path::new("other.snxsch"), &format!("commit {i}"))
            .unwrap();
    }

    // Limit 1 → walker visits at most 10 commits. Path is never
    // touched so the result is empty without hanging.
    let entries = adapter
        .file_history(Path::new("untouched.snxsch"), 1)
        .unwrap();
    assert!(entries.is_empty());
}

/// #906: restoring a file inside one of the project's libraries waits for
/// that library's write lock, so it lands after another process's locked
/// save instead of being overwritten by it.
#[test]
fn restore_at_waits_for_the_write_lock_of_the_library_holding_the_file() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();
    let rel = "Lib/symbols/x.snxsym";
    write_file(&root, "Lib/Lib.snxlib", "");
    write_file(&root, rel, "version-A");
    let oid_a = adapter
        .commit_path(Path::new(rel), "A")
        .unwrap()
        .expect("commit A");
    write_file(&root, rel, "version-B");
    adapter.commit_path(Path::new(rel), "B").unwrap();

    let lock = signex_library::write_lock_path(&root.join("Lib/Lib.snxlib"));
    fs::create_dir_all(lock.parent().unwrap()).unwrap();
    let held = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock)
        .unwrap();
    held.lock().unwrap();
    let other = root.join(rel);
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        fs::write(&other, "saved by another process").unwrap();
        drop(held);
    });

    adapter.restore_at(Path::new(rel), oid_a).unwrap();
    release.join().unwrap();

    assert_eq!(
        read_file(&root, rel),
        "version-A",
        "the restore must land after the other process's locked save"
    );
}

/// #4566: what a conditional write is asked about is what the file holds once
/// the library's write lock is taken, so a save that finished while it waited
/// is seen and not written over.
#[test]
fn replace_if_asks_about_the_file_under_its_librarys_write_lock() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();
    let rel = "Lib/symbols/x.snxsym";
    write_file(&root, "Lib/Lib.snxlib", "");
    write_file(&root, rel, "the known version");

    let lock = signex_library::write_lock_path(&root.join("Lib/Lib.snxlib"));
    fs::create_dir_all(lock.parent().unwrap()).unwrap();
    let held = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock)
        .unwrap();
    held.lock().unwrap();
    let other = root.join(rel);
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        fs::write(&other, "saved by another process").unwrap();
        drop(held);
    });

    let written = adapter
        .replace_if(Path::new(rel), b"restored", &mut |now| {
            now == Some(b"the known version".as_slice())
        })
        .unwrap();
    release.join().unwrap();

    assert!(!written);
    assert_eq!(read_file(&root, rel), "saved by another process");
}

/// #4566: a file changed between the question and the write is asked about
/// again, in no library too.
#[test]
fn replace_if_does_not_replace_a_version_it_did_not_ask_about() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();
    write_file(&root, "x.snxsym", "known");

    let written = adapter
        .replace_if(Path::new("x.snxsym"), b"restored", &mut |now| {
            let is_known = now == Some(b"known".as_slice());
            write_file(&root, "x.snxsym", "theirs");
            is_known
        })
        .unwrap();

    assert!(!written);
    assert_eq!(read_file(&root, "x.snxsym"), "theirs");
}

#[test]
fn replace_if_writes_a_known_version_and_a_file_that_is_gone() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();
    write_file(&root, "x.snxsym", "known");
    let mut asked = Vec::new();

    for _ in 0..2 {
        let written = adapter
            .replace_if(Path::new("x.snxsym"), b"restored", &mut |now| {
                asked.push(now.map(<[u8]>::to_vec));
                true
            })
            .unwrap();
        assert!(written);
        assert_eq!(read_file(&root, "x.snxsym"), "restored");
        fs::remove_file(root.join("x.snxsym")).unwrap();
    }

    assert_eq!(asked, [Some(b"known".to_vec()), None]);
}

#[test]
fn version_at_sha_reads_a_version_and_writes_nothing() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();
    write_file(&root, "x.snxsym", "v1");
    let first = adapter
        .commit_path(Path::new("x.snxsym"), "v1")
        .unwrap()
        .expect("commit v1");
    write_file(&root, "x.snxsym", "v2");

    let version = adapter
        .version_at_sha(Path::new("x.snxsym"), &first.to_string())
        .unwrap();

    assert_eq!(version, b"v1");
    assert_eq!(read_file(&root, "x.snxsym"), "v2");
    let refused = adapter.version_at_sha(Path::new("x.snxsym"), "not-a-sha");
    assert!(refused.is_err());
}

#[cfg(unix)]
#[test]
fn write_gitattributes_refuses_a_symlink_and_leaves_its_target_alone() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();
    let outside = TempDir::new().unwrap();
    let secret = outside.path().join("secret");
    fs::write(&secret, "TOP SECRET\n").unwrap();
    std::os::unix::fs::symlink(&secret, root.join(".gitattributes")).unwrap();

    assert!(adapter.write_gitattributes(true).is_err());
    assert_eq!(fs::read_to_string(&secret).unwrap(), "TOP SECRET\n");
    assert!(
        fs::symlink_metadata(root.join(".gitattributes"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

/// #1205 — a project folder holding several projects (a shared folder) with
/// no `.git` is never turned into a repository by a save.
#[test]
fn open_or_init_refuses_a_shared_folder_without_a_repo() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("A.snxprj"), b"").unwrap();
    std::fs::write(dir.path().join("B.snxprj"), b"").unwrap();

    let result = LocalGitProjectAdapter::open_or_init(dir.path().to_path_buf());

    assert!(result.is_err(), "must not git init a shared folder");
    assert!(!dir.path().join(".git").exists());
}

#[test]
fn commit_rename_records_the_move_and_leaves_a_clean_status() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    write_file(&root, "Old.snxprj", "{\"name\":\"Old\"}");
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();
    adapter
        .commit_path(Path::new("Old.snxprj"), "init")
        .unwrap();

    fs::rename(root.join("Old.snxprj"), root.join("New.snxprj")).unwrap();
    let oid = adapter
        .commit_rename(
            Path::new("Old.snxprj"),
            Path::new("New.snxprj"),
            "Rename project Old to New",
        )
        .unwrap();
    assert!(oid.is_some(), "a rename is a change worth a commit");

    let repo = git2::Repository::open(&root).unwrap();
    let mut opts = git2::StatusOptions::new();
    opts.include_untracked(true);
    let statuses = repo.statuses(Some(&mut opts)).unwrap();
    assert!(
        statuses.is_empty(),
        "no unstaged deletion or untracked file may remain, got {:?}",
        statuses
            .iter()
            .map(|s| s.path().map(str::to_string))
            .collect::<Vec<_>>()
    );
    let tree = repo.head().unwrap().peel_to_tree().unwrap();
    assert!(tree.get_name("New.snxprj").is_some());
    assert!(tree.get_name("Old.snxprj").is_none());
}

/// The "since" of an agent-edit summary is when the file was committed, not
/// when its author wrote the change.
#[test]
fn the_last_commit_time_is_the_committer_time_not_the_author_time() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    write_file(&root, "a.snxsch", "a");
    let repo = git2::Repository::init(&root).unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new("a.snxsch")).unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let author =
        git2::Signature::new("t", "t@example.org", &git2::Time::new(946_684_800, 0)).unwrap();
    let committer =
        git2::Signature::new("t", "t@example.org", &git2::Time::new(4_070_908_800, 0)).unwrap();
    repo.commit(Some("HEAD"), &author, &committer, "m", &tree, &[])
        .unwrap();
    let adapter = LocalGitProjectAdapter::open_or_init(root).unwrap();

    let at = adapter
        .last_commit_time_for(Path::new("a.snxsch"))
        .unwrap()
        .unwrap();

    assert_eq!(at.timestamp(), 4_070_908_800);
}

#[test]
fn the_last_commit_walk_is_bounded_and_past_it_reads_as_never_committed() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    write_file(&root, "a.snxsch", "a");
    let adapter = LocalGitProjectAdapter::open_or_init(root.clone()).unwrap();
    adapter
        .commit_path(Path::new("a.snxsch"), "a")
        .unwrap()
        .expect("committed");
    for name in ["b.snxsch", "c.snxsch", "d.snxsch"] {
        write_file(&root, name, name);
        adapter.commit_path(Path::new(name), name).unwrap();
    }

    let near = adapter.last_commit_time_within(Path::new("a.snxsch"), 4);
    let far = adapter.last_commit_time_within(Path::new("a.snxsch"), 3);

    assert!(
        near.unwrap().is_some(),
        "four back is inside a walk of four"
    );
    assert!(
        far.unwrap().is_none(),
        "past the bound: no earlier commit found"
    );
    assert!(
        adapter
            .last_commit_time_for(Path::new("a.snxsch"))
            .unwrap()
            .is_some(),
        "the default bound reaches it"
    );
}

#[test]
fn commit_rename_rejects_a_parent_escape_in_the_removed_path() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    write_file(&root, "New.snxprj", "{}");
    let adapter = LocalGitProjectAdapter::open_or_init(root).unwrap();
    assert!(
        adapter
            .commit_rename(Path::new("../Old.snxprj"), Path::new("New.snxprj"), "x")
            .is_err()
    );
}
