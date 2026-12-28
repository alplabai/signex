use std::sync::Arc;

use super::*;

const FILE: &str = "assets/images/abc.png";
const OTHER: &str = "assets/images/def.png";

fn picture(file: &str, bytes: &[u8]) -> PictureFile {
    (file.to_string(), Arc::from(bytes))
}

#[test]
fn a_written_picture_reads_back_and_the_same_bytes_count_as_written() {
    let dir = tempfile::tempdir().unwrap();
    let written = write_folder_pictures(dir.path(), &[picture(FILE, b"one")]).unwrap();
    assert_eq!(written, [FILE]);
    assert_eq!(read_folder_picture(dir.path(), FILE).unwrap(), b"one");
    let again = write_folder_pictures(dir.path(), &[picture(FILE, b"one")]).unwrap();
    assert!(again.is_empty(), "the same bytes are kept: {again:?}");
}

#[test]
fn another_picture_at_the_path_is_never_replaced() {
    let dir = tempfile::tempdir().unwrap();
    write_folder_pictures(dir.path(), &[picture(FILE, b"one")]).unwrap();
    let refused = write_folder_pictures(dir.path(), &[picture(FILE, b"two")]);
    assert!(
        matches!(refused, Err(LibraryError::Conflict(_))),
        "{refused:?}"
    );
    assert_eq!(read_folder_picture(dir.path(), FILE).unwrap(), b"one");
}

/// #4381 review: every path is checked before the first write, so a
/// conflict on the second picture leaves the first unwritten.
#[test]
fn a_conflict_on_a_later_picture_writes_none() {
    let dir = tempfile::tempdir().unwrap();
    write_folder_pictures(dir.path(), &[picture(OTHER, b"there")]).unwrap();
    let refused = write_folder_pictures(
        dir.path(),
        &[picture(FILE, b"one"), picture(OTHER, b"another")],
    );
    assert!(
        matches!(refused, Err(LibraryError::Conflict(_))),
        "{refused:?}"
    );
    assert!(
        matches!(
            read_folder_picture(dir.path(), FILE),
            Err(LibraryError::NotFound(_))
        ),
        "the first picture was written"
    );
}

#[test]
fn a_missing_picture_is_not_found_and_a_path_outside_the_folder_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let missing = read_folder_picture(dir.path(), FILE);
    assert!(
        matches!(missing, Err(LibraryError::NotFound(_))),
        "{missing:?}"
    );
    for outside in ["../x.png", "symbols/x.png", "/etc/passwd"] {
        let refused = read_folder_picture(dir.path(), outside);
        assert!(
            matches!(refused, Err(LibraryError::InvalidData(_))),
            "{outside}: {refused:?}"
        );
    }
}

/// #4381 review: a folder whose link leads out of the library, and a
/// library folder that cannot be resolved, are refused, not read.
#[cfg(unix)]
#[test]
fn a_link_out_of_the_library_and_an_unresolvable_root_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("abc.png"), b"secret").unwrap();
    std::fs::create_dir_all(dir.path().join("assets")).unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("assets/images")).unwrap();
    let refused = read_folder_picture(dir.path(), FILE);
    assert!(refused.is_err(), "read through the link: {refused:?}");

    let gone = dir.path().join("no-such-library");
    let refused = read_folder_picture(&gone, FILE);
    assert!(refused.is_err(), "an unresolvable root: {refused:?}");
    let refused = write_folder_pictures(&gone, &[picture(FILE, b"one")]);
    assert!(refused.is_err(), "a write into a missing root: {refused:?}");
}

/// #4381 re-review: a link higher up the chain, at `assets` with no
/// `images` folder under it, leads neither the read nor the write (which
/// makes the folders it lacks) out of the library.
#[cfg(unix)]
#[test]
fn a_link_at_the_assets_folder_leads_no_read_or_write_out_of_the_library() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("assets")).unwrap();

    let refused = write_folder_pictures(dir.path(), &[picture(FILE, b"one")]);
    assert!(refused.is_err(), "write through the link: {refused:?}");
    assert!(
        !outside.path().join("images").exists(),
        "nothing is made outside the library"
    );

    std::fs::create_dir(outside.path().join("images")).unwrap();
    std::fs::write(outside.path().join("images/abc.png"), b"secret").unwrap();
    let refused = read_folder_picture(dir.path(), FILE);
    assert!(
        !matches!(refused, Ok(_) | Err(LibraryError::NotFound(_))),
        "read through the link: {refused:?}"
    );
}
