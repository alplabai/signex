//! Who may start a git write: the person in the window. An agent and a
//! headless run are refused each of the five, and the repository stays as
//! it was.

use std::path::Path;

use signex_vcs::change::{BranchTarget, Change, SetUp, SwitchRefusal};
use signex_vcs::view::Author;

use super::Signex;
use super::core::origin::Origin;
use super::repository_port::{make_change, write_to};

/// The five, each asked of the repository at `folder`; why each was not made.
fn refusals(app: &Signex, folder: &Path) -> Vec<Option<String>> {
    let author = Author {
        name: "Jo Berg".into(),
        email: "jo@example.com".into(),
    };
    let changes = [
        Change::SetUp(SetUp {
            project: Some("demo".into()),
            use_lfs: false,
            gitignore: None,
            keep_agent_journals: true,
            message: "First".into(),
            author: Some(author.clone()),
        }),
        Change::SetAuthor(Some(author)),
        Change::CreateBranch {
            name: "side".into(),
            at: None,
        },
    ];
    let make = |change| futures::executor::block_on(make_change(write_to(app, folder), change));
    let mut refused: Vec<_> = changes
        .into_iter()
        .map(|change| make(change).err())
        .collect();
    let tag = Change::CreateTag {
        name: "v1".into(),
        revision: first_version(folder),
    };
    refused.push(make(tag).err());
    let switched = write_to(app, folder).map(|write| {
        let side = BranchTarget::Local("side".into());
        write.over_branch(side, |branch| branch.switch_branch(Vec::new()))
    });
    refused.push(match switched {
        Ok(Ok(_)) => None,
        Ok(Err(SwitchRefusal::Failed(why))) | Err(why) => Some(why),
        Ok(Err(other)) => Some(format!("{other:?}")),
    });
    refused
}

/// The commit the setup made; empty when it was refused.
fn first_version(folder: &Path) -> String {
    git2::Repository::open(folder)
        .and_then(|repository| repository.refname_to_id("HEAD"))
        .map(|commit| commit.to_string())
        .unwrap_or_default()
}

fn a_project_folder() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a folder");
    std::fs::write(dir.path().join("demo.snxprj"), "x").expect("the project");
    dir
}

#[test]
fn the_person_makes_all_five_in_a_folder_no_bind_holds() {
    let dir = a_project_folder();
    let (app, _) = Signex::new();

    assert_eq!(refusals(&app, dir.path()), vec![None; 5]);

    let repository = git2::Repository::open(dir.path()).expect("a repository");
    let head = repository.head().expect("a head");
    assert_eq!(head.shorthand().ok(), Some("side"));
    assert!(repository.revparse_single("refs/tags/v1").is_ok());
}

#[test]
fn an_agent_and_a_headless_run_are_refused_all_five() {
    let dir = a_project_folder();
    let (mut app, _) = Signex::new();

    let agent = Origin::agent(Some(7));
    let to_agent = app.with_origin(agent, |app| refusals(app, dir.path()));
    app.document_state.confine_to_project();
    let to_headless = refusals(&app, dir.path());

    for refused in [to_agent, to_headless] {
        assert!(refused.iter().all(Option::is_some), "{refused:?}");
        assert!(
            refused.windows(2).all(|two| two[0] == two[1]),
            "{refused:?}"
        );
    }
    assert!(!dir.path().join(".git").exists());
}
