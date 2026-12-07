//! The pages a project declares: `ProjectData.sheets[].filename` and
//! `schematic_root`, confined to the project folder (#3638).
//!
//! The same lexical rule as a child-sheet reference ([`resolve_child_reference`]),
//! applied to the project folder, plus a refusal of any absolute entry: a page
//! is named relative to the project, so an absolute one is never a page of it.
//! No IO: the caller reads the path this returns, or says why it did not.

use std::fmt;
use std::path::{Component, Path, PathBuf};

use signex_types::lexical_path::lexically_normalize;

use super::{ChildReferenceRefusal, resolve_child_reference};

/// Why a declared page entry names no file of the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeclaredPageRefusalKind {
    /// Blank after trimming.
    Blank,
    /// An absolute path (a leading `/` or `\`, or a drive such as `C:`).
    Absolute,
    /// Normalizes to a path outside the project folder (`..` upward).
    Escapes,
}

/// A declared page the project folder does not hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredPageRefusal {
    /// The entry as written in the project file, trimmed.
    pub entry: String,
    /// The project folder it was resolved against.
    pub project: PathBuf,
    pub kind: DeclaredPageRefusalKind,
}

impl fmt::Display for DeclaredPageRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let project = self.project.display();
        match self.kind {
            DeclaredPageRefusalKind::Blank => {
                write!(f, "a blank page entry in the project in {project}")
            }
            DeclaredPageRefusalKind::Absolute => write!(
                f,
                "page '{}' of the project in {project} is an absolute path; \
                 a page must lie inside the project folder",
                self.entry
            ),
            DeclaredPageRefusalKind::Escapes => write!(
                f,
                "page '{}' of the project in {project} leaves the project folder; \
                 a page must lie inside it",
                self.entry
            ),
        }
    }
}

/// Resolve a declared page (or `schematic_root`) `entry` against
/// `project_dir`: the file it names, lexically normalized, or the reason it
/// names none. Nothing is read, so the page may not exist yet.
///
/// Entries such as `sub/x.snxsch` and `sub/../x.snxsch` resolve; `../x.snxsch`
/// and any absolute entry (`/x.snxsch`, `\x`, `C:\x`) are refused. An empty
/// `project_dir` (a project file with no folder part) is the working folder:
/// a relative entry that does not climb resolves to itself.
pub fn resolve_declared_page(
    project_dir: &Path,
    entry: &str,
) -> Result<PathBuf, DeclaredPageRefusal> {
    let trimmed = entry.trim();
    let refuse = |kind| DeclaredPageRefusal {
        entry: trimmed.to_string(),
        project: project_dir.to_path_buf(),
        kind,
    };
    if is_absolute_entry(trimmed) {
        return Err(refuse(DeclaredPageRefusalKind::Absolute));
    }
    if project_dir.as_os_str().is_empty() {
        // A project file with no folder part sits in the working folder, so a
        // page is confined by having nothing to climb out through.
        let page = lexically_normalize(Path::new(trimmed));
        let climbs = matches!(page.components().next(), Some(Component::ParentDir));
        return match (trimmed.is_empty(), climbs || page.as_os_str().is_empty()) {
            (true, _) => Err(refuse(DeclaredPageRefusalKind::Blank)),
            (_, true) => Err(refuse(DeclaredPageRefusalKind::Escapes)),
            _ => Ok(page),
        };
    }
    resolve_child_reference(project_dir, trimmed).map_err(|refusal| match refusal {
        ChildReferenceRefusal::Empty => refuse(DeclaredPageRefusalKind::Blank),
        ChildReferenceRefusal::Escapes { .. } => refuse(DeclaredPageRefusalKind::Escapes),
    })
}

/// Absolute on any host: a file entry must mean the same thing wherever the
/// project is opened, so a Windows drive or a leading backslash counts on Unix.
fn is_absolute_entry(entry: &str) -> bool {
    let bytes = entry.as_bytes();
    Path::new(entry).is_absolute()
        || entry.starts_with('/')
        || entry.starts_with('\\')
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
}
