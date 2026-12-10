//! `ensure_lfs_attributes` leaves a symlinked `.gitattributes` a link.

#[cfg(unix)]
#[test]
fn a_symlinked_gitattributes_stays_a_link_and_its_target_gains_the_rules() {
    let dir = tempfile::tempdir().expect("tempdir");
    let target = dir.path().join("shared-attributes");
    std::fs::write(&target, "* text=auto\n").expect("write target");
    let root = dir.path().join("lib");
    std::fs::create_dir_all(&root).expect("root");
    let link = root.join(".gitattributes");
    std::os::unix::fs::symlink(&target, &link).expect("symlink");

    let changed = super::helpers::ensure_lfs_attributes(&root).expect("ensure");

    assert!(changed);
    assert!(
        std::fs::symlink_metadata(&link)
            .expect("meta")
            .file_type()
            .is_symlink(),
        "the link was replaced by a regular file"
    );
    let text = std::fs::read_to_string(&target).expect("read target");
    assert!(text.contains("filter=lfs"), "{text}");
    assert!(text.contains("* text=auto"), "{text}");
}
