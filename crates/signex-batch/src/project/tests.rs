//! Loading a project through the in-memory port.

use std::path::{Path, PathBuf};

use signex_types::schematic::SchematicSheet;

use super::{LoadError, load_project, load_sheets};
use crate::files::FileError;
use crate::testing::{
    MemoryFiles, project_file, project_file_rooted, sheet_file, shown, valueless_part,
};

fn two_page_project() -> MemoryFiles {
    MemoryFiles::new()
        .with(
            "/work/p/p.snxprj",
            project_file(&["root.snxsch", "page2.snxsch"], None),
        )
        .with(
            "/work/p/root.snxsch",
            sheet_file(&SchematicSheet::default()),
        )
        .with("/work/p/page2.snxsch", sheet_file(&valueless_part()))
}

#[test]
fn a_relative_project_path_is_made_absolute_through_the_port() {
    let files = two_page_project();

    let project = load_project(&files, Path::new("p/p.snxprj")).expect("loads");

    assert_eq!(project.dir, Path::new("/work/p"));
    assert_eq!(project.root, Path::new("/work/p/root.snxsch"));
    assert_eq!(
        project.pages,
        [
            PathBuf::from("/work/p/root.snxsch"),
            PathBuf::from("/work/p/page2.snxsch")
        ]
    );
}

#[test]
fn every_declared_page_is_read_not_only_the_root() {
    let files = two_page_project();
    let project = load_project(&files, Path::new("p/p.snxprj")).expect("loads");

    let set = load_sheets(&files, &project);

    let mut loaded: Vec<_> = set.assembled.sheets.keys().cloned().collect();
    loaded.sort();
    assert_eq!(
        loaded,
        [
            PathBuf::from("/work/p/page2.snxsch"),
            PathBuf::from("/work/p/root.snxsch")
        ]
    );
    assert!(set.assembled.failed.is_empty());
    assert!(set.assembled.absent.is_empty());
}

#[test]
fn a_missing_project_file_is_unreadable() {
    let files = MemoryFiles::new();

    let error = load_project(&files, Path::new("gone.snxprj"))
        .err()
        .expect("missing");

    assert!(
        matches!(
            error,
            LoadError::Unreadable {
                why: FileError::NotFound,
                ..
            }
        ),
        "{error}"
    );
    assert!(
        error.to_string().contains(&shown("/work/gone.snxprj")),
        "{error}"
    );
}

#[test]
fn a_file_that_is_not_a_project_is_refused() {
    let files = MemoryFiles::new()
        .with("/work/p/p.snxsch", b"".to_vec())
        .with("/work/p/p.snxprj", b"{ not json".to_vec());

    let wrong_kind = load_project(&files, Path::new("p/p.snxsch"))
        .err()
        .expect("a sheet is not a project");
    let corrupt = load_project(&files, Path::new("p/p.snxprj"))
        .err()
        .expect("corrupt JSON");

    assert!(matches!(wrong_kind, LoadError::Invalid(_)), "{wrong_kind}");
    assert!(matches!(corrupt, LoadError::Invalid(_)), "{corrupt}");
}

#[test]
fn an_unparseable_sheet_is_failed_and_a_missing_one_is_absent() {
    let files = MemoryFiles::new()
        .with(
            "/work/p/p.snxprj",
            project_file(&["root.snxsch", "bad.snxsch", "gone.snxsch"], None),
        )
        .with(
            "/work/p/root.snxsch",
            sheet_file(&SchematicSheet::default()),
        )
        .with("/work/p/bad.snxsch", b"not a sheet at all".to_vec());
    let project = load_project(&files, Path::new("p/p.snxprj")).expect("loads");

    let set = load_sheets(&files, &project);

    assert_eq!(set.assembled.failed.len(), 1);
    assert_eq!(set.assembled.failed[0].0, Path::new("/work/p/bad.snxsch"));
    assert_eq!(set.assembled.absent, [PathBuf::from("/work/p/gone.snxsch")]);
    assert!(
        set.assembled
            .sheets
            .contains_key(Path::new("/work/p/root.snxsch"))
    );
}

/// The text is a sheet; the name is no sheet's, so nothing asks for it. A
/// name in capital letters is read, and a file that is not there is absent.
#[test]
fn a_page_without_a_sheets_name_is_failed_and_never_read() {
    let files = MemoryFiles::new()
        .with(
            "/work/p/p.snxprj",
            project_file(
                &["root.snxsch", "page.txt", "MORE.SNXSCH", "gone.txt"],
                None,
            ),
        )
        .with(
            "/work/p/root.snxsch",
            sheet_file(&SchematicSheet::default()),
        )
        .with("/work/p/page.txt", sheet_file(&valueless_part()))
        .with("/work/p/MORE.SNXSCH", sheet_file(&valueless_part()));
    let project = load_project(&files, Path::new("p/p.snxprj")).expect("loads");

    let set = load_sheets(&files, &project);

    let page = PathBuf::from("/work/p/page.txt");
    let why = "is not read: its extension is .txt, and a sheet file has the extension .snxsch";
    assert_eq!(set.assembled.failed, [(page.clone(), why.to_string())]);
    assert_eq!(set.assembled.absent, [PathBuf::from("/work/p/gone.txt")]);
    assert!(!files.asked_to_read().contains(&page));
    let more = Path::new("/work/p/MORE.SNXSCH");
    assert!(set.assembled.sheets.contains_key(more));
}

#[test]
fn a_project_with_no_root_and_no_pages_names_nothing_to_check() {
    let json = br#"{"name":"p","dir":"","schematic_root":null,"pcb_file":null}"#;
    let files = MemoryFiles::new().with("/work/p/p.snxprj", json.to_vec());

    let error = load_project(&files, Path::new("p/p.snxprj"))
        .err()
        .expect("nothing to check");

    assert!(matches!(error, LoadError::NoRoot(_)), "{error}");
}

#[test]
fn a_page_outside_the_project_folder_is_refused_and_never_read() {
    let files = MemoryFiles::new()
        .with(
            "/work/p/p.snxprj",
            project_file(
                &[
                    "root.snxsch",
                    "../other/sheet.snxsch",
                    "/etc/abs.snxsch",
                    "sub/nested.snxsch",
                ],
                None,
            ),
        )
        .with(
            "/work/p/root.snxsch",
            sheet_file(&SchematicSheet::default()),
        )
        .with(
            "/work/other/sheet.snxsch",
            sheet_file(&SchematicSheet::default()),
        )
        .with("/etc/abs.snxsch", sheet_file(&SchematicSheet::default()))
        .with(
            "/work/p/sub/nested.snxsch",
            sheet_file(&SchematicSheet::default()),
        );
    let project = load_project(&files, Path::new("p/p.snxprj")).expect("loads");

    let set = load_sheets(&files, &project);

    let refused: Vec<&str> = project
        .refused_pages
        .iter()
        .map(|r| r.entry.as_str())
        .collect();
    assert_eq!(refused, ["../other/sheet.snxsch", "/etc/abs.snxsch"]);
    // The nested page is still a page of the project.
    assert!(
        set.assembled
            .sheets
            .contains_key(Path::new("/work/p/sub/nested.snxsch"))
    );
    let asked = files.asked_to_read();
    assert!(
        !asked.contains(&PathBuf::from("/work/other/sheet.snxsch")),
        "{asked:?}"
    );
    assert!(
        !asked.contains(&PathBuf::from("/etc/abs.snxsch")),
        "{asked:?}"
    );
    let notes = crate::erc::sheet_notes(&set, "ERC");
    assert!(
        notes
            .iter()
            .any(|n| n.contains("../other/sheet.snxsch") && n.contains(&shown("/work/p"))),
        "{notes:?}"
    );
}

#[test]
fn a_refused_first_page_with_no_declared_root_refuses_the_run() {
    let json = br#"{"name":"p","dir":"","schematic_root":null,"pcb_file":null,
        "sheets":[{"name":"top","filename":"../top.snxsch"},
                  {"name":"child","filename":"child.snxsch"}]}"#;
    let files = MemoryFiles::new()
        .with("/work/p/p.snxprj", json.to_vec())
        .with("/work/top.snxsch", sheet_file(&SchematicSheet::default()))
        .with(
            "/work/p/child.snxsch",
            sheet_file(&SchematicSheet::default()),
        );

    let error = load_project(&files, Path::new("p/p.snxprj"))
        .err()
        .expect("refused");

    assert!(matches!(error, LoadError::RootRefused(_)), "{error}");
    let message = error.to_string();
    assert!(message.contains("../top.snxsch"), "{message}");
    assert!(message.contains(&shown("/work/p")), "{message}");
    let asked = files.asked_to_read();
    assert!(
        !asked.contains(&PathBuf::from("/work/top.snxsch")),
        "{asked:?}"
    );
    assert!(
        !asked.contains(&PathBuf::from("/work/p/child.snxsch")),
        "{asked:?}"
    );
}

#[test]
fn a_root_outside_the_project_folder_is_refused() {
    let files = MemoryFiles::new()
        .with(
            "/work/p/p.snxprj",
            project_file_rooted("../other/root.snxsch", &["page.snxsch"], None),
        )
        .with(
            "/work/other/root.snxsch",
            sheet_file(&SchematicSheet::default()),
        );

    let error = load_project(&files, Path::new("p/p.snxprj"))
        .err()
        .expect("refused");

    assert!(matches!(error, LoadError::RootRefused(_)), "{error}");
    let message = error.to_string();
    assert!(message.contains("../other/root.snxsch"), "{message}");
    assert!(message.contains(&shown("/work/p")), "{message}");
    assert!(
        !files
            .asked_to_read()
            .contains(&PathBuf::from("/work/other/root.snxsch"))
    );
}
