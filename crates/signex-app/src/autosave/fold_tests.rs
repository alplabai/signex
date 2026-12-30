//! #3819: the recovery code compares names "up to case" with the path key's
//! fold (`signex_types::path_key::fold_name`), not `str::to_lowercase`. The
//! recovery store's own tests hold it for a file named like the document.

use std::path::Path;

use super::keys::{KeyForm, key_for};
use super::sidecar::{bytes_hash, log_unmatched_spellings};

fn touch(path: &Path) {
    std::fs::write(path, b"x").expect("write");
}

/// A recovery copy named for a long-s spelling of the document is logged as
/// stranded: its stem folds to the document's name as the path key folds it.
#[test]
fn a_long_s_recovery_name_is_logged_as_a_spelling_of_the_document() {
    let _ = crate::diagnostics::init_logging();
    let tmp = tempfile::tempdir().expect("tempdir");
    let recovery = tmp.path().join("recovery");
    std::fs::create_dir(&recovery).expect("mkdir");
    touch(&recovery.join("\u{17f}heet.snxsch-0123456789abcdef.recovery"));

    let caught = crate::diagnostics::Capture::begin();
    log_unmatched_spellings(&recovery, &tmp.path().join("sheet.snxsch"));
    let lines = caught.finish();

    assert!(
        lines.iter().any(|l| l.message.contains("is named like")),
        "{:?}",
        lines.iter().map(|l| &l.message).collect::<Vec<_>>()
    );
}

/// Behaviour pin (data loss): the merging recovery key of an existing name
/// is the one earlier builds wrote, so a copy filed before #3819 is found.
#[test]
fn the_merging_recovery_key_of_a_final_sigma_name_is_unchanged() {
    let dir = Path::new("/r");
    let key = key_for(
        dir,
        Path::new("/w/\u{39f}\u{394}\u{39f}\u{3a3}_1.snxsch"),
        KeyForm::Keyed(true),
    );
    let folded = "/w/\u{3bf}\u{3b4}\u{3bf}\u{3c3}_1.snxsch";
    let name = "\u{3bf}\u{3b4}\u{3bf}\u{3c3}_1.snxsch";
    let hash = bytes_hash(folded.as_bytes());
    assert_eq!(key, dir.join(format!("{name}-{hash:016x}.recovery")));
}
