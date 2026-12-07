//! Declared pages confined to the project folder (#3638).

use std::path::{Path, PathBuf};

use super::*;

fn refusal(entry: &str, kind: DeclaredPageRefusalKind) -> DeclaredPageRefusal {
    DeclaredPageRefusal {
        entry: entry.to_string(),
        project: PathBuf::from("/p"),
        kind,
    }
}

#[test]
fn a_parent_directory_page_is_refused_naming_the_entry_and_the_project() {
    let error = resolve_declared_page(Path::new("/p"), "../other/sheet.snxsch").unwrap_err();

    assert_eq!(
        error,
        refusal("../other/sheet.snxsch", DeclaredPageRefusalKind::Escapes)
    );
    let message = error.to_string();
    assert!(message.contains("../other/sheet.snxsch"), "{message}");
    assert!(message.contains("/p"), "{message}");
}

#[test]
fn an_absolute_page_is_refused_even_inside_the_folder() {
    for entry in ["/etc/x.snxsch", "/p/x.snxsch", "\\x.snxsch", "C:\\x.snxsch"] {
        assert_eq!(
            resolve_declared_page(Path::new("/p"), entry),
            Err(refusal(entry, DeclaredPageRefusalKind::Absolute)),
            "{entry}"
        );
    }
}

#[test]
fn a_nested_page_resolves() {
    let dir = Path::new("/p");
    assert_eq!(
        resolve_declared_page(dir, "sub/x.snxsch"),
        Ok(PathBuf::from("/p/sub/x.snxsch"))
    );
    assert_eq!(
        resolve_declared_page(dir, " sub/../x.snxsch "),
        Ok(PathBuf::from("/p/x.snxsch"))
    );
}

#[test]
fn a_blank_entry_is_refused() {
    assert_eq!(
        resolve_declared_page(Path::new("/p"), "  "),
        Err(refusal("", DeclaredPageRefusalKind::Blank))
    );
}

#[test]
fn a_project_with_no_folder_part_confines_pages_to_the_working_folder() {
    let none = Path::new("");
    assert_eq!(
        resolve_declared_page(none, "a.snxsch"),
        Ok(PathBuf::from("a.snxsch"))
    );
    assert_eq!(
        resolve_declared_page(none, "sub/../a.snxsch"),
        Ok(PathBuf::from("a.snxsch"))
    );
    for entry in ["../a.snxsch", "sub/../../a.snxsch", "/a.snxsch"] {
        assert!(resolve_declared_page(none, entry).is_err(), "{entry}");
    }
    assert_eq!(
        resolve_declared_page(none, " ").unwrap_err().kind,
        DeclaredPageRefusalKind::Blank
    );
}

#[test]
fn a_path_that_climbs_out_after_descending_is_refused() {
    assert_eq!(
        resolve_declared_page(Path::new("/p"), "sub/../../x.snxsch")
            .unwrap_err()
            .kind,
        DeclaredPageRefusalKind::Escapes
    );
}
