//! The switch restores LFS content and leaves nothing behind when it fails.

use std::fs;

use super::*;
use crate::adapters::local_git::lfs::pointer_for;

const MODEL_MAIN: &[u8] = b"ISO-10303-21; main";
const MODEL_SIDE: &[u8] = b"ISO-10303-21; side";

/// A repository whose byte expectations do not depend on the machine's
/// `core.autocrlf`. Reopened so no handle caches the earlier value.
fn init_repo(path: &Path) -> git2::Repository {
    let repo = git2::Repository::init(path).unwrap();
    set_local_config(&repo, "core.autocrlf", false);
    drop(repo);
    git2::Repository::open(path).unwrap()
}

fn set_local_config(repo: &git2::Repository, key: &str, value: bool) {
    repo.config()
        .unwrap()
        .open_level(git2::ConfigLevel::Local)
        .unwrap()
        .set_bool(key, value)
        .unwrap();
}

fn store_object(repo: &git2::Repository, content: &[u8]) -> Vec<u8> {
    let (pointer, oid) = pointer_for(content);
    let object = lfs::object_path(repo, &oid);
    fs::create_dir_all(object.parent().unwrap()).unwrap();
    fs::write(object, content).unwrap();
    pointer
}

fn commit_all(repo: &git2::Repository, message: &str) -> git2::Oid {
    let mut index = repo.index().unwrap();
    index
        .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
        .unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let sig = git2::Signature::now("T", "t@example.com").unwrap();
    let parent = repo.head().ok().and_then(|h| h.peel_to_commit().ok());
    let parents: Vec<&git2::Commit<'_>> = parent.iter().collect();
    repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &parents)
        .unwrap()
}

fn check_out(repo: &git2::Repository, branch: &str) {
    repo.set_head(&format!("refs/heads/{branch}")).unwrap();
    let mut force = git2::build::CheckoutBuilder::new();
    force.force().remove_untracked(true);
    repo.checkout_head(Some(&mut force)).unwrap();
}

/// `main` and `side` hold different LFS pointers for `m.step` and different
/// text in `a.snxsch`. `main` is checked out, with the model's real bytes in
/// the working file, as a commit through LFS leaves it.
fn lfs_repo() -> (tempfile::TempDir, git2::Repository) {
    let dir = tempfile::tempdir().unwrap();
    let repo = init_repo(dir.path());
    repo.set_head("refs/heads/main").unwrap();
    let main_pointer = store_object(&repo, MODEL_MAIN);
    fs::write(dir.path().join("m.step"), &main_pointer).unwrap();
    fs::write(dir.path().join("a.snxsch"), "main\n").unwrap();
    let first = commit_all(&repo, "first");
    repo.branch("side", &repo.find_commit(first).unwrap(), false)
        .unwrap();
    check_out(&repo, "side");
    let side_pointer = store_object(&repo, MODEL_SIDE);
    fs::write(dir.path().join("m.step"), &side_pointer).unwrap();
    fs::write(dir.path().join("a.snxsch"), "side\n").unwrap();
    commit_all(&repo, "on side");
    check_out(&repo, "main");
    fs::write(dir.path().join("m.step"), MODEL_MAIN).unwrap();
    (dir, repo)
}

fn side() -> BranchTarget {
    BranchTarget::Local("side".into())
}

fn head(repo: &git2::Repository) -> String {
    repo.head().unwrap().shorthand().unwrap().to_owned()
}

#[test]
fn a_switch_restores_lfs_content_from_the_object_store() {
    let (dir, repo) = lfs_repo();
    assert_eq!(switch(dir.path(), &side(), &[]).unwrap(), "side");
    assert_eq!(head(&repo), "side");
    assert_eq!(fs::read(dir.path().join("m.step")).unwrap(), MODEL_SIDE);
    assert_eq!(
        fs::read_to_string(dir.path().join("a.snxsch")).unwrap(),
        "side\n"
    );
}

/// The index keeps the pointer, so the next commit and switch see no change.
#[test]
fn the_index_records_the_pointer_and_a_second_switch_comes_back() {
    let (dir, repo) = lfs_repo();
    switch(dir.path(), &side(), &[]).unwrap();
    // The switch wrote the index through its own handle.
    let mut index = repo.index().unwrap();
    index.read(true).unwrap();
    let entry = index.get_path(Path::new("m.step"), 0).unwrap();
    let tree = repo.head().unwrap().peel_to_tree().unwrap();
    assert_eq!(entry.id, tree.get_path(Path::new("m.step")).unwrap().id());

    switch(dir.path(), &BranchTarget::Local("main".into()), &[]).unwrap();
    assert_eq!(head(&repo), "main");
    assert_eq!(fs::read(dir.path().join("m.step")).unwrap(), MODEL_MAIN);
}

#[test]
fn a_missing_object_refuses_before_any_file_is_written() {
    let (dir, repo) = lfs_repo();
    let (_, oid) = pointer_for(MODEL_SIDE);
    fs::remove_file(lfs::object_path(&repo, &oid)).unwrap();

    let result = switch(dir.path(), &side(), &[]);

    assert_eq!(
        result,
        Err(SwitchRefusal::LfsContentMissing("m.step".into()))
    );
    assert_eq!(head(&repo), "main");
    assert_eq!(fs::read(dir.path().join("m.step")).unwrap(), MODEL_MAIN);
    assert_eq!(
        fs::read_to_string(dir.path().join("a.snxsch")).unwrap(),
        "main\n"
    );
}

/// An object whose bytes do not hash to its name is not content to restore.
#[test]
fn a_corrupt_object_refuses_the_switch() {
    let (dir, repo) = lfs_repo();
    let (_, oid) = pointer_for(MODEL_SIDE);
    fs::write(lfs::object_path(&repo, &oid), b"truncated").unwrap();
    assert_eq!(
        switch(dir.path(), &side(), &[]),
        Err(SwitchRefusal::LfsContentMissing("m.step".into()))
    );
    assert_eq!(fs::read(dir.path().join("m.step")).unwrap(), MODEL_MAIN);
}

/// Data-loss guard: an edited LFS file is not replaced by the branch's.
#[test]
fn an_edited_lfs_file_refuses_the_switch_and_stays() {
    let (dir, repo) = lfs_repo();
    fs::write(dir.path().join("m.step"), b"edited model").unwrap();

    let result = switch(dir.path(), &side(), &[]);

    assert_eq!(result, Err(SwitchRefusal::WouldOverwrite));
    assert_eq!(head(&repo), "main");
    assert_eq!(
        fs::read(dir.path().join("m.step")).unwrap(),
        b"edited model"
    );
}

/// A plain file's conflict comes after the LFS files moved aside: they return.
#[test]
fn a_conflict_on_a_plain_file_puts_the_lfs_file_back() {
    let (dir, repo) = lfs_repo();
    fs::write(dir.path().join("a.snxsch"), "uncommitted\n").unwrap();

    let result = switch(dir.path(), &side(), &[]);

    assert_eq!(result, Err(SwitchRefusal::WouldOverwrite));
    assert_eq!(head(&repo), "main");
    assert_eq!(fs::read(dir.path().join("m.step")).unwrap(), MODEL_MAIN);
    assert_eq!(
        fs::read_to_string(dir.path().join("a.snxsch")).unwrap(),
        "uncommitted\n"
    );
}

/// Data-loss guard: with its object pruned, the working file is the only
/// copy of the model, so the switch stores it before replacing it.
#[test]
fn a_switch_keeps_content_whose_object_was_pruned() {
    let (dir, repo) = lfs_repo();
    let (_, oid) = pointer_for(MODEL_MAIN);
    fs::remove_file(lfs::object_path(&repo, &oid)).unwrap();

    switch(dir.path(), &side(), &[]).unwrap();
    switch(dir.path(), &BranchTarget::Local("main".into()), &[]).unwrap();

    assert_eq!(fs::read(dir.path().join("m.step")).unwrap(), MODEL_MAIN);
}

/// `main` ignores `outputs/`; `rev-b` tracks `outputs/bom.csv`. `main` is
/// checked out with a hand-edited copy of that ignored file.
fn ignored_file_repo() -> (tempfile::TempDir, git2::Repository) {
    let dir = tempfile::tempdir().unwrap();
    let repo = init_repo(dir.path());
    repo.set_head("refs/heads/main").unwrap();
    fs::write(dir.path().join(".gitignore"), "outputs/\n").unwrap();
    fs::write(dir.path().join("a.snxsch"), "main\n").unwrap();
    let first = commit_all(&repo, "first");
    repo.branch("rev-b", &repo.find_commit(first).unwrap(), false)
        .unwrap();
    check_out(&repo, "rev-b");
    fs::create_dir_all(dir.path().join("outputs")).unwrap();
    fs::write(dir.path().join("outputs/bom.csv"), "branch\n").unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new("outputs/bom.csv")).unwrap();
    index.write().unwrap();
    commit_all(&repo, "track the bom");
    check_out(&repo, "main");
    fs::create_dir_all(dir.path().join("outputs")).unwrap();
    fs::write(dir.path().join("outputs/bom.csv"), "hand edited\n").unwrap();
    (dir, repo)
}

/// Data-loss guard: no commit holds an ignored file, so it is never replaced.
#[test]
fn an_ignored_file_at_a_path_the_branch_adds_refuses_the_switch() {
    let (dir, repo) = ignored_file_repo();

    let result = switch(dir.path(), &BranchTarget::Local("rev-b".into()), &[]);

    assert_eq!(result, Err(SwitchRefusal::WouldOverwrite));
    assert_eq!(head(&repo), "main");
    assert_eq!(
        fs::read_to_string(dir.path().join("outputs/bom.csv")).unwrap(),
        "hand edited\n"
    );
}

/// One added path that cannot be removed (here a folder) must not stop the
/// other files from coming back, and it is named.
#[test]
fn rollback_restores_the_other_files_and_names_the_one_it_could_not() {
    let (dir, repo) = lfs_repo();
    let from = repo.head().unwrap().peel_to_tree().unwrap();
    fs::create_dir(dir.path().join("added")).unwrap();
    fs::write(dir.path().join("a.snxsch"), "side\n").unwrap();

    let plain = [PathBuf::from("added"), PathBuf::from("a.snxsch")];
    let lost = restore_plain(&repo, dir.path(), &from, &plain);

    assert_eq!(lost, vec!["added".to_owned()]);
    assert_eq!(
        fs::read_to_string(dir.path().join("a.snxsch")).unwrap(),
        "main\n"
    );
}

/// Rollback never deletes through a path that leaves the working tree.
#[test]
fn rollback_leaves_a_path_outside_the_tree_alone() {
    let parent = tempfile::tempdir().unwrap();
    let work = parent.path().join("work");
    fs::create_dir(&work).unwrap();
    let repo = init_repo(&work);
    repo.set_head("refs/heads/main").unwrap();
    fs::write(work.join("a.snxsch"), "main\n").unwrap();
    commit_all(&repo, "first");
    let outside = parent.path().join("x");
    fs::write(&outside, "keep\n").unwrap();
    let from = repo.head().unwrap().peel_to_tree().unwrap();

    let lost = restore_plain(&repo, &work, &from, &[PathBuf::from("../x")]);

    assert!(lost.is_empty(), "{lost:?}");
    assert_eq!(fs::read_to_string(outside).unwrap(), "keep\n");
}

/// The tracked LFS folder became a link: the switch refuses before it reads
/// or writes through it.
#[cfg(unix)]
#[test]
fn an_lfs_path_behind_a_link_refuses_the_switch() {
    let dir = tempfile::tempdir().unwrap();
    let repo = init_repo(dir.path());
    repo.set_head("refs/heads/main").unwrap();
    let main_pointer = store_object(&repo, MODEL_MAIN);
    fs::create_dir(dir.path().join("models")).unwrap();
    fs::write(dir.path().join("models/m.step"), &main_pointer).unwrap();
    let first = commit_all(&repo, "first");
    repo.branch("side", &repo.find_commit(first).unwrap(), false)
        .unwrap();
    check_out(&repo, "side");
    let side_pointer = store_object(&repo, MODEL_SIDE);
    fs::write(dir.path().join("models/m.step"), &side_pointer).unwrap();
    commit_all(&repo, "on side");
    check_out(&repo, "main");
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("m.step"), MODEL_MAIN).unwrap();
    fs::remove_dir_all(dir.path().join("models")).unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("models")).unwrap();

    let result = switch(dir.path(), &side(), &[]);

    assert_eq!(
        result,
        Err(SwitchRefusal::UnsafePath("models/m.step".into()))
    );
    assert_eq!(fs::read(outside.path().join("m.step")).unwrap(), MODEL_MAIN);
}

/// A linked worktree reads LFS objects from the store the main checkout uses.
#[test]
fn a_linked_worktree_finds_the_shared_lfs_objects() {
    let (_dir, repo) = lfs_repo();
    let holder = tempfile::tempdir().unwrap();
    let worktree = repo
        .worktree("linked", &holder.path().join("linked"), None)
        .unwrap();
    let linked = git2::Repository::open_from_worktree(&worktree).unwrap();
    let (_, oid) = pointer_for(MODEL_SIDE);

    assert!(lfs::object_holds(&lfs::object_path(&linked, &oid), &oid));
}

/// LFS exists to keep large content out of the object database.
#[test]
fn a_switch_stores_no_lfs_content_as_a_git_blob() {
    let (dir, repo) = lfs_repo();
    let content_id = git2::Oid::hash_object(git2::ObjectType::Blob, MODEL_SIDE).unwrap();

    switch(dir.path(), &side(), &[]).unwrap();

    assert!(!repo.odb().unwrap().exists(content_id));
}

/// On Unix a backslash is part of the file name. Spelled with a slash, the
/// diff would miss the file and an edit in it would look clean.
#[cfg(unix)]
#[test]
fn a_file_with_a_backslash_in_its_name_is_compared_under_its_own_path() {
    let dir = tempfile::tempdir().unwrap();
    let repo = init_repo(dir.path());
    let name = Path::new(r"m\odel.step");
    fs::write(dir.path().join(name), "committed\n").unwrap();
    commit_all(&repo, "first");
    let tree = repo.head().unwrap().peel_to_tree().unwrap();
    assert!(working_file_matches_tree(&repo, &tree, name).unwrap());
    fs::write(dir.path().join(name), "edited by hand\n").unwrap();
    assert!(!working_file_matches_tree(&repo, &tree, name).unwrap());
}

/// A path the tree and the disk both lack is not a clean file.
#[test]
fn a_path_the_diff_does_not_find_is_not_clean() {
    let dir = tempfile::tempdir().unwrap();
    let repo = init_repo(dir.path());
    fs::write(dir.path().join("a.snxsch"), "committed\n").unwrap();
    commit_all(&repo, "first");
    let tree = repo.head().unwrap().peel_to_tree().unwrap();
    assert!(!working_file_matches_tree(&repo, &tree, Path::new("absent.snxsch")).unwrap());
}

/// `main` holds `model` at `m.step` and LF text in `a.snxsch`; `side` holds an
/// LFS pointer at `m.step`. Both were committed with LF, then `main` is checked
/// out again under `core.autocrlf=true`, so its text files have CRLF on every OS.
fn crlf_repo(model: &[u8]) -> (tempfile::TempDir, git2::Repository) {
    let dir = tempfile::tempdir().unwrap();
    let repo = init_repo(dir.path());
    repo.set_head("refs/heads/main").unwrap();
    fs::write(dir.path().join("m.step"), model).unwrap();
    fs::write(dir.path().join("a.snxsch"), "main\nsecond\n").unwrap();
    let first = commit_all(&repo, "first");
    repo.branch("side", &repo.find_commit(first).unwrap(), false)
        .unwrap();
    check_out(&repo, "side");
    let side_pointer = store_object(&repo, MODEL_SIDE);
    fs::write(dir.path().join("m.step"), &side_pointer).unwrap();
    commit_all(&repo, "on side");
    check_out(&repo, "main");
    set_local_config(&repo, "core.autocrlf", true);
    set_local_config(&repo, "core.safecrlf", false);
    drop(repo);
    let repo = git2::Repository::open(dir.path()).unwrap();
    fs::remove_file(dir.path().join("m.step")).unwrap();
    fs::remove_file(dir.path().join("a.snxsch")).unwrap();
    check_out(&repo, "main");
    (dir, repo)
}

#[test]
fn a_clean_file_checked_out_with_crlf_matches_its_tree() {
    let (dir, repo) = crlf_repo(b"plain model\n");
    assert_eq!(
        fs::read(dir.path().join("a.snxsch")).unwrap(),
        b"main\r\nsecond\r\n"
    );
    let tree = repo.head().unwrap().peel_to_tree().unwrap();

    assert!(matches_tree(
        &repo,
        dir.path(),
        &tree,
        Path::new("a.snxsch")
    ));
}

/// Same length as the clean file, so only its content can tell them apart.
#[test]
fn an_edited_file_checked_out_with_crlf_does_not_match_its_tree() {
    let (dir, repo) = crlf_repo(b"plain model\n");
    fs::write(dir.path().join("a.snxsch"), "main\r\nsecund\r\n").unwrap();
    let tree = repo.head().unwrap().peel_to_tree().unwrap();

    assert!(!matches_tree(
        &repo,
        dir.path(),
        &tree,
        Path::new("a.snxsch")
    ));
}

#[test]
fn a_clean_crlf_file_can_be_replaced_by_an_lfs_file() {
    let (dir, repo) = crlf_repo(b"plain model\n");
    assert_eq!(
        fs::read(dir.path().join("m.step")).unwrap(),
        b"plain model\r\n"
    );

    assert_eq!(switch(dir.path(), &side(), &[]).unwrap(), "side");

    assert_eq!(head(&repo), "side");
    assert_eq!(fs::read(dir.path().join("m.step")).unwrap(), MODEL_SIDE);
}

/// Data-loss guard: the clean filter must not hide a real edit.
#[test]
fn an_edited_crlf_file_is_not_replaced_by_an_lfs_file() {
    let (dir, repo) = crlf_repo(b"plain model\n");
    fs::write(dir.path().join("m.step"), "plain edits\r\n").unwrap();

    let result = switch(dir.path(), &side(), &[]);

    assert_eq!(result, Err(SwitchRefusal::WouldOverwrite));
    assert_eq!(head(&repo), "main");
    assert_eq!(
        fs::read(dir.path().join("m.step")).unwrap(),
        b"plain edits\r\n"
    );
}

/// LFS content is byte exact: line endings are a real change to it.
#[test]
fn lfs_content_differing_only_in_line_endings_counts_as_edited() {
    let (pointer, _) = pointer_for(b"model\nline\n");
    let (dir, repo) = crlf_repo(&pointer);
    fs::write(dir.path().join("m.step"), "model\r\nline\r\n").unwrap();

    let result = switch(dir.path(), &side(), &[]);

    assert_eq!(result, Err(SwitchRefusal::WouldOverwrite));
    assert_eq!(head(&repo), "main");
    assert_eq!(
        fs::read(dir.path().join("m.step")).unwrap(),
        b"model\r\nline\r\n"
    );
}

#[test]
fn a_pointer_names_only_a_sha256_hash() {
    let (pointer, oid) = pointer_for(b"x");
    assert_eq!(lfs::parse_pointer(&pointer).unwrap().oid, oid);
    let hostile = b"version https://git-lfs.github.com/spec/v1\noid sha256:../../evil\nsize 1\n";
    assert_eq!(lfs::parse_pointer(hostile), None);
}

/// A folder a failed switch kept holds the only copy of a file it could not
/// put back; a later switch in the same process must not delete it (#3757).
#[test]
fn a_later_switch_leaves_the_folder_an_earlier_failure_kept() {
    let (dir, repo) = lfs_repo();
    let change = LfsChange {
        rel: PathBuf::from("m.step"),
        repo_path: b"m.step".to_vec(),
        incoming: Incoming::Absent,
        blob: git2::Oid::zero(),
        mode: 0o100644,
    };
    // A switch that failed: the working file went into its stash folder, and
    // a folder now sits where it belongs, so it cannot be put back.
    let mut stash = Stash::begin(&repo, dir.path(), &[change]).unwrap();
    let kept = stash.dir.clone().unwrap();
    fs::create_dir(dir.path().join("m.step")).unwrap();
    fs::write(dir.path().join("m.step").join("blocker"), b"x").unwrap();
    assert_eq!(stash.put_back(dir.path(), &[]), vec!["m.step".to_owned()]);
    assert_eq!(fs::read(kept.join("0")).unwrap(), MODEL_MAIN);
    fs::remove_dir_all(dir.path().join("m.step")).unwrap();
    fs::write(dir.path().join("m.step"), MODEL_MAIN).unwrap();

    assert_eq!(switch(dir.path(), &side(), &[]).unwrap(), "side");

    assert_eq!(fs::read(kept.join("0")).unwrap(), MODEL_MAIN);
    assert_eq!(fs::read_dir(&kept).unwrap().count(), 1);
    assert_eq!(fs::read(dir.path().join("m.step")).unwrap(), MODEL_SIDE);
}

/// A saved index that cannot be read refuses the switch before any write,
/// instead of leaving rollback with nothing to restore (#3757).
#[test]
fn an_unreadable_index_refuses_the_switch_before_any_write() {
    let (dir, repo) = lfs_repo();
    let index = repo.path().join("index");
    fs::remove_file(&index).unwrap();
    fs::create_dir(&index).unwrap();

    let result = switch(dir.path(), &side(), &[]);

    match result {
        Err(SwitchRefusal::Failed(msg)) => {
            assert!(msg.contains("read the saved index"), "{msg}")
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
    assert_eq!(fs::read(dir.path().join("m.step")).unwrap(), MODEL_MAIN);
    assert_eq!(head(&repo), "main");
}

/// Rollback publishes the saved index through `index.lock`: a lock held by
/// another process makes it fail instead of writing over that process (#3757).
#[test]
fn restoring_the_index_waits_for_index_lock() {
    let (dir, repo) = lfs_repo();
    let saved = fs::read(repo.path().join("index")).unwrap();
    fs::write(repo.path().join("index"), b"changed meanwhile").unwrap();
    fs::write(repo.path().join("index.lock"), b"").unwrap();

    let result = restore_index(&repo, Some(&saved));

    assert!(result.is_err());
    assert_eq!(
        fs::read(repo.path().join("index")).unwrap(),
        b"changed meanwhile"
    );
    drop(dir);
}

/// A switch that changes a library's files waits for that library's write
/// lock and refuses when another writer still holds it (#3757).
#[test]
fn a_switch_refuses_while_a_touched_library_is_write_locked() {
    let dir = tempfile::tempdir().unwrap();
    let repo = init_repo(dir.path());
    repo.set_head("refs/heads/main").unwrap();
    let library = dir.path().join("lib").join("Lib.snxlib");
    fs::create_dir_all(library.parent().unwrap()).unwrap();
    fs::write(&library, "main\n").unwrap();
    let first = commit_all(&repo, "first");
    repo.branch("side", &repo.find_commit(first).unwrap(), false)
        .unwrap();
    check_out(&repo, "side");
    fs::write(&library, "side\n").unwrap();
    commit_all(&repo, "on side");
    check_out(&repo, "main");
    let _held = crate::adapters::local_git::hold_library_write_lock(&library).unwrap();

    let result = switch(dir.path(), &side(), &[]);

    assert!(
        matches!(result, Err(SwitchRefusal::Failed(_))),
        "{result:?}"
    );
    assert_eq!(head(&repo), "main");
    assert_eq!(fs::read_to_string(&library).unwrap(), "main\n");
}
