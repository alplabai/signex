//! The name rules of Package: plain names, kept names, owned folders, group
//! folders and the release folder's suffixes.

use std::collections::BTreeSet;
use std::path::PathBuf;

use super::*;
use crate::output_job::OutputGroup;

#[test]
fn a_plain_relative_name_keeps_its_parts() {
    assert_eq!(plain_relative("a.pdf"), Some(PathBuf::from("a.pdf")));
    assert_eq!(
        plain_relative("sub/a.pdf"),
        Some(PathBuf::from("sub").join("a.pdf"))
    );
}

#[test]
fn a_name_that_leaves_the_folder_is_not_plain() {
    for name in [
        "",
        "..",
        ".",
        "../x.pdf",
        "a//b.pdf",
        "/a.pdf",
        "a\\b.pdf",
        "C:x.pdf",
        "a.pdf.",
        "a.pdf ",
        "sub./a.pdf",
    ] {
        assert_eq!(plain_relative(name), None, "{name:?}");
    }
}

#[test]
fn a_file_name_gives_its_shown_name() {
    let placed = place_name("a.pdf", None).unwrap();
    assert_eq!(placed.relative, PathBuf::from("a.pdf"));
    assert_eq!(placed.shown, "a.pdf");
}

#[test]
fn a_group_folder_goes_before_the_name() {
    for group in OutputGroup::ALL {
        let placed = place_name("a.pdf", Some(group.folder())).unwrap();
        assert_eq!(placed.shown, format!("{}/a.pdf", group.folder()));
        assert_eq!(placed.relative, PathBuf::from(group.folder()).join("a.pdf"));
    }
}

#[test]
fn a_name_outside_the_folder_is_refused_as_given() {
    assert_eq!(
        place_name("../x.pdf", Some("Reports")),
        Err(PlaceRefusal::NotAFileName("../x.pdf".to_string()))
    );
}

/// A dot name or a Signex document, as the file or as a folder, is never
/// replaced.
#[test]
fn a_kept_name_is_refused_as_shown() {
    for name in [
        ".git",
        ".gitignore",
        ".signex/a.pdf",
        "ProjectA.snxprj",
        "main.SNXSCH",
        "x/job.snxout",
        "a.snx",
    ] {
        assert_eq!(
            place_name(name, None),
            Err(PlaceRefusal::KeptName(name.to_string())),
            "{name}"
        );
    }
    assert_eq!(
        place_name(".git", Some("Reports")),
        Err(PlaceRefusal::KeptName("Reports/.git".to_string()))
    );
    assert!(place_name("a.snxx.pdf", None).is_ok());
    assert!(place_name("snx.pdf", None).is_ok());
}

#[test]
fn a_dot_name_or_a_signex_document_is_kept() {
    assert!(is_kept(".git"));
    assert!(is_kept(".signex"));
    assert!(is_kept("a.snxsch"));
    assert!(is_design_file("A.SNXPRJ"));
    assert!(!is_kept("report.pdf"));
    assert!(!is_design_file("report.pdf"));
    assert!(!is_design_file("snx"));
}

/// Each folder of the project's own content, in any case, and every dot
/// folder is one a run never writes in.
#[test]
fn each_project_owned_folder_is_refused() {
    for name in ["assets", "notebook", "library", "libraries", "reuse-blocks"] {
        assert!(is_owned_folder(name), "{name}");
        assert!(is_owned_folder(&name.to_uppercase()), "{name}");
    }
    assert_eq!(PROJECT_OWNED.len(), 5);
    for name in [".git", ".signex", ".anything"] {
        assert!(is_owned_folder(name), "{name}");
    }
    for name in ["out", "release", "assets2", "my-library"] {
        assert!(!is_owned_folder(name), "{name}");
    }
}

#[test]
fn the_release_candidates_run_from_the_name_to_99() {
    let all: Vec<String> = release_candidates("R1-2026-01-02").collect();
    assert_eq!(all.len(), 99);
    assert_eq!(all[0], "R1-2026-01-02");
    assert_eq!(all[1], "R1-2026-01-02-2");
    assert_eq!(all[2], "R1-2026-01-02-3");
    assert_eq!(all[98], "R1-2026-01-02-99");
}

fn taken(names: &[&str]) -> impl Fn(&str) -> bool {
    let set: BTreeSet<String> = names.iter().map(|n| n.to_string()).collect();
    move |name| set.contains(name)
}

#[test]
fn a_free_name_is_the_release_name_itself() {
    assert_eq!(free_release_name("r", taken(&[])), Some("r".to_string()));
}

#[test]
fn a_taken_name_gets_the_next_free_suffix() {
    assert_eq!(
        free_release_name("r", taken(&["r"])),
        Some("r-2".to_string())
    );
    assert_eq!(
        free_release_name("r", taken(&["r", "r-2", "r-3"])),
        Some("r-4".to_string())
    );
    // A gap is filled: the first free one wins.
    assert_eq!(
        free_release_name("r", taken(&["r", "r-3"])),
        Some("r-2".to_string())
    );
}

/// #4287: a folder named as a document, or below one, by the closed list of
/// document extensions in any case; a name only like one is not.
#[test]
fn a_document_folder_is_one_named_as_a_document_or_below_one() {
    use std::path::Path;
    let named = |path: &str| document_folder(Path::new(path));
    assert_eq!(named("/w/Board.snxpcb"), Some(DocumentFolder::Named));
    assert_eq!(named("/w/parts.SNXLIB"), Some(DocumentFolder::Named));
    assert_eq!(named("/w/Board.snxpcb/out"), Some(DocumentFolder::Below));
    assert_eq!(named("Board.snxpcb/a/b"), Some(DocumentFolder::Below));
    assert_eq!(named("/w/out.snx_backup"), None);
    assert_eq!(named("/w/out.snx_backup/x"), None);
    assert_eq!(named("/w/out"), None);
}

#[test]
fn the_last_suffix_is_99_and_then_there_is_none() {
    let mut every: Vec<String> = vec!["r".to_string()];
    every.extend((2..=99).map(|n| format!("r-{n}")));
    let every: BTreeSet<String> = every.into_iter().collect();
    assert_eq!(free_release_name("r", |n| every.contains(n)), None);
    let mut all_but_99 = every.clone();
    all_but_99.remove("r-99");
    assert_eq!(
        free_release_name("r", |n| all_but_99.contains(n)),
        Some("r-99".to_string())
    );
    assert!(!every.contains("r-100"));
}
