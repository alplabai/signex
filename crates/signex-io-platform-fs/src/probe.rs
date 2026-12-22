//! What is at a place below a held root, links followed: the read-only
//! query an adapter answers placement checks with before it writes (the
//! `ArtifactSink` probe, IO grant series S3). It opens nothing and changes
//! nothing; containment is decided as [`Root::write`] decides it.

use std::path::{Component, Path, PathBuf};

use crate::ConfineError;
use crate::imp;
use crate::root::{Root, is_link, require_plain_names};

/// What a place holds, its links followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceKind {
    Nothing,
    File,
    Folder,
    /// A device, a pipe, a socket.
    Other,
}

/// A place below a root: where it really lies and what is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probed {
    /// The place below the root, links followed; a missing tail as given.
    pub below: PathBuf,
    pub kind: PlaceKind,
    /// A link sits at the place's own name; `kind` is what it leads to.
    pub link: bool,
}

impl Root {
    /// Where `path` really lies below the root, links followed, and what is
    /// there. The deepest part that resolves decides containment, as a write
    /// decides it; the names below it that are missing are kept as given.
    ///
    /// # Errors
    ///
    /// The bound root no longer at its path, a place outside the root (a
    /// link out of it or a dangling link included), a parent name in the
    /// missing tail (`UnsupportedName`), or the platform's IO error.
    pub fn probe(&self, path: &Path) -> Result<Probed, ConfineError> {
        require_plain_names(path)?;
        imp::root_in_place(self)?;
        let (resolved, part) = self.deepest_inside(path)?;
        let tail = path
            .strip_prefix(part)
            .map_err(|_| ConfineError::UnsupportedName)?;
        let (kind, link) = if tail.as_os_str().is_empty() {
            (kind_of(&resolved)?, is_link(path))
        } else {
            (PlaceKind::Nothing, false)
        };
        let mut real = resolved;
        for name in tail.components() {
            let Component::Normal(name) = name else {
                return Err(ConfineError::UnsupportedName);
            };
            real.push(name);
        }
        let below = real
            .strip_prefix(&self.path)
            .map_err(|_| ConfineError::Outside)?
            .to_path_buf();
        Ok(Probed { below, kind, link })
    }
}

/// What the resolved place `at` is.
fn kind_of(at: &Path) -> Result<PlaceKind, ConfineError> {
    let meta = std::fs::metadata(at).map_err(ConfineError::from_io)?;
    Ok(if meta.is_file() {
        PlaceKind::File
    } else if meta.is_dir() {
        PlaceKind::Folder
    } else {
        PlaceKind::Other
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{PlaceKind, Probed};
    #[cfg(unix)]
    use crate::ConfineError;
    use crate::Root;

    fn probed(below: &str, kind: PlaceKind) -> Probed {
        Probed {
            below: Path::new(below).to_path_buf(),
            kind,
            link: false,
        }
    }

    #[test]
    fn a_probe_names_the_place_below_the_root_and_what_is_there() {
        let dir = tempfile::tempdir().expect("a temp folder");
        std::fs::create_dir(dir.path().join("out")).expect("a folder");
        std::fs::write(dir.path().join("out/a.gbr"), b"x").expect("a file");
        let root = Root::open(dir.path()).expect("the root opens");

        let at = |rest: &str| root.probe(&dir.path().join(rest)).expect("probed");
        assert_eq!(at("out"), probed("out", PlaceKind::Folder));
        assert_eq!(at("out/a.gbr"), probed("out/a.gbr", PlaceKind::File));
        assert_eq!(
            at("out/new/b.gbr"),
            probed("out/new/b.gbr", PlaceKind::Nothing)
        );
        assert_eq!(
            root.probe(dir.path()).expect("probed"),
            probed("", PlaceKind::Folder)
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_probe_follows_a_link_inside_and_refuses_one_out() {
        let dir = tempfile::tempdir().expect("a temp folder");
        let other = tempfile::tempdir().expect("a temp folder");
        std::fs::create_dir(dir.path().join(".git")).expect("a folder");
        std::os::unix::fs::symlink(dir.path().join(".git"), dir.path().join("out"))
            .expect("a link");
        std::os::unix::fs::symlink(other.path(), dir.path().join("away")).expect("a link");
        let root = Root::open(dir.path()).expect("the root opens");

        let inside = root.probe(&dir.path().join("out/HEAD")).expect("probed");
        assert_eq!(inside, probed(".git/HEAD", PlaceKind::Nothing));
        let at_name = root.probe(&dir.path().join("out")).expect("probed");
        assert_eq!(
            at_name,
            Probed {
                link: true,
                ..probed(".git", PlaceKind::Folder)
            },
            "a link at the name is said, and what it leads to"
        );
        let away = root.probe(&dir.path().join("away/a.gbr"));
        assert!(matches!(away, Err(ConfineError::Outside)), "{away:?}");
    }
}
