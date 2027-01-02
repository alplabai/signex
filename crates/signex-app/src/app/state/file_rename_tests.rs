use std::sync::Arc;

use signex_commands::admission::Subject;

use super::*;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::path_ops::ReferenceRewrite;
use crate::persist::ContentHash;

const TOP: &str = "/w/foo/top.snxsch";

/// Project `/w/foo` listing `top.snxsch` and `power.snxsch`.
fn docs() -> DocumentState {
    app_workspace("/w/foo", &["top.snxsch", "power.snxsch"]).document_state
}

/// The dialog of `top.snxsch` with `typed` in its name field.
fn asked(docs: &DocumentState, typed: &str) -> RenameQuestion {
    RenameQuestion {
        file: TOP.into(),
        project: Some(docs.projects[0].id),
        row: Some(0),
        typed: typed.into(),
        is_project: false,
    }
}

fn rewrite_in(parent: &str) -> ReferenceRewrite {
    ReferenceRewrite {
        parent: parent.into(),
        from: "top.snxsch".into(),
        to: "main.snxsch".into(),
    }
}

/// The check with a shell that knows of nothing in the way.
fn check(docs: &DocumentState, asked: &RenameQuestion) -> Result<CheckedRename, RenameRefusal> {
    check_with(docs, asked, PlacedElsewhere::default, &[])
}

fn check_with(
    docs: &DocumentState,
    asked: &RenameQuestion,
    placed: impl Fn() -> PlacedElsewhere,
    read_only_parents: &[PathBuf],
) -> Result<CheckedRename, RenameRefusal> {
    let answers = RenameAnswers {
        moved_away: &|_| None,
        history_missing: &|_| None,
        references: &|_, _| ReferencePlan {
            read_only_parents: read_only_parents.to_vec(),
            ..Default::default()
        },
        placed_elsewhere: &|_| placed(),
    };
    docs.check_file_rename(asked, &answers)
}

fn said(result: Result<CheckedRename, RenameRefusal>) -> String {
    match result {
        Err(RenameRefusal::Said(why)) => why,
        Err(RenameRefusal::Logged { shown, .. }) => shown,
        other => panic!("no spoken refusal: {other:?}"),
    }
}

#[test]
fn a_name_must_stay_in_its_folder_and_keep_its_extension() {
    let docs = docs();
    let why = |typed| said(check(&docs, &asked(&docs, typed)));
    assert_eq!(why("  "), "Name cannot be empty.");
    for typed in ["sub/a.snxsch", "..\\a.snxsch"] {
        assert_eq!(why(typed), "Name cannot contain path separators.");
    }
    let must_stay = "The file extension must stay \".snxsch\".";
    assert_eq!(why("main"), must_stay);
    let other_kind = why("main.snxpcb");
    assert!(other_kind.ends_with(must_stay) && other_kind != must_stay);
}

#[test]
fn a_rename_to_a_new_name_goes_on_and_to_the_same_name_does_nothing() {
    let docs = docs();
    let same = check(&docs, &asked(&docs, " top.snxsch "));
    assert!(matches!(same, Ok(CheckedRename::SameName)), "{same:?}");

    let checked = check(&docs, &asked(&docs, " main.snxsch "));
    let Ok(CheckedRename::File { to, new_name, .. }) = checked else {
        panic!("{checked:?}");
    };
    assert_eq!(to, Path::new("/w/foo/main.snxsch"));
    assert_eq!(new_name, "main.snxsch");
}

#[test]
fn a_file_being_read_or_restored_is_not_renamed() {
    let why = |prepare: fn(&mut DocumentState)| {
        let mut docs = docs();
        prepare(&mut docs);
        said(check(&docs, &asked(&docs, "main.snxsch")))
    };
    let opening = "This file is still opening; rename it once it has opened.";
    let opened = why(|docs| {
        docs.pending_opens.begin(TOP.into()).expect("it begins");
    });
    assert_eq!(opened, opening);
    assert_eq!(
        why(|docs| docs.recovery_check_due.push(TOP.into())),
        opening
    );
    let restored = why(|docs| {
        docs.pending_restores.begin(TOP.into()).expect("it begins");
    });
    assert!(restored.starts_with("A History restore of this file"));
}

#[test]
fn a_rename_waits_for_the_end_of_one_over_either_name() {
    for busy in [TOP, "/w/foo/main.snxsch"] {
        let mut docs = docs();
        let fold = docs.projects[0].case_fold;
        let op = (docs.pending_path_ops).begin(PathOpKind::Delete, vec![busy.into()], fold);
        said(check(&docs, &asked(&docs, "main.snxsch")));
        docs.finish_rename(op);
        assert!(check(&docs, &asked(&docs, "main.snxsch")).is_ok());
    }
}

/// A sheet other projects place is refused before the read-only parents are
/// named, and an unread one counts as placing it.
#[test]
fn a_sheet_others_place_or_might_place_is_not_renamed() {
    let docs = docs();
    let question = asked(&docs, "main.snxsch");
    let read_only = [PathBuf::from("/w/foo/power.snxsch")];
    let placed = || PlacedElsewhere {
        parents: vec!["/w/bar/x.snxsch".into()],
        unknown: None,
    };
    let why = said(check_with(&docs, &question, placed, &read_only));
    assert!(why.ends_with("the old name: /w/bar/x.snxsch"), "{why}");

    let unread = || PlacedElsewhere {
        parents: Vec::new(),
        unknown: Some("bar is unread".into()),
    };
    let why = said(check_with(&docs, &question, unread, &[]));
    assert!(why.contains("cannot be ruled out (bar is unread)"), "{why}");

    let refused = check_with(&docs, &question, PlacedElsewhere::default, &read_only);
    let expected = RenameRefusal::ReadOnlyParents(read_only.to_vec());
    assert_eq!(refused.expect_err("it is refused"), expected);
}

#[test]
fn a_name_another_known_file_has_is_taken() {
    let docs = docs();
    let clash = |typed| docs.rename_name_clash(&asked(&docs, typed));
    assert_eq!(clash(" power.snxsch ").as_deref(), Some("power.snxsch"));
    for free in ["main.snxsch", "top.snxsch", "", "sub/power.snxsch"] {
        assert_eq!(clash(free), None, "{free}");
    }
}

#[test]
fn only_a_sheets_rename_waits_and_only_in_an_open_project() {
    let mut docs = docs();
    let sheet = asked(&docs, "main.snxsch");
    assert!(docs.rename_waits_for(&sheet).is_some());
    let board = RenameQuestion {
        file: "/w/foo/a.snxpcb".into(),
        ..sheet.clone()
    };
    assert!(docs.rename_waits_for(&board).is_none());
    docs.projects.clear();
    assert!(docs.rename_waits_for(&sheet).is_none());
}

#[test]
fn a_question_stays_the_same_when_only_its_projects_place_changed() {
    let docs = docs();
    let first = asked(&docs, "main.snxsch");
    let moved = RenameQuestion {
        row: Some(3),
        ..first.clone()
    };
    assert!(first.is_still(&moved));
    assert!(!first.is_still(&asked(&docs, "other.snxsch")));
}

#[test]
fn a_rename_starts_only_when_every_parent_lies_in_the_admitted_folder() {
    let docs = docs();
    let (from, to) = (Path::new(TOP), Path::new("/w/foo/main.snxsch"));
    let plan = ReferencePlan {
        rewrites: vec![rewrite_in("/w/bar/x.snxsch")],
        ..Default::default()
    };
    let start = |row, is_covered: bool| {
        docs.check_rename_start(row, [from, to], &plan, |_| Ok(move |_: &Path| is_covered))
    };
    let owner = (docs.projects[0].id, docs.projects[0].path.clone());
    assert_eq!(start(Some(0), true), Ok(owner));
    let outside = start(Some(0), false).expect_err("it is outside");
    assert!(outside.starts_with("/w/bar/x.snxsch places this sheet"));
    let closed = start(Some(7), true);
    assert_eq!(closed, Err("The owning project is no longer open.".into()));
}

/// The registered rename of `top.snxsch`, which `power.snxsch` and
/// `/w/bar/x.snxsch` place.
fn request(docs: &mut DocumentState) -> FileRenameRequest {
    let owner = docs.projects[0].id;
    let (from, to) = (PathBuf::from(TOP), PathBuf::from("/w/foo/main.snxsch"));
    let moved = [from.clone(), to.clone()];
    let parent = PathBuf::from("/w/foo/power.snxsch");
    let started = docs.register_rename(PathOpKind::Rename, owner, moved, vec![parent.clone()]);
    assert_eq!(started.files, [from.clone(), to.clone(), parent]);
    let plan = ReferencePlan {
        rewrites: vec![
            rewrite_in("/w/bar/x.snxsch"),
            rewrite_in("/w/foo/power.snxsch"),
        ],
        ..Default::default()
    };
    FileRenameRequest {
        id: started.id,
        from,
        to,
        new_name: "main.snxsch".into(),
        owner: Some(owner),
        kind: FileRenameKind::Document(plan),
        asked_by: Subject::person(signex_io::ActorId::default_local()),
    }
}

#[test]
fn a_landed_rename_frees_its_files_and_lists_the_new_name() {
    let mut docs = docs();
    let request = request(&mut docs);
    let landed = docs
        .rename_landed(&request, Ok(EntryPatch::NotListed), &Default::default())
        .expect("it landed");
    assert!(!docs.pending_path_ops.is_registered(request.id));
    assert!(landed.renamed.is_some_and(|renamed| renamed.is_listed));
    assert_eq!(docs.projects[0].data.sheets[0].filename, "main.snxsch");
    let ParentsFollow::All(plan) = landed.parents else {
        panic!("its project is open");
    };
    assert_eq!(plan.rewrites.len(), 2);
}

#[test]
fn a_failed_rename_frees_its_files_and_changes_nothing() {
    let mut docs = docs();
    let request = request(&mut docs);
    let failed = docs.rename_landed(
        &request,
        Err(RenameIoError::TargetExists),
        &Default::default(),
    );
    assert_eq!(failed.expect_err("it failed"), RenameIoError::TargetExists);
    assert!(!docs.pending_path_ops.is_registered(request.id));
    assert_eq!(docs.projects[0].data.sheets[0].filename, "top.snxsch");
    assert!(!docs.has_dirty_documents());
}

#[test]
fn with_the_project_closed_only_the_parents_written_on_disk_follow() {
    let mut docs = docs();
    let request = request(&mut docs);
    docs.projects.clear();
    let written = ParentDisk::Written(Arc::new(Vec::new()), ContentHash::of(b""));
    let disk = ParentDiskOutcomes::from([
        (PathBuf::from("/w/bar/x.snxsch"), written),
        (
            PathBuf::from("/w/foo/power.snxsch"),
            ParentDisk::NothingToChange,
        ),
    ]);
    let landed = docs
        .rename_landed(&request, Ok(EntryPatch::NotListed), &disk)
        .expect("it landed");
    assert!(landed.renamed.is_none());
    let ParentsFollow::Written { plan, was_closed } = landed.parents else {
        panic!("its project is closed");
    };
    assert!(was_closed);
    let expected = rewrite_in("/w/bar/x.snxsch");
    assert_eq!(plan.rewrites, std::slice::from_ref(&expected));
}
