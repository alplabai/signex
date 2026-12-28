use super::*;

const FILE: &str = "assets/images/abc.png";

#[test]
fn a_written_picture_reads_back_and_the_same_bytes_count_as_written() {
    let dir = tempfile::tempdir().unwrap();
    assert!(write_picture_asset(dir.path(), FILE, b"one").unwrap());
    assert_eq!(read_picture_asset(dir.path(), FILE).unwrap(), b"one");
    assert!(!write_picture_asset(dir.path(), FILE, b"one").unwrap());
}

#[test]
fn another_picture_at_the_path_is_never_replaced() {
    let dir = tempfile::tempdir().unwrap();
    write_picture_asset(dir.path(), FILE, b"one").unwrap();
    let refused = write_picture_asset(dir.path(), FILE, b"two");
    assert!(
        matches!(refused, Err(LibraryError::Conflict(_))),
        "{refused:?}"
    );
    assert_eq!(read_picture_asset(dir.path(), FILE).unwrap(), b"one");
}

#[test]
fn a_missing_picture_is_not_found_and_a_path_outside_the_folder_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let missing = read_picture_asset(dir.path(), FILE);
    assert!(
        matches!(missing, Err(LibraryError::NotFound(_))),
        "{missing:?}"
    );
    for outside in ["../x.png", "symbols/x.png", "/etc/passwd"] {
        let refused = read_picture_asset(dir.path(), outside);
        assert!(
            matches!(refused, Err(LibraryError::InvalidData(_))),
            "{outside}: {refused:?}"
        );
    }
}
