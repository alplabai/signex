//! The writes a person starts in a repository nobody bound, and what a
//! switch reads first: they reach the folder their scope holds and no other,
//! and they never look for a repository above it.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use git2::{BranchType, IndexAddOption, Repository, Signature};
use signex_io::{EffectScope, Failure, Reply};
use signex_vcs::change::{
    BranchAnswer, BranchQuery, BranchRead, BranchReadOutcome, BranchSwitch, BranchTarget, Change,
    NotChanged, RepositoryChange, RepositoryChangeOutcome, SetUp, SwitchOutcome, SwitchRefusal,
};
use signex_vcs::view::Author;
use signex_vcs::{VersionHistory, VersionRecorder};

use crate::tests::{root_key, scope_for};
use crate::{NativeVersionHistory, NativeVersionRecorder, ScopedFs};

fn answered<T: Send + 'static>(ask: impl FnOnce(Reply<T>)) -> T {
    let answer = Arc::new(Mutex::new(None));
    let kept = Arc::clone(&answer);
    ask(Reply::new(move |done| {
        *kept.lock().expect("lock") = Some(done);
    }));
    let done = answer.lock().expect("lock").take();
    done.expect("answered inline").expect("not lost")
}

fn change(scope: &EffectScope, folder: &Path, change: Change) -> RepositoryChangeOutcome {
    let recorder = NativeVersionRecorder::new(Arc::new(ScopedFs::default()));
    let folder = root_key(folder);
    answered(|reply| recorder.change(scope, RepositoryChange { folder, change }, reply))
}

fn switch(scope: &EffectScope, folder: &Path, held: &[&str]) -> SwitchOutcome {
    let recorder = NativeVersionRecorder::new(Arc::new(ScopedFs::default()));
    let asked = BranchSwitch {
        repository: root_key(folder),
        target: side(),
        held: held.iter().map(PathBuf::from).collect(),
    };
    answered(|reply| recorder.switch(scope, asked, reply))
}

fn on_side(scope: &EffectScope, folder: &Path, query: BranchQuery) -> BranchReadOutcome {
    let history = NativeVersionHistory::new(Arc::new(ScopedFs::default()));
    let read = BranchRead {
        repository: root_key(folder),
        target: side(),
        query,
    };
    answered(|reply| history.on_branch(scope, read, reply))
}

fn side() -> BranchTarget {
    BranchTarget::Local("side".into())
}

fn new_branch(name: &str) -> Change {
    Change::CreateBranch {
        name: name.into(),
        at: None,
    }
}

fn set_up() -> Change {
    Change::SetUp(SetUp {
        project: Some("board".into()),
        use_lfs: false,
        gitignore: None,
        keep_agent_journals: true,
        message: "Initial version".into(),
        author: Some(Author {
            name: "Test".into(),
            email: "test@example.invalid".into(),
        }),
    })
}

fn commit_all(repository: &Repository) {
    let mut index = repository.index().expect("an index");
    index
        .add_all(["*"], IndexAddOption::DEFAULT, None)
        .expect("staged");
    index.write().expect("the index");
    let tree = index.write_tree().expect("a tree");
    let tree = repository.find_tree(tree).expect("the tree");
    let who = Signature::now("Test", "test@example.invalid").expect("a signature");
    let parent = repository.head().ok().and_then(|h| h.peel_to_commit().ok());
    let parents: Vec<&git2::Commit<'_>> = parent.iter().collect();
    repository
        .commit(Some("HEAD"), &who, &who, "Work", &tree, &parents)
        .expect("a commit");
}

/// A repository on `main` with the folder `board`, whose sheet reads "main"
/// there and "side" on the branch `side`.
fn two_branches() -> (tempfile::TempDir, Repository) {
    let dir = tempfile::tempdir().expect("a folder");
    let sheet = dir.path().join("board").join("a.snxsch");
    std::fs::create_dir(dir.path().join("board")).expect("the project folder");
    let repository = Repository::init(dir.path()).expect("a repository");
    repository.set_head("refs/heads/main").expect("main");
    std::fs::write(&sheet, "main").expect("the sheet");
    commit_all(&repository);
    {
        let base = repository.head().expect("a head").peel_to_commit();
        repository
            .branch("side", &base.expect("the commit"), false)
            .expect("side");
    }
    repository.set_head("refs/heads/side").expect("on side");
    std::fs::write(&sheet, "side").expect("the sheet again");
    commit_all(&repository);
    repository.set_head("refs/heads/main").expect("on main");
    let mut force = git2::build::CheckoutBuilder::new();
    repository
        .checkout_head(Some(force.force()))
        .expect("main's files");
    (dir, repository)
}

fn sheet_text(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("board").join("a.snxsch")).expect("the sheet")
}

#[test]
fn a_switch_is_asked_about_and_then_made_in_a_folder_nobody_bound() {
    let (dir, repository) = two_branches();
    let scope = scope_for(dir.path());
    let sheet = Path::new("board").join("a.snxsch");

    let changed = on_side(&scope, dir.path(), BranchQuery::ChangedPaths);
    assert_eq!(changed, Ok(BranchAnswer::ChangedPaths(vec![sheet.clone()])));
    let there = on_side(&scope, dir.path(), BranchQuery::File(sheet));
    assert_eq!(there, Ok(BranchAnswer::File(Some(b"side".to_vec()))));
    let missing = on_side(&scope, dir.path(), BranchQuery::File("none".into()));
    assert_eq!(missing, Ok(BranchAnswer::File(None)));
    assert_eq!(sheet_text(dir.path()), "main", "a read moves nothing");

    let refused = switch(&scope, dir.path(), &["board"]);
    let held = SwitchRefusal::HeldFileDiffers("board/a.snxsch".into());
    assert_eq!(refused, Err(held));
    assert_eq!(sheet_text(dir.path()), "main");

    assert_eq!(switch(&scope, dir.path(), &[]), Ok("side".to_string()));
    assert_eq!(sheet_text(dir.path()), "side");
    let head = repository.head().expect("a head");
    assert_eq!(head.shorthand().ok(), Some("side"));
}

#[test]
fn nothing_is_read_or_changed_outside_the_scopes_folder() {
    let (dir, repository) = two_branches();
    let elsewhere = tempfile::tempdir().expect("another folder");
    let scope = scope_for(elsewhere.path());
    let plain = tempfile::tempdir().expect("a folder without a repository");
    std::fs::write(plain.path().join("board.snxprj"), "x").expect("a project");
    let out_of_reach = Err(NotChanged::Store(Failure::RefusedReference));

    assert_eq!(change(&scope, plain.path(), set_up()), out_of_reach);
    assert_eq!(change(&scope, dir.path(), new_branch("fix")), out_of_reach);
    let switched = switch(&scope, dir.path(), &[]);
    assert!(matches!(switched, Err(SwitchRefusal::Failed(_))));
    let read = on_side(&scope, dir.path(), BranchQuery::ChangedPaths);
    assert!(matches!(read, Err(SwitchRefusal::Failed(_))));

    assert!(!plain.path().join(".git").exists());
    assert!(repository.find_branch("fix", BranchType::Local).is_err());
    assert_eq!(sheet_text(dir.path()), "main");
}

#[test]
fn a_folder_inside_a_repository_is_not_taken_for_the_repository() {
    let (dir, repository) = two_branches();
    let board = dir.path().join("board");
    let scope = scope_for(&board);

    let made = change(&scope, &board, new_branch("fix"));

    assert!(matches!(made, Err(NotChanged::Failed(_))), "{made:?}");
    assert!(repository.find_branch("fix", BranchType::Local).is_err());
    let switched = switch(&scope, &board, &[]);
    assert!(matches!(switched, Err(SwitchRefusal::Failed(_))));
    assert_eq!(sheet_text(dir.path()), "main");
}

#[test]
fn a_project_is_set_up_with_its_first_version_by_the_given_author() {
    let dir = tempfile::tempdir().expect("a folder");
    std::fs::write(dir.path().join("board.snxprj"), "x").expect("a project");

    assert_eq!(change(&scope_for(dir.path()), dir.path(), set_up()), Ok(()));

    let repository = Repository::open(dir.path()).expect("a repository");
    let head = repository.head().expect("a head").peel_to_commit();
    let first = head.expect("the first version");
    assert_eq!(first.author().name().ok(), Some("Test"));
    let tree = first.tree().expect("its files");
    assert!(tree.get_name("board.snxprj").is_some());
    assert!(tree.get_name(".gitignore").is_some(), "Signex's own lines");
}
