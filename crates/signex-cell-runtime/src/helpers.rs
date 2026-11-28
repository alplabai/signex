//! The files under the project's `notebook/` a cell may import, for the
//! hash a project folder's answer covers (Caner, 2026-11-28, trust scope
//! (a)). Every `.py`/`.pyw` file is hashed, streamed, through no link that
//! leads out of the project. Everything here fails closed (review of the
//! 2026-11-28 rulings, M2, M3, m2, m3): compiled or packed Python
//! (`__pycache__`, `.pyc`, `.zip`, `.whl`, `.egg`), a link out of the
//! project or nowhere a cell could import through, a folder or file that
//! cannot be read, too many entries or too many bytes, or `notebook/`
//! itself a link: no cell runs, and the reason is named. Not covered, and
//! documented: data a cell reads and `exec`s itself, and `.py` files
//! outside `notebook/` a cell puts on `sys.path`.

use std::collections::BTreeSet;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use signex_notebook::NOTEBOOK_DIR;
use signex_notebook::cell::{HelperIssue, WorkerProblem};

/// The most entries one read walks; past it no cell runs.
pub const MAX_HELPER_ENTRIES: usize = 50_000;
/// The largest helper file hashed; past it no cell runs.
pub const MAX_HELPER_BYTES: u64 = 8 << 20;
/// The most bytes of helper files hashed in all; past it no cell runs.
pub const MAX_HELPERS_BYTES: u64 = 64 << 20;

/// The extensions of source a cell may import.
const SOURCE: [&str; 2] = ["py", "pyw"];
/// Compiled or packed Python, which would import over (or instead of) the
/// source the person can read: never in a project's `notebook/`.
const PACKED: [&str; 6] = ["pyc", "pyo", "pyz", "zip", "whl", "egg"];

fn refusal(path: &str, issue: HelperIssue) -> WorkerProblem {
    WorkerProblem::HelperFiles {
        path: path.to_string(),
        issue,
    }
}

fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

/// Whether a file or folder of this name is compiled or packed Python
/// (`__pycache__`, `.pyc`, `.pyo`, `.pyz`, `.zip`, `.whl`, `.egg`), which
/// may not be under `notebook/`.
pub fn is_packed_python(name: &str) -> bool {
    name.eq_ignore_ascii_case("__pycache__") || PACKED.contains(&extension(name).as_str())
}

/// Every source file under `project`'s `notebook/`, as its `/`-separated
/// path in the project (through a link, the link's path) and the SHA-256
/// of its bytes; or why no cell may run. No `notebook/` is none. Blocking.
pub fn notebook_helpers(project: &Path) -> Result<Vec<(String, Vec<u8>)>, WorkerProblem> {
    let root = project.join(NOTEBOOK_DIR);
    let meta = match std::fs::symlink_metadata(&root) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err(refusal(NOTEBOOK_DIR, HelperIssue::Unreadable)),
    };
    if meta.file_type().is_symlink() {
        return Err(refusal(NOTEBOOK_DIR, HelperIssue::Link));
    }
    if !meta.is_dir() {
        return Err(refusal(NOTEBOOK_DIR, HelperIssue::NotAFolder));
    }
    let real_project = std::fs::canonicalize(project)
        .map_err(|_| refusal(&project.display().to_string(), HelperIssue::Unreadable))?;
    let real_root =
        std::fs::canonicalize(&root).map_err(|_| refusal(NOTEBOOK_DIR, HelperIssue::Unreadable))?;
    let mut walk = Walk {
        real_project,
        visited: BTreeSet::from([real_root.clone()]),
        folders: vec![(real_root, NOTEBOOK_DIR.to_string())],
        found: Vec::new(),
        seen: 0,
        bytes: 0,
    };
    while let Some((dir, shown)) = walk.folders.pop() {
        walk.folder(&dir, &shown)?;
    }
    walk.found.sort();
    Ok(walk.found)
}

/// One read of `notebook/`, a folder at a time (no recursion: no open
/// folder per level).
struct Walk {
    real_project: PathBuf,
    /// The folders walked, resolved, so a link back up is walked once.
    visited: BTreeSet<PathBuf>,
    /// Still to walk: the folder, resolved, and its path as shown.
    folders: Vec<(PathBuf, String)>,
    found: Vec<(String, Vec<u8>)>,
    seen: usize,
    bytes: u64,
}

impl Walk {
    fn folder(&mut self, dir: &Path, shown: &str) -> Result<(), WorkerProblem> {
        let entries =
            std::fs::read_dir(dir).map_err(|_| refusal(shown, HelperIssue::Unreadable))?;
        for entry in entries {
            let entry = entry.map_err(|_| refusal(shown, HelperIssue::Unreadable))?;
            self.seen += 1;
            if self.seen > MAX_HELPER_ENTRIES {
                return Err(refusal(shown, HelperIssue::TooMany));
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            let shown = format!("{shown}/{name}");
            self.entry(&path, &name, &shown)?;
        }
        Ok(())
    }

    fn entry(&mut self, path: &Path, name: &str, shown: &str) -> Result<(), WorkerProblem> {
        let unreadable = || refusal(shown, HelperIssue::Unreadable);
        let meta = std::fs::symlink_metadata(path).map_err(|_| unreadable())?;
        let extension = extension(name);
        let importable = SOURCE.contains(&extension.as_str())
            || PACKED.contains(&extension.as_str())
            || name.eq_ignore_ascii_case("__pycache__");
        let (meta, real) = if meta.file_type().is_symlink() {
            match std::fs::canonicalize(path) {
                // Inside the project: what it leads to counts, as itself.
                Ok(target) if target.starts_with(&self.real_project) => (
                    std::fs::metadata(&target).map_err(|_| unreadable())?,
                    target,
                ),
                // Out of the project or nowhere: a folder or an importable
                // name could be imported through; anything else (a link to
                // a data file) is the hook's and Landlock's to refuse.
                _ => {
                    let folder = std::fs::metadata(path).is_ok_and(|meta| meta.is_dir());
                    if folder || importable {
                        return Err(refusal(shown, HelperIssue::Link));
                    }
                    return Ok(());
                }
            }
        } else {
            (meta, path.to_path_buf())
        };
        if meta.is_dir() {
            if name.eq_ignore_ascii_case("__pycache__") {
                return Err(refusal(shown, HelperIssue::Bytecode));
            }
            if self.visited.insert(real.clone()) {
                self.folders.push((real, shown.to_string()));
            }
            return Ok(());
        }
        if PACKED.contains(&extension.as_str()) {
            return Err(refusal(shown, HelperIssue::Bytecode));
        }
        if !SOURCE.contains(&extension.as_str()) {
            return Ok(());
        }
        if !meta.is_file() {
            return Err(unreadable());
        }
        if meta.len() > MAX_HELPER_BYTES {
            return Err(refusal(shown, HelperIssue::TooLarge));
        }
        self.bytes = self.bytes.saturating_add(meta.len());
        if self.bytes > MAX_HELPERS_BYTES {
            return Err(refusal(NOTEBOOK_DIR, HelperIssue::TooLarge));
        }
        let digest = hash_file(&real).ok_or_else(unreadable)?;
        self.found.push((shown.to_string(), digest));
        Ok(())
    }
}

/// The SHA-256 of the file at `path`, read in pieces and never past
/// [`MAX_HELPER_BYTES`] (a file that grew past it is not hashed).
fn hash_file(path: &Path) -> Option<Vec<u8>> {
    let file = std::fs::File::open(path).ok()?;
    let mut limited = file.take(MAX_HELPER_BYTES + 1);
    let mut digest = Sha256::new();
    let mut buffer = vec![0_u8; 64 << 10];
    let mut total = 0_u64;
    loop {
        let read = limited.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        total += read as u64;
        digest.update(&buffer[..read]);
    }
    (total <= MAX_HELPER_BYTES).then(|| digest.finalize().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_notebook::cell::helpers_hash;

    type Helpers = Result<Vec<(String, Vec<u8>)>, WorkerProblem>;

    fn issue(result: Helpers) -> Option<(String, HelperIssue)> {
        match result {
            Err(WorkerProblem::HelperFiles { path, issue }) => Some((path, issue)),
            _ => None,
        }
    }

    /// Caner, 2026-11-28: every `.py` file under `notebook/`, at any depth,
    /// counts; another file does not; a changed or new helper changes the
    /// hash; the same files hash the same.
    #[test]
    fn every_python_file_under_the_notebook_counts() {
        let project = tempfile::tempdir().unwrap();
        let notebook = project.path().join("notebook");
        std::fs::create_dir_all(notebook.join("chapters/lib")).unwrap();
        std::fs::write(notebook.join("helpers.py"), "def f(): return 1\n").unwrap();
        std::fs::write(notebook.join("chapters/lib/deep.PY"), "x = 1\n").unwrap();
        std::fs::write(notebook.join("design.snxnbk"), "= Notes\n").unwrap();
        std::fs::write(project.path().join("top.py"), "outside notebook/\n").unwrap();
        let found: Vec<String> = notebook_helpers(project.path())
            .unwrap()
            .into_iter()
            .map(|(path, _)| path)
            .collect();
        assert_eq!(
            found,
            ["notebook/chapters/lib/deep.PY", "notebook/helpers.py"]
        );
        let before = helpers_hash(&notebook_helpers(project.path()).unwrap());
        std::fs::write(notebook.join("helpers.py"), "import os\n").unwrap();
        let edited = helpers_hash(&notebook_helpers(project.path()).unwrap());
        assert_ne!(before, edited, "an edited helper");
        std::fs::write(notebook.join("cell-output.py"), "y = 2\n").unwrap();
        let added = helpers_hash(&notebook_helpers(project.path()).unwrap());
        assert_ne!(edited, added, "a new helper");
        assert_eq!(
            helpers_hash(&notebook_helpers(project.path()).unwrap()),
            added
        );
    }

    /// Review of the 2026-11-28 rulings, M2: compiled or packed Python in
    /// the project's `notebook/` stops the run, named.
    #[test]
    fn bytecode_or_a_packed_import_stops_the_run() {
        for planted in [
            "__pycache__/helpers.cpython-312.pyc",
            "evil.pyc",
            "lib/old.PYO",
            "lib.zip",
            "pkg-1.0-py3-none-any.whl",
            "pkg.egg",
            "app.pyz",
        ] {
            let project = tempfile::tempdir().unwrap();
            let path = project.path().join("notebook").join(planted);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"\x00").unwrap();
            let got = issue(notebook_helpers(project.path())).map(|(_, issue)| issue);
            assert_eq!(got, Some(HelperIssue::Bytecode), "{planted}");
        }
    }

    /// M2 and m3: a link inside the project counts as what it leads to; a
    /// folder link or a source link out of the project, a dangling source
    /// link, and `notebook/` itself a link stop the run.
    #[cfg(unix)]
    #[test]
    fn links_count_as_their_target_or_stop_the_run() {
        use std::os::unix::fs::symlink;
        let project = tempfile::tempdir().unwrap();
        let notebook = project.path().join("notebook");
        std::fs::create_dir_all(notebook.join("lib")).unwrap();
        std::fs::write(project.path().join("shared.py"), "x = 1\n").unwrap();
        symlink(project.path().join("shared.py"), notebook.join("h.py")).unwrap();
        symlink(notebook.join("lib"), notebook.join("again")).unwrap();
        symlink(project.path(), notebook.join("up")).unwrap();
        let first = helpers_hash(&notebook_helpers(project.path()).unwrap());
        std::fs::write(project.path().join("shared.py"), "import os\n").unwrap();
        let second = helpers_hash(&notebook_helpers(project.path()).unwrap());
        assert_ne!(first, second, "the target's bytes count, through the link");
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("o.py"), "x = 2\n").unwrap();
        for (name, target) in [
            ("out.py", outside.path().join("o.py")),
            ("outdir", outside.path().to_path_buf()),
            ("gone.py", outside.path().join("missing.py")),
        ] {
            let link = notebook.join(name);
            symlink(&target, &link).unwrap();
            let got = issue(notebook_helpers(project.path()));
            assert_eq!(
                got,
                Some((format!("notebook/{name}"), HelperIssue::Link)),
                "{name}"
            );
            std::fs::remove_file(&link).unwrap();
        }
        // A link to a data file out of the project is not an import.
        symlink(outside.path().join("o.py"), notebook.join("data.csv")).unwrap();
        assert!(notebook_helpers(project.path()).is_ok());
        let linked = tempfile::tempdir().unwrap();
        symlink(&notebook, linked.path().join("notebook")).unwrap();
        assert_eq!(
            issue(notebook_helpers(linked.path())),
            Some(("notebook".to_string(), HelperIssue::Link))
        );
    }

    /// M3 and m2: a helper past its size, an unreadable folder: refused,
    /// never skipped.
    #[cfg(unix)]
    #[test]
    fn a_helper_too_large_or_a_folder_unreadable_stops_the_run() {
        use std::os::unix::fs::PermissionsExt as _;
        let project = tempfile::tempdir().unwrap();
        let notebook = project.path().join("notebook");
        std::fs::create_dir_all(&notebook).unwrap();
        let big = std::fs::File::create(notebook.join("big.py")).unwrap();
        big.set_len(MAX_HELPER_BYTES + 1).unwrap();
        assert_eq!(
            issue(notebook_helpers(project.path())),
            Some(("notebook/big.py".to_string(), HelperIssue::TooLarge))
        );
        std::fs::remove_file(notebook.join("big.py")).unwrap();
        // SAFETY: geteuid only reads the process's credentials.
        if unsafe { libc::geteuid() } == 0 {
            eprintln!("skipped the unreadable case: root reads every folder");
            return;
        }
        let locked = notebook.join("locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        let got = issue(notebook_helpers(project.path()));
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(
            got,
            Some(("notebook/locked".to_string(), HelperIssue::Unreadable))
        );
    }

    /// M3: past the entry cap the run stops, naming the folder; a deep tree
    /// is walked without one open folder per level.
    #[test]
    fn too_many_entries_stop_the_run_and_depth_is_no_problem() {
        let project = tempfile::tempdir().unwrap();
        let mut deep = project.path().join("notebook");
        for _ in 0..200 {
            deep.push("d");
        }
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("x.py"), "x = 1\n").unwrap();
        assert_eq!(notebook_helpers(project.path()).unwrap().len(), 1);
        let many = project.path().join("notebook/many");
        std::fs::create_dir_all(&many).unwrap();
        for n in 0..=MAX_HELPER_ENTRIES {
            std::fs::File::create(many.join(n.to_string())).unwrap();
        }
        let got = issue(notebook_helpers(project.path())).map(|(_, issue)| issue);
        assert_eq!(got, Some(HelperIssue::TooMany));
    }

    /// A notebook that is a file is named as one, not as a link.
    #[test]
    fn a_notebook_file_is_not_a_folder() {
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("notebook"), "x").unwrap();
        assert_eq!(
            issue(notebook_helpers(project.path())),
            Some(("notebook".to_string(), HelperIssue::NotAFolder))
        );
        assert!(is_packed_python("results.ZIP") && is_packed_python("__pycache__"));
        assert!(!is_packed_python("helpers.py") && !is_packed_python("scope.csv"));
    }
}
