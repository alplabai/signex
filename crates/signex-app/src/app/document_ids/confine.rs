//! A headless run does not read a file a project merely names when that file
//! sits outside the project's folder (a reference like `../outside.snxsch`
//! or an absolute path) or reaches outside through a link (#2172).
//!
//! A project file is data a person or an agent may not trust: reading the
//! head or the whole of a sheet it points at would let it aim the app at any
//! file the user can read. The GUI opens such a sheet only when a person asks;
//! a headless run never reads it for a query, and says why.

use std::path::Path;

use signex_commands::admission::ConfineReach;

use crate::app::Signex;
use crate::app::state::LoadedProject;

/// Why `path` may not be read for `project`, or `Ok`: it must resolve, links
/// followed, to a place inside the folder the project file sits in.
pub(super) fn inside_project(project: &LoadedProject, path: &Path) -> Result<(), String> {
    inside_folder(project.dir(), path)
}

/// [`inside_project`] for the project folder `dir`: a file or a folder.
pub(crate) fn inside_folder(dir: &Path, path: &Path) -> Result<(), String> {
    let folder = std::fs::canonicalize(dir)
        .map_err(|e| format!("the project folder cannot be read: {e}"))?;
    // A file that is not there yet cannot be read either, so it is no leak.
    let Ok(resolved) = std::fs::canonicalize(path) else {
        return Ok(());
    };
    if resolved.starts_with(&folder) {
        return Ok(());
    }
    Err(format!(
        "{} is outside the project folder (or a link out of it); a headless run does not read it",
        path.display()
    ))
}

/// [`inside_folder`] for bytes already read from `path` (a file the
/// notebook tab holds): a place that does not resolve now, gone or a link
/// that leads nowhere, is refused, since what was read came from somewhere
/// (#3080).
pub(crate) fn resolves_inside(dir: &Path, path: &Path) -> Result<(), String> {
    if std::fs::canonicalize(path).is_err() {
        return Err(format!(
            "{} is not in the project folder now; a headless run does not use what was read from it",
            path.display()
        ));
    }
    inside_folder(dir, path)
}

/// Why `path` may not be read: not a regular file (a FIFO or device would
/// hang the read) or larger than [`crate::headless::MAX_FILE_BYTES`]. A file
/// that is not there is no leak.
pub(crate) fn readable_file(path: &Path) -> Result<(), String> {
    let Ok(meta) = std::fs::metadata(path) else {
        return Ok(());
    };
    if !meta.is_file() {
        return Err(format!(
            "{} is not a regular file; a headless run does not read it",
            path.display()
        ));
    }
    if meta.len() > crate::headless::MAX_FILE_BYTES {
        return Err(format!(
            "{} is larger than {} bytes; a headless run does not read it",
            path.display(),
            crate::headless::MAX_FILE_BYTES
        ));
    }
    Ok(())
}

/// The rules of [`Signex::may_read_referenced`] for a file of the project in
/// folder `dir`, without saying anything: a job off the UI thread reports the
/// reason itself (a check: `check_erc`, `check_drc`, #2199, or
/// `check_requirements`, #2339).
pub(crate) fn confined_read(dir: &Path, path: &Path) -> Result<(), String> {
    inside_folder(dir, path).and_then(|()| readable_file(path))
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
        .filter(|(path, _)| inside_folder(dir, path).is_ok())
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
            Ok(()) => true,
            Err(reason) => {
                if said {
                    crate::diagnostics::log_warning(reason);
                }
                false
            }
        }
    }
}
