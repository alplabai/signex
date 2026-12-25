//! `NativeVersionHistory::view`: what the History view asks of a document
//! whose folder nobody bound. It reads the nearest repository at or above
//! the document, writes nothing there, reaches no document its scope does
//! not hold, and keeps a missing folder, no repository and a failed read
//! apart.

use std::path::Path;
use std::sync::{Arc, Mutex};

use git2::{IndexAddOption, Repository, Signature};
use signex_io::{Failure, Reply, StoreKey};
use signex_vcs::repository::{FileDiffBody, RepoFileChangeKind};
use signex_vcs::view::{
    DocumentVersion, HistoryAnswer, HistoryQuery, HistoryRead, HistoryViewOutcome,
};
use signex_vcs::{VersionFailure, VersionHistory};

use crate::tests::{key_in, root_key, scope_for};
use crate::{NativeVersionHistory, ScopedFs};

fn commit_all(repository: &Repository, message: &str) -> String {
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
        .commit(Some("HEAD"), &who, &who, message, &tree, &parents)
        .expect("a commit")
        .to_string()
}

/// A repository whose sub-folder `board` holds the project. Three commits:
/// the sheet, a file beside the project, the sheet again.
struct Shared {
    dir: tempfile::TempDir,
    commits: [String; 3],
}

impl Shared {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a folder");
        let board = dir.path().join("board");
        std::fs::create_dir(&board).expect("the project folder");
        let repository = Repository::init(dir.path()).expect("a repository");
        let sheet = board.join("a.snxsch");
        std::fs::write(&sheet, "one\n").expect("the sheet");
        let first = commit_all(&repository, "Add the sheet");
        std::fs::write(dir.path().join("notes.txt"), "n").expect("a file beside it");
        let second = commit_all(&repository, "Add notes");
        std::fs::write(&sheet, "two\n").expect("the sheet again");
        let third = commit_all(&repository, "Change the sheet");
        Self {
            dir,
            commits: [first, second, third],
        }
    }

    fn sheet(&self) -> StoreKey {
        key_in(&self.dir.path().join("board"), &["a.snxsch"])
    }

    fn ask(&self, query: HistoryQuery) -> HistoryViewOutcome {
        ask(&self.dir.path().join("board"), self.sheet(), query)
    }
}

/// Ask with no root bound, under a scope that reads `granted` alone.
fn ask(granted: &Path, document: StoreKey, query: HistoryQuery) -> HistoryViewOutcome {
    let history = NativeVersionHistory::new(Arc::new(ScopedFs::default()));
    let answer = Arc::new(Mutex::new(None));
    let kept = Arc::clone(&answer);
    history.view(
        &scope_for(granted),
        HistoryRead { document, query },
        Reply::new(move |done| *kept.lock().expect("lock") = Some(done)),
    );
    let done = answer.lock().expect("lock").take();
    done.expect("answered inline").expect("not lost")
}

fn answered(outcome: HistoryViewOutcome) -> HistoryAnswer {
    outcome.expect("it was read").expect("a repository")
}

fn revisions(versions: &[DocumentVersion]) -> Vec<&str> {
    versions.iter().map(|v| v.revision.as_str()).collect()
}

#[test]
fn a_document_in_a_larger_repository_lists_its_own_versions_only() {
    let shared = Shared::new();
    let [first, _, third] = &shared.commits;

    let HistoryAnswer::Versions(versions) = answered(shared.ask(HistoryQuery::Versions)) else {
        panic!("not a list of versions");
    };

    assert_eq!(revisions(&versions), [third, first]);
    assert_eq!(versions[0].subject, "Change the sheet");
    assert_eq!(versions[0].author_name, "Test");
}

#[test]
fn the_graph_says_where_the_document_lies_in_the_repository() {
    let shared = Shared::new();

    let HistoryAnswer::Graph(graph) = answered(shared.ask(HistoryQuery::Graph)) else {
        panic!("not a graph");
    };

    assert_eq!(
        (graph.levels_up, graph.document.as_str()),
        (2, "board/a.snxsch")
    );
    let touching: Vec<bool> = (graph.snapshot.commits.iter())
        .map(|commit| commit.touches_file)
        .collect();
    assert_eq!(touching, [true, false, true]);
}

#[test]
fn a_revisions_files_and_the_lines_it_changed_are_read() {
    let shared = Shared::new();
    let revision = shared.commits[2].clone();

    let changes = answered(shared.ask(HistoryQuery::Changes {
        revision: revision.clone(),
    }));
    let difference = answered(shared.ask(HistoryQuery::Difference {
        revision,
        path: "board/a.snxsch".into(),
    }));

    let HistoryAnswer::Changes(files) = changes else {
        panic!("not the changed files");
    };
    let files: Vec<_> = files.iter().map(|f| (f.kind, f.path.as_str())).collect();
    assert_eq!(files, [(RepoFileChangeKind::Modified, "board/a.snxsch")]);
    let HistoryAnswer::Difference(difference) = difference else {
        panic!("not a difference");
    };
    assert_eq!((difference.added, difference.removed), (1, 1));
    assert!(matches!(difference.body, FileDiffBody::Text { .. }));
}

/// The Project tab speaks of the repository started in the project's own
/// folder.
#[test]
fn the_facts_are_of_the_folder_itself_and_of_none_above_it() {
    let shared = Shared::new();
    let top = shared.dir.path();

    let HistoryAnswer::Facts(facts) = answered(ask(top, root_key(top), HistoryQuery::Facts)) else {
        panic!("not the facts");
    };
    assert_eq!(
        facts.last_commit.map(|commit| commit.subject).as_deref(),
        Some("Change the sheet")
    );

    let board = key_in(top, &["board"]);
    assert_eq!(ask(top, board, HistoryQuery::Facts), Ok(None));
}

/// Every file under `dir` with its bytes.
fn contents(dir: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).expect("listed") {
            let entry = entry.expect("an entry");
            if entry.file_type().expect("a type").is_dir() {
                folders.push(entry.path());
            } else {
                let bytes = std::fs::read(entry.path()).expect("read");
                files.push((entry.path(), bytes));
            }
        }
    }
    files.sort();
    files
}

fn every_query(revision: &str) -> [HistoryQuery; 6] {
    [
        HistoryQuery::Versions,
        HistoryQuery::Graph,
        HistoryQuery::Changes {
            revision: revision.into(),
        },
        HistoryQuery::Difference {
            revision: revision.into(),
            path: "board/a.snxsch".into(),
        },
        HistoryQuery::Facts,
        HistoryQuery::NewAuthor,
    ]
}

#[test]
fn no_read_writes_anything() {
    let shared = Shared::new();
    let before = contents(shared.dir.path());

    for query in every_query(&shared.commits[2]) {
        let _answer = shared.ask(query);
    }

    assert_eq!(contents(shared.dir.path()), before);
}

#[test]
fn a_document_outside_the_scope_is_refused_whatever_is_asked() {
    let shared = Shared::new();
    let other = tempfile::tempdir().expect("another folder");

    for query in every_query(&shared.commits[2]) {
        let refused = ask(other.path(), shared.sheet(), query.clone());
        assert_eq!(refused, Err(Failure::RefusedReference.into()), "{query:?}");
    }
}

/// The three ways a history is not shown stay apart.
#[test]
fn no_repository_a_failed_read_and_a_missing_folder_are_told_apart() {
    let dir = tempfile::tempdir().expect("a folder");
    let project = dir.path().join("p");
    std::fs::create_dir(&project).expect("the project folder");
    let sheet = || key_in(&project, &["a.snxsch"]);
    let versions = || ask(&project, sheet(), HistoryQuery::Versions);
    let facts = || ask(&project, root_key(&project), HistoryQuery::Facts);

    assert_eq!((versions(), facts()), (Ok(None), Ok(None)));
    assert!(!project.join(".git").exists(), "none was started");

    std::fs::create_dir(project.join(".git")).expect("no repository in it");
    for failed in [versions(), facts()] {
        assert!(
            matches!(failed, Err(VersionFailure::Store(Failure::Io(_)))),
            "{failed:?}"
        );
    }

    std::fs::remove_dir_all(&project).expect("the folder goes");
    let missing = || Err(VersionFailure::FolderMissing);
    assert_eq!((versions(), facts()), (missing(), missing()));
}

/// The project folder lost its permission: what lies in it is not known.
#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_looked_into_is_a_failed_read() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().expect("a folder");
    let project = dir.path().join("p");
    std::fs::create_dir(&project).expect("the project folder");
    let allow = |mode| {
        let permissions = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(&project, permissions).expect("the mode");
    };
    let (sheet, root) = (key_in(&project, &["a.snxsch"]), root_key(&project));
    allow(0o000);
    // Root looks into it anyway.
    let is_root = project.join(".git").try_exists().is_ok();

    let answers = [
        ask(&project, sheet, HistoryQuery::Versions),
        ask(&project, root, HistoryQuery::Facts),
    ];
    allow(0o700);

    for answer in answers {
        assert!(
            is_root || matches!(answer, Err(VersionFailure::Store(Failure::Io(_)))),
            "{answer:?}"
        );
    }
}

/// The folder comes back, as a drive does, and its history with it.
#[test]
fn a_folder_that_came_back_shows_its_history_again() {
    let dir = tempfile::tempdir().expect("a folder");
    let (project, away) = (dir.path().join("p"), dir.path().join("away"));
    std::fs::create_dir(&project).expect("the project folder");
    std::fs::write(project.join("a.snxsch"), "one").expect("the sheet");
    let revision = {
        let repository = Repository::init(&project).expect("a repository");
        commit_all(&repository, "Add the sheet")
    };
    let versions = || {
        ask(
            &project,
            key_in(&project, &["a.snxsch"]),
            HistoryQuery::Versions,
        )
    };

    std::fs::rename(&project, &away).expect("the folder goes");
    assert_eq!(versions(), Err(VersionFailure::FolderMissing));

    std::fs::rename(&away, &project).expect("the folder is back");
    let HistoryAnswer::Versions(back) = answered(versions()) else {
        panic!("not a list of versions");
    };
    assert_eq!(revisions(&back), [revision.as_str()]);
}
