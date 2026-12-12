//! #3819: the recovery code compares names "up to case" with the path key's
//! fold (`signex_types::path_key::fold_name`), not `str::to_lowercase`.

use std::path::Path;

use super::keys::has_case_variant;

fn touch(path: &Path) {
    std::fs::write(path, b"x").expect("write");
}

/// A file whose name differs from the document's only by a final sigma
/// (`Σ` lowercases to `ς` at the end of a word, the path key folds both to
/// `σ`) is a case variant, so a copy under a case-merging key is not
/// adopted for the wrong file. The `_` ends the word: before a `.` and a
/// letter, `Σ` is not final and lowercases to `σ` anyway.
#[test]
fn a_final_sigma_spelling_is_a_case_variant() {
    let tmp = tempfile::tempdir().expect("tempdir");
    touch(&tmp.path().join("\u{3bf}\u{3b4}\u{3bf}\u{3c3}_1.snxsch"));
    assert!(has_case_variant(
        &tmp.path().join("\u{39f}\u{394}\u{39f}\u{3a3}_1.snxsch")
    ));
}

/// A long s (`ſ`) folds to `s` under the path key; `to_lowercase` keeps it.
#[test]
fn a_long_s_spelling_is_a_case_variant() {
    let tmp = tempfile::tempdir().expect("tempdir");
    touch(&tmp.path().join("\u{17f}heet.snxsch"));
    assert!(has_case_variant(&tmp.path().join("sheet.snxsch")));
}

/// Behaviour pin: a name that differs by more than case is no variant.
#[test]
fn another_name_is_no_case_variant() {
    let tmp = tempfile::tempdir().expect("tempdir");
    touch(&tmp.path().join("other.snxsch"));
    assert!(!has_case_variant(&tmp.path().join("sheet.snxsch")));
}
