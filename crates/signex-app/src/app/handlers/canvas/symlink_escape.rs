//! Whether a write would leave the project folder through a link. Reads the
//! disk; the path rules that do not are in `state/child_sheet_path.rs`.

use std::path::Path;

/// Whether writing `path` would land outside `project_dir` through a symlink:
/// the nearest ancestor of `path` that exists, with links resolved, must stay
/// inside the project folder with links resolved. Reads the disk.
pub(crate) fn escapes_through_symlink(project_dir: &Path, path: &Path) -> bool {
    let Ok(root) = project_dir.canonicalize() else {
        return false;
    };
    let nearest = path.ancestors().find(|a| a.exists());
    nearest
        .and_then(|a| a.canonicalize().ok())
        .is_some_and(|real| !real.starts_with(&root))
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    #[test]
    fn a_symlinked_sub_folder_that_leaves_the_project_is_caught() {
        use super::escapes_through_symlink;

        let dir = tempfile::tempdir().expect("tempdir");
        let project = dir.path().join("proj");
        let outside = dir.path().join("outside");
        std::fs::create_dir_all(&project).expect("project");
        std::fs::create_dir_all(&outside).expect("outside");
        std::os::unix::fs::symlink(&outside, project.join("link")).expect("symlink");
        let through = project.join("link").join("new").join("x.snxsch");
        assert!(escapes_through_symlink(&project, &through));
        assert!(!escapes_through_symlink(
            &project,
            &project.join("fresh").join("x.snxsch")
        ));
    }
}
