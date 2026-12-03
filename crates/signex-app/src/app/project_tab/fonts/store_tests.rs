//! #3491: a font copy that could not be removed says why in Messages after
//! its long path.

use signex_i18n::I18n;

use super::remove_copy_now;

/// A folder stands where the copy is, so removing it as a file fails on
/// every platform without a held handle or a read-only folder.
#[test]
fn a_copy_left_behind_says_why_after_a_long_path() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::Builder::new()
        .prefix(&"font-copy-3491-".repeat(7))
        .tempdir()
        .expect("tempdir");
    let copy = "assets/fonts/left3491.ttf";
    let target = dir.path().join(copy);
    std::fs::create_dir_all(&target).expect("a folder at the copy's path");
    assert!(target.as_os_str().len() > 100, "{}", target.display());

    remove_copy_now(dir.path(), copy, &I18n::en_us());

    assert!(target.exists(), "nothing was removed");
    assert!(crate::diagnostics::said_whole(
        &target,
        "was copied for a font that was not added and could not be removed: "
    ));
}
