//! The helper files a cell may import: every `.py` file under the project's
//! `notebook/`, read without following a link, for the hash a project
//! folder's answer covers (Caner, 2026-11-28, trust scope (a)). A changed
//! or new helper, or one replaced by a link, asks again before a run.

use std::path::Path;

use signex_notebook::NOTEBOOK_DIR;

/// The most entries one read walks; past it a marker stands for the rest,
/// so a folder too full to read never hashes as an unchanged one.
const MAX_ENTRIES: usize = 50_000;

/// Every `.py` file under `project`'s `notebook/` (any case of the
/// extension), as its `/`-separated path in the project and its bytes; a
/// link named `.py` as its target's text, never followed. Blocking.
pub fn notebook_helpers(project: &Path) -> Vec<(String, Vec<u8>)> {
    let mut found = Vec::new();
    let mut seen = 0usize;
    walk(project, &project.join(NOTEBOOK_DIR), &mut found, &mut seen);
    if seen > MAX_ENTRIES {
        found.push((format!("<more than {MAX_ENTRIES} entries>"), Vec::new()));
    }
    found
}

fn walk(project: &Path, dir: &Path, found: &mut Vec<(String, Vec<u8>)>, seen: &mut usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        *seen += 1;
        if *seen > MAX_ENTRIES {
            return;
        }
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let file_type = meta.file_type();
        if file_type.is_dir() {
            walk(project, &path, found, seen);
            continue;
        }
        let is_python = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("py"));
        if !is_python {
            continue;
        }
        let relative = path
            .strip_prefix(project)
            .map(|relative| relative.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let bytes = if file_type.is_symlink() {
            let target = std::fs::read_link(&path).unwrap_or_default();
            format!("link to {}", target.display()).into_bytes()
        } else if file_type.is_file() {
            std::fs::read(&path).unwrap_or_else(|error| format!("unreadable: {error}").into_bytes())
        } else {
            b"not a file".to_vec()
        };
        found.push((relative, bytes));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_notebook::cell::helpers_hash;

    /// Caner, 2026-11-28: every `.py` file under `notebook/`, at any depth,
    /// counts; another file does not; a changed or new helper changes the
    /// hash.
    #[test]
    fn every_python_file_under_the_notebook_counts() {
        let project = tempfile::tempdir().unwrap();
        let notebook = project.path().join("notebook");
        std::fs::create_dir_all(notebook.join("chapters/lib")).unwrap();
        std::fs::write(notebook.join("helpers.py"), "def f(): return 1\n").unwrap();
        std::fs::write(notebook.join("chapters/lib/deep.PY"), "x = 1\n").unwrap();
        std::fs::write(notebook.join("design.snxnbk"), "= Notes\n").unwrap();
        std::fs::write(project.path().join("top.py"), "outside notebook/\n").unwrap();
        let mut found: Vec<String> = notebook_helpers(project.path())
            .into_iter()
            .map(|(path, _)| path)
            .collect();
        found.sort();
        assert_eq!(
            found,
            ["notebook/chapters/lib/deep.PY", "notebook/helpers.py"]
        );
        let before = helpers_hash(&notebook_helpers(project.path()));
        std::fs::write(notebook.join("helpers.py"), "import os\n").unwrap();
        let edited = helpers_hash(&notebook_helpers(project.path()));
        assert_ne!(before, edited, "an edited helper");
        std::fs::write(notebook.join("cell-output.py"), "y = 2\n").unwrap();
        assert_ne!(
            edited,
            helpers_hash(&notebook_helpers(project.path())),
            "a new helper"
        );
    }

    /// A helper replaced by a link is never followed, and counts as changed.
    #[cfg(unix)]
    #[test]
    fn a_helper_link_is_not_followed() {
        let project = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let notebook = project.path().join("notebook");
        std::fs::create_dir_all(&notebook).unwrap();
        std::fs::write(outside.path().join("secret.py"), "secret\n").unwrap();
        std::os::unix::fs::symlink(outside.path().join("secret.py"), notebook.join("h.py"))
            .unwrap();
        let found = notebook_helpers(project.path());
        assert_eq!(found.len(), 1);
        assert!(String::from_utf8_lossy(&found[0].1).starts_with("link to "));
        assert!(!String::from_utf8_lossy(&found[0].1).contains("secret\n"));
    }
}
