//! The worker's AppContainer on Windows as data (#3215): its name and the
//! folders it is granted, built here so every platform's tests pin it, and
//! applied by `appcontainer.rs`. The grants match the Linux Landlock rules:
//! read the project, the read-only roots (the runtime among them) and the
//! app's empty start folder; write only the two cell folders. Network and
//! every other file are the container's default: none (no capability).
//! Why each choice: `docs/NOTEBOOK_CELLS.md`, "Security boundary".

use std::path::{Component, Path, PathBuf, Prefix};
use std::time::SystemTime;

use sha2::{Digest as _, Sha256};
use signex_notebook::cell::{CELL_WRITE_FOLDERS, WorkerProblem};

/// What a grant lets the container do under its folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Access {
    /// Read and run files, list folders.
    Read,
    /// Read, and make, change and delete files and folders.
    Write,
}

/// One folder the container is granted, with everything under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Grant {
    pub(crate) path: PathBuf,
    pub(crate) access: Access,
}

/// The container a project's cells run in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ContainerPolicy {
    /// One name per project folder, so one project's cells never reach
    /// another's folders through grants left from its runs.
    pub(crate) name: String,
    pub(crate) grants: Vec<Grant>,
}

/// The prefix of every cell container's name.
const NAME_PREFIX: &str = "Signex.Cells.";

/// The container of the project at `project` (resolved) made at `created`:
/// a moved project, or a new one at an old one's path, gets another name.
pub(crate) fn container_name(project: &Path, created: Option<SystemTime>) -> String {
    let nanos = created
        .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_nanos());
    let mut hash = Sha256::new();
    hash.update(project.as_os_str().as_encoded_bytes());
    hash.update([0]);
    hash.update(nanos.to_le_bytes());
    let digest = hash.finalize();
    let mut name = String::from(NAME_PREFIX);
    for byte in &digest[..16] {
        name.push_str(&format!("{byte:02x}"));
    }
    name
}

/// The container policy of a run: `project` and `read_only` resolved,
/// `start` the app's empty start folder. An error names a folder that
/// cannot be granted: relative, with `.` or `..`, a device path, or a
/// whole drive or share.
pub(crate) fn container_policy(
    project: &Path,
    read_only: &[PathBuf],
    start: &Path,
    created: Option<SystemTime>,
) -> Result<ContainerPolicy, WorkerProblem> {
    let mut grants: Vec<Grant> = Vec::new();
    let mut add = |path: PathBuf, access: Access| -> Result<(), WorkerProblem> {
        grantable(&path)?;
        let grant = Grant { path, access };
        if !grants.contains(&grant) {
            grants.push(grant);
        }
        Ok(())
    };
    add(project.to_path_buf(), Access::Read)?;
    for root in read_only {
        add(root.clone(), Access::Read)?;
    }
    add(start.to_path_buf(), Access::Read)?;
    for folder in CELL_WRITE_FOLDERS {
        // Part by part: a `/` is not a separator in a Windows verbatim path.
        let path = folder
            .split('/')
            .fold(project.to_path_buf(), |p, part| p.join(part));
        add(path, Access::Write)?;
    }
    Ok(ContainerPolicy {
        name: container_name(project, created),
        grants,
    })
}

/// Refuse a folder that is not already resolved (links, case, `\\?\`
/// form): a grant on another spelling of the same folder would make
/// another container name and another set of grants on it.
pub(crate) fn resolved_as_given(path: &Path) -> Result<(), WorkerProblem> {
    let refused = |why: String| WorkerProblem::NotConfined {
        why: format!("{} is not a resolved folder: {why}", path.display()),
    };
    let real = std::fs::canonicalize(path).map_err(|error| refused(error.to_string()))?;
    if real != path {
        return Err(refused(format!("it resolves to {}", real.display())));
    }
    Ok(())
}

/// Whether `path` may carry a grant: absolute, no `.` or `..`, on a drive
/// or a share (never a device, a pipe or a volume by its `GLOBALROOT`
/// name), and below its root (a grant on a root would rewrite every access
/// list on it).
fn grantable(path: &Path) -> Result<(), WorkerProblem> {
    let mut named = 0usize;
    let mut fine = path.is_absolute();
    for component in path.components() {
        match component {
            Component::Normal(_) => named += 1,
            Component::CurDir | Component::ParentDir => fine = false,
            Component::Prefix(prefix) => {
                if !matches!(
                    prefix.kind(),
                    Prefix::Disk(_)
                        | Prefix::VerbatimDisk(_)
                        | Prefix::UNC(..)
                        | Prefix::VerbatimUNC(..)
                ) {
                    fine = false;
                }
            }
            Component::RootDir => {}
        }
    }
    if fine && named > 0 {
        return Ok(());
    }
    Err(WorkerProblem::NotConfined {
        why: format!(
            "{} cannot be granted to the cell's container",
            path.display()
        ),
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn at(seconds: u64) -> Option<SystemTime> {
        Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
    }

    /// `path` (`/a/b`) as an absolute path of the platform the test runs
    /// on (`C:/a/b` on Windows).
    fn abs(path: &str) -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(format!("C:{path}"))
        } else {
            PathBuf::from(path)
        }
    }

    fn policy() -> ContainerPolicy {
        container_policy(
            &abs("/home/p/board"),
            &[abs("/data/runtime"), abs("/data/lib")],
            &abs("/data/cell-cache/start"),
            at(7),
        )
        .unwrap()
    }

    fn with(grants: &[Grant], access: Access) -> Vec<PathBuf> {
        grants
            .iter()
            .filter(|grant| grant.access == access)
            .map(|grant| grant.path.clone())
            .collect()
    }

    /// #3215: the container writes only the two cell folders, inside the
    /// project, and reads the project, the read-only roots and the start
    /// folder; nothing else is granted.
    #[test]
    fn the_container_writes_only_the_cell_folders_and_reads_the_rest() {
        let grants = policy().grants;
        let writes = with(&grants, Access::Write);
        assert_eq!(
            writes,
            [
                abs("/home/p/board/notebook/cell-output"),
                abs("/home/p/board/.signex/cells"),
            ]
        );
        assert_eq!(
            with(&grants, Access::Read),
            [
                abs("/home/p/board"),
                abs("/data/runtime"),
                abs("/data/lib"),
                abs("/data/cell-cache/start"),
            ]
        );
        let project = abs("/home/p/board");
        assert!(
            writes
                .iter()
                .all(|path| path.starts_with(&project) && *path != project)
        );
    }

    /// A root given twice is granted once.
    #[test]
    fn a_folder_is_granted_once() {
        let policy = container_policy(
            &abs("/home/p/board"),
            &[abs("/home/p/board"), abs("/data/rt")],
            &abs("/data/rt"),
            at(7),
        )
        .unwrap();
        assert_eq!(policy.grants.len(), 4, "{:?}", policy.grants);
    }

    /// A relative folder, `..`, or a whole root is never granted.
    #[test]
    fn a_relative_dotted_or_root_folder_is_refused() {
        let bad = [
            PathBuf::from("relative/lib"),
            PathBuf::from("./lib"),
            abs("/data/../etc"),
            abs("/"),
        ];
        for root in bad {
            let result = container_policy(
                &abs("/home/p/board"),
                std::slice::from_ref(&root),
                &abs("/data/start"),
                at(7),
            );
            assert!(
                matches!(result, Err(WorkerProblem::NotConfined { .. })),
                "{}: {result:?}",
                root.display()
            );
        }
        let project = container_policy(&abs("/"), &[], &abs("/s/t"), at(7));
        assert!(matches!(project, Err(WorkerProblem::NotConfined { .. })));
    }

    /// Review of #3215, nit 6: only a folder on a drive or a share is
    /// granted; a device, a pipe, a `GLOBALROOT` volume name or a bare
    /// drive or share root never is.
    #[cfg(windows)]
    #[test]
    fn only_a_folder_on_a_drive_or_share_is_granted() {
        for good in [
            r"C:\p\lib",
            r"\\?\C:\p\lib",
            r"\\srv\share\lib",
            r"\\?\UNC\srv\share\lib",
        ] {
            assert!(grantable(Path::new(good)).is_ok(), "{good}");
        }
        for bad in [
            r"\\.\pipe\x",
            r"C:\",
            r"\\?\C:\",
            r"\\srv\sh",
            r"\\?\UNC\srv\sh",
            r"C:rel",
            r"\\?\GLOBALROOT\Device\HarddiskVolume1",
            r"\\?\GLOBALROOT\Device\HarddiskVolume1\Users",
            r"\\?\Volume{0b1c2d3e-0000-0000-0000-000000000000}\p",
        ] {
            assert!(
                matches!(
                    grantable(Path::new(bad)),
                    Err(WorkerProblem::NotConfined { .. })
                ),
                "{bad}"
            );
        }
    }

    /// Review of #3215, nit 11: a project given by another spelling than
    /// its resolved one (a link to it, or a folder that is not there) is
    /// refused, so one folder never gets two containers' grants.
    #[test]
    fn only_a_resolved_folder_is_granted() {
        let dir = tempfile::tempdir().unwrap();
        let real = std::fs::canonicalize(dir.path()).unwrap();
        assert!(resolved_as_given(&real).is_ok());
        let missing = real.join("gone");
        assert!(matches!(
            resolved_as_given(&missing),
            Err(WorkerProblem::NotConfined { .. })
        ));
        // Spelled as text: on Windows `real` is a `\\?\` path, and
        // `PathBuf::join` folds `.` and `..` on those, giving `real` back.
        let sep = std::path::MAIN_SEPARATOR_STR;
        let mut dotted = real.clone().into_os_string();
        for part in [sep, ".", sep, "..", sep] {
            dotted.push(part);
        }
        dotted.push(real.file_name().unwrap());
        assert!(resolved_as_given(std::path::Path::new(&dotted)).is_err());
        #[cfg(unix)]
        {
            let link = real.join("link");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            assert!(matches!(
                resolved_as_given(&link),
                Err(WorkerProblem::NotConfined { .. })
            ));
        }
    }

    /// One container per project folder: the same folder made at the same
    /// time keeps its name; another folder, or a new folder at the old
    /// path, gets another. Windows takes names of at most 64 characters.
    #[test]
    fn each_project_folder_has_its_own_container() {
        let board = abs("/home/p/board");
        let name = container_name(&board, at(7));
        assert_eq!(name, container_name(&board, at(7)));
        assert_ne!(name, container_name(&abs("/home/p/board2"), at(7)));
        assert_ne!(name, container_name(&board, at(8)));
        assert!(name.starts_with(NAME_PREFIX) && name.len() <= 64, "{name}");
        assert!(
            name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.'),
            "{name}"
        );
    }
}
