//! A headless run does not read a file a project merely names when that file
//! sits outside the project's folder (a reference like `../outside.snxsch`
//! or an absolute path) or reaches outside through a link (#2172).
//!
//! A project file is data a person or an agent may not trust: reading the
//! head or the whole of a sheet it points at would let it aim the app at any
//! file the user can read. The GUI opens such a sheet only when a person asks;
//! a headless run never reads it for a query, and says why.

use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use signex_commands::admission::ConfineReach;

use crate::app::Signex;
use crate::app::state::LoadedProject;

/// Why a place is not a file of the project that may be read, in the words a
/// confined run says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NotReadable {
    /// The project folder itself does not resolve; the system's words.
    NoFolder(String),
    /// What is there cannot be found out: the system refused to look.
    Unresolved(PathBuf),
    /// Nothing is there now, or a link that leads nowhere.
    NotThere(PathBuf),
    /// Outside the project folder, or a link out of it.
    Outside(PathBuf),
    /// Not a regular file: a FIFO or device would hang the read.
    NotAFile(PathBuf),
    /// `bytes` long, larger than [`crate::headless::MAX_FILE_BYTES`].
    TooLarge { path: PathBuf, bytes: u64 },
}

impl fmt::Display for NotReadable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoFolder(why) => write!(f, "the project folder cannot be read: {why}"),
            Self::NotThere(path) => write!(
                f,
                "{} is not in the project folder now; a headless run does not use what was read \
                 from it",
                path.display()
            ),
            Self::Unresolved(path) => write!(
                f,
                "{} could not be looked at; a headless run does not use what was read from it",
                path.display()
            ),
            Self::Outside(path) => write!(
                f,
                "{} is outside the project folder (or a link out of it); a headless run does not \
                 read it",
                path.display()
            ),
            Self::NotAFile(path) => write!(
                f,
                "{} is not a regular file; a headless run does not read it",
                path.display()
            ),
            Self::TooLarge { path, .. } => write!(
                f,
                "{} is larger than {} bytes; a headless run does not read it",
                path.display(),
                crate::headless::MAX_FILE_BYTES
            ),
        }
    }
}

impl std::error::Error for NotReadable {}

impl From<NotReadable> for String {
    fn from(why: NotReadable) -> Self {
        why.to_string()
    }
}

/// `checked` where a file that is not there, or cannot be reached, passes:
/// it cannot be read either, so it is no leak.
fn or_not_there(checked: Result<(), NotReadable>) -> Result<(), String> {
    match checked {
        Ok(()) | Err(NotReadable::NotThere(_) | NotReadable::Unresolved(_)) => Ok(()),
        Err(why) => Err(why.to_string()),
    }
}

/// [`resolves_inside`] for the folder `project` sits in.
fn inside_project(project: &LoadedProject, path: &Path) -> Result<(), NotReadable> {
    inside_folder(project.dir(), path)
}

/// The two places resolved, links followed, and compared.
fn inside_folder(dir: &Path, path: &Path) -> Result<(), NotReadable> {
    let folder = std::fs::canonicalize(dir)
        .map_err(|e| e.to_string())
        .map_err(NotReadable::NoFolder)?;
    let resolved = std::fs::canonicalize(path).map_err(|error| match error.kind() {
        // A file where one of the folders should be: nothing is below it.
        ErrorKind::NotFound | ErrorKind::NotADirectory => NotReadable::NotThere(path.to_path_buf()),
        _ => NotReadable::Unresolved(path.to_path_buf()),
    })?;
    if resolved.starts_with(&folder) {
        return Ok(());
    }
    Err(NotReadable::Outside(path.to_path_buf()))
}

/// Whether `path`, a file or a folder, resolves, links followed, to a place
/// inside the project folder `dir` now. For bytes already read from `path` (a
/// file the notebook tab holds) a place that is gone is refused too, since
/// what was read came from somewhere (#3080).
pub(crate) fn resolves_inside(dir: &Path, path: &Path) -> Result<(), NotReadable> {
    inside_folder(dir, path)
}

/// [`resolves_inside`] where a place that is not there passes.
pub(crate) fn inside_or_not_there(dir: &Path, path: &Path) -> Result<(), String> {
    or_not_there(resolves_inside(dir, path))
}

/// Why `path` may not be read: not a regular file (a FIFO or device would
/// hang the read) or larger than [`crate::headless::MAX_FILE_BYTES`]. A file
/// that is not there is no leak.
pub(crate) fn readable_file(path: &Path) -> Result<(), NotReadable> {
    let Ok(meta) = std::fs::metadata(path) else {
        return Ok(());
    };
    if !meta.is_file() {
        return Err(NotReadable::NotAFile(path.to_path_buf()));
    }
    if meta.len() > crate::headless::MAX_FILE_BYTES {
        return Err(NotReadable::TooLarge {
            path: path.to_path_buf(),
            bytes: meta.len(),
        });
    }
    Ok(())
}

/// Whether `path` is a file the project in folder `dir` may be read from
/// now, and which case it is when not. No content is read.
pub(crate) fn readable_in(dir: &Path, path: &Path) -> Result<(), NotReadable> {
    inside_folder(dir, path).and_then(|()| readable_file(path))
}

/// The rules of [`Signex::may_read_referenced`] for a file of the project in
/// folder `dir`, without saying anything: a job off the UI thread reports the
/// reason itself (a check: `check_erc`, `check_drc`, #2199, or
/// `check_requirements`, #2339).
pub(crate) fn confined_read(dir: &Path, path: &Path) -> Result<(), String> {
    or_not_there(readable_in(dir, path))
}

/// Blocking: the open sheets a run under `confine` may take as they are
/// held. A sheet the person opened through a link out of the project is
/// left out, so the guarded walk reads it from disk and refuses it, as a
/// held chapter out of the project is left out (#3080).
pub(crate) fn open_sheets_inside<'a>(
    open: &'a crate::app::project_sheets::OpenSheets,
    confine: Option<&Path>,
) -> std::borrow::Cow<'a, crate::app::project_sheets::OpenSheets> {
    let Some(dir) = confine else {
        return std::borrow::Cow::Borrowed(open);
    };
    let inside = open
        .iter()
        .filter(|(path, _)| inside_or_not_there(dir, path).is_ok())
        .map(|(path, sheet)| (path.clone(), sheet.clone()))
        .collect();
    std::borrow::Cow::Owned(inside)
}

impl Signex {
    /// Whether this call's reads stay inside its project folder, by the
    /// confine rule's reach for the call's subject (ADR-0006 N12): yes for a
    /// headless run or an agent on the app's agent channel, no for a person
    /// whose reach is the whole store (#2172, #3080).
    pub(crate) fn is_confined(&self) -> bool {
        // The one ambient read left here; SS-1 passes the subject in.
        let subject = if self.agent.serving {
            self.agent_subject()
        } else {
            self.window_subject()
        };
        match self.document_state.admission.confine().reach(&subject) {
            ConfineReach::WholeStore => false,
            ConfineReach::ProjectRoot => true,
            // Not asked here (the subject is the window's or an agent's);
            // none of these sites is a Service place, so the narrowest
            // answer.
            ConfineReach::ServiceRows => true,
        }
    }

    /// The folder a read or write for project folder `dir` must stay
    /// inside: `dir` when [`Self::is_confined`], `None` (no check) when not.
    pub(crate) fn read_confinement(&self, dir: &Path) -> Option<std::path::PathBuf> {
        self.is_confined().then(|| dir.to_path_buf())
    }

    /// [`Self::read_confinement`] for a run over `document`: its project
    /// folder `project_dir`, or the document's own folder when it is in no
    /// project (a loose sheet or board, #3886).
    pub(crate) fn document_read_confinement(
        &self,
        project_dir: Option<&Path>,
        document: &Path,
    ) -> Option<std::path::PathBuf> {
        project_dir
            .or_else(|| document.parent())
            .and_then(|dir| self.read_confinement(dir))
    }

    /// Whether a query may read `path`, a file `project` references. Always
    /// for a person in a GUI session; for a headless run or an agent on the
    /// app's agent channel (#1924) only inside the project folder. A refusal
    /// is named in Messages.
    pub(crate) fn may_read_referenced(&self, project: &LoadedProject, path: &Path) -> bool {
        self.may_read_referenced_said(project, path, true)
    }

    /// [`Self::may_read_referenced`]; a refusal is named in Messages only
    /// when `said` (a check, `check_erc` or `check_drc`, says nothing there,
    /// #2199).
    pub(crate) fn may_read_referenced_said(
        &self,
        project: &LoadedProject,
        path: &Path,
        said: bool,
    ) -> bool {
        if self.read_confinement(project.dir()).is_none() {
            return true;
        }
        match inside_project(project, path).and_then(|()| readable_file(path)) {
            // As in `or_not_there`: the read gives the system's own reason.
            Ok(()) | Err(NotReadable::NotThere(_) | NotReadable::Unresolved(_)) => true,
            Err(reason) => {
                if said {
                    crate::diagnostics::log_warning(reason.to_string());
                }
                false
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::super::tests::app_with_project;
    use super::*;

    fn set_mode(folder: &Path, mode: u32) {
        let rights = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(folder, rights).expect("the rights of the folder");
    }

    /// The system refuses to show the file, which says nothing about where it
    /// is: the read goes on and gives the system's own reason.
    #[test]
    fn a_file_in_a_locked_folder_is_not_called_outside_or_gone() {
        let dir = tempfile::tempdir().expect("a folder");
        let locked = dir.path().join("locked");
        let file = locked.join("in.snxpcb");
        std::fs::create_dir(&locked).expect("a folder in it");
        std::fs::write(&file, "x").expect("a file in it");
        let mut app = app_with_project(dir.path());
        app.agent.serving = true;

        set_mode(&locked, 0o000);
        let is_closed = std::fs::metadata(&file).is_err();
        let may_read = app.may_read_referenced(&app.document_state.projects[0], &file);
        let held = resolves_inside(dir.path(), &file);
        set_mode(&locked, 0o700);

        // The user of the test may look into every folder.
        if !is_closed {
            return;
        }
        assert!(may_read);
        let told = held.expect_err("not resolved").to_string();
        assert!(told.contains("could not be looked at"), "{told}");
        assert!(!told.contains("is not in the project folder"), "{told}");
    }
}
