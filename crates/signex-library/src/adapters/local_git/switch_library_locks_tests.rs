//! A branch switch takes the write lock of each library it changes (#3826).

use std::cell::{Cell, RefCell};
use std::fs;

use super::*;
use crate::adapter::LibraryError;
use crate::adapters::local_git::branch_switch::{switch, switch_in};
use crate::adapters::local_git::{enclosing_library_file, hold_library_write_lock};

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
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

const CHANGED: [&str; 4] = ["b/B.snxlib", "b/symbols/x.snxsym", "a/A.snxlib", "top.txt"];

/// A repository in `repo/` whose `side` branch changes two libraries, `a` and
/// `b` (one twice), and a file in no library. A library sits above the
/// repository too. `main` is checked out.
fn two_library_repo() -> (tempfile::TempDir, git2::Repository) {
    let outer = tempfile::tempdir().unwrap();
    write(outer.path(), "Outer.snxlib", "outer\n");
    let root = outer.path().join("repo");
    // Byte expectations must not depend on the machine's `core.autocrlf`
    // (a Windows runner checks `main\n` out as `main\r\n`). Reopened so no
    // handle caches the earlier value.
    let repo = git2::Repository::init(&root).unwrap();
    repo.config()
        .unwrap()
        .open_level(git2::ConfigLevel::Local)
        .unwrap()
        .set_bool("core.autocrlf", false)
        .unwrap();
    drop(repo);
    let repo = git2::Repository::open(&root).unwrap();
    repo.set_head("refs/heads/main").unwrap();
    for rel in CHANGED {
        write(&root, rel, "main\n");
    }
    let first = commit_all(&repo, "first");
    repo.branch("side", &repo.find_commit(first).unwrap(), false)
        .unwrap();
    check_out(&repo, "side");
    for rel in CHANGED {
        write(&root, rel, "side\n");
    }
    commit_all(&repo, "on side");
    check_out(&repo, "main");
    (outer, repo)
}

fn side() -> BranchTarget {
    BranchTarget::Local("side".into())
}

fn tree_of(repo: &git2::Repository, name: &str) -> git2::Oid {
    let branch = repo.find_branch(name, git2::BranchType::Local).unwrap();
    branch.get().peel_to_tree().unwrap().id()
}

/// Finds libraries on disk and records the locks taken, in order.
#[derive(Default)]
struct RecordedLocks {
    /// Every library shares one lock file.
    one_lock_file: bool,
    /// The library whose lock another writer holds.
    busy: Option<PathBuf>,
    held: RefCell<Vec<PathBuf>>,
}

impl LibraryLocks for RecordedLocks {
    type Held = ();

    fn library_of(&self, path: &Path) -> Option<PathBuf> {
        enclosing_library_file(path)
    }

    fn lock_path(&self, library: &Path) -> PathBuf {
        if self.one_lock_file {
            PathBuf::from("one.writelock")
        } else {
            library.to_path_buf()
        }
    }

    fn hold(&self, library: &Path) -> Result<(), LibraryError> {
        if self.busy.as_deref() == Some(library) {
            return Err(LibraryError::Backend("held by another writer".into()));
        }
        self.held.borrow_mut().push(library.to_path_buf());
        Ok(())
    }
}

#[test]
fn each_changed_library_is_locked_once_in_lock_path_order() {
    let (_outer, repo) = two_library_repo();
    let workdir = repo.workdir().unwrap().to_path_buf();
    let locks = RecordedLocks::default();

    let locked = lock_changed_libraries(&repo, &side(), &locks).unwrap();

    assert_eq!(
        *locks.held.borrow(),
        vec![
            workdir.join("a").join("A.snxlib"),
            workdir.join("b").join("B.snxlib"),
        ],
        "the library above the repository is not locked"
    );
    assert_eq!(
        locked.trees,
        (tree_of(&repo, "main"), tree_of(&repo, "side"))
    );
}

#[test]
fn libraries_that_share_a_lock_file_take_it_once() {
    let (_outer, repo) = two_library_repo();
    let locks = RecordedLocks {
        one_lock_file: true,
        ..RecordedLocks::default()
    };

    lock_changed_libraries(&repo, &side(), &locks).unwrap();

    assert_eq!(locks.held.borrow().len(), 1);
}

#[test]
fn a_busy_library_refuses_before_a_later_one_is_locked() {
    let (_outer, repo) = two_library_repo();
    let workdir = repo.workdir().unwrap().to_path_buf();
    let locks = RecordedLocks {
        busy: Some(workdir.join("a").join("A.snxlib")),
        ..RecordedLocks::default()
    };

    let result = lock_changed_libraries(&repo, &side(), &locks);

    assert!(
        matches!(result, Err(SwitchRefusal::Failed(_))),
        "the busy library refuses the switch"
    );
    assert!(locks.held.borrow().is_empty());
}

/// The case from the issue: another writer holds a library's write lock, as a
/// save between its reload and its commit does. The switch waits the usual
/// time, then refuses and writes nothing.
#[test]
fn a_switch_refuses_while_a_changed_library_is_write_locked() {
    let (_outer, repo) = two_library_repo();
    let workdir = repo.workdir().unwrap().to_path_buf();
    let library = workdir.join("a").join("A.snxlib");
    let _save = hold_library_write_lock(&library).unwrap();

    let result = switch(&workdir, &side(), &[]);

    assert!(
        matches!(result, Err(SwitchRefusal::Failed(_))),
        "{result:?}"
    );
    assert_eq!(repo.head().unwrap().shorthand().ok(), Some("main"));
    assert_eq!(fs::read_to_string(&library).unwrap(), "main\n");
    assert_eq!(
        fs::read_to_string(workdir.join("top.txt")).unwrap(),
        "main\n"
    );
}

/// A commit on `side` that adds `moved.txt`. HEAD and the work tree stay.
fn commit_on_side(root: &Path) {
    let repo = git2::Repository::open(root).unwrap();
    let branch = repo.find_branch("side", git2::BranchType::Local).unwrap();
    let tip = branch.get().peel_to_commit().unwrap();
    let blob = repo.blob(b"moved\n").unwrap();
    let mut builder = repo.treebuilder(Some(&tip.tree().unwrap())).unwrap();
    builder.insert("moved.txt", blob, 0o100644).unwrap();
    let tree = repo.find_tree(builder.write().unwrap()).unwrap();
    let sig = git2::Signature::now("T", "t@example.com").unwrap();
    repo.commit(Some("refs/heads/side"), &sig, &sig, "moved", &tree, &[&tip])
        .unwrap();
}

/// Finds libraries on disk and locks them; the first lock it takes moves
/// `side` on by one commit, as another writer committing there while the
/// switch waited for a library would.
struct MovingLocks {
    root: PathBuf,
    moved: Cell<bool>,
}

impl LibraryLocks for MovingLocks {
    type Held = ();

    fn library_of(&self, path: &Path) -> Option<PathBuf> {
        enclosing_library_file(path)
    }

    fn lock_path(&self, library: &Path) -> PathBuf {
        library.to_path_buf()
    }

    fn hold(&self, _library: &Path) -> Result<(), LibraryError> {
        if !self.moved.replace(true) {
            commit_on_side(&self.root);
        }
        Ok(())
    }
}

/// The target moved while the switch waited for a library, so the libraries
/// it locked were chosen from trees that are no longer the switch's: it
/// refuses, and HEAD and the work tree stay as they were.
#[test]
fn a_switch_refuses_when_its_target_moves_while_it_waits_for_a_library() {
    let (_outer, repo) = two_library_repo();
    let workdir = repo.workdir().unwrap().to_path_buf();
    let locks = MovingLocks {
        root: workdir.clone(),
        moved: Cell::new(false),
    };
    let opened = git2::Repository::open(&workdir).unwrap();

    let result = switch_in(opened, &side(), &[], &locks);

    assert!(locks.moved.get(), "side moved while the locks were taken");
    assert!(
        matches!(result, Err(SwitchRefusal::Failed(_))),
        "{result:?}"
    );
    assert_eq!(repo.head().unwrap().shorthand().ok(), Some("main"));
    for rel in CHANGED {
        let text = fs::read_to_string(workdir.join(rel)).unwrap();
        assert_eq!(text, "main\n", "{rel}");
    }
    assert!(!workdir.join("moved.txt").exists());
}
