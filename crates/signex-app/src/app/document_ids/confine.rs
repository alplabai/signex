//! A headless run does not read a file a project merely names when that file
//! sits outside the project's folder (a reference like `../outside.snxsch`
//! or an absolute path) or reaches outside through a link (#2172), unless
//! the run allowed that file's folder with `--allow-path`.
//!
//! A project file is data a person or an agent may not trust: reading the
//! head or the whole of a sheet it points at would let it aim the app at any
//! file the user can read. The GUI opens such a sheet only when a person asks;
//! a headless run never reads it for a query, and says why.
//!
//! Which subject is confined is the core's confine rule
//! (`signex_commands::admission::ConfineRule`, ADR-0006 N12); this file is
//! the one place that turns its reach into folders.

use std::path::{Path, PathBuf};

use signex_commands::admission::ConfineReach;

use crate::app::Signex;
use crate::app::state::LoadedProject;

/// The folders a confined read or write stays inside: the project folder
/// first, then the run's `--allow-path` folders. With none, nothing is inside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConfineRoots(Vec<PathBuf>);

impl ConfineRoots {
    /// The one folder `dir` (a project's, or a library's).
    pub(crate) fn folder(dir: &Path) -> Self {
        Self(vec![dir.to_path_buf()])
    }

    /// The project folder `dir` plus `allowed`.
    pub(crate) fn project(dir: &Path, allowed: &[PathBuf]) -> Self {
        Self(
            std::iter::once(dir)
                .chain(allowed.iter().map(PathBuf::as_path))
                .map(Path::to_path_buf)
                .collect(),
        )
    }

    /// No project: the run's own folder, if any, plus `allowed` (a document
    /// no open project holds).
    pub(crate) fn only(run_folder: Option<&PathBuf>, allowed: &[PathBuf]) -> Self {
        Self(run_folder.into_iter().chain(allowed).cloned().collect())
    }

    /// No folder: the reach of the core's own service (ADR-0008 D7) at these
    /// sites, none of which is a Service place (see `ConfineReach::ServiceRows`).
    fn nothing() -> Self {
        Self(Vec::new())
    }

    pub(crate) fn roots(&self) -> &[PathBuf] {
        &self.0
    }

    /// The folder of these, links followed, that `path` resolves inside
    /// ([`resolves_inside`]), if any.
    pub(crate) fn root_holding(&self, path: &Path) -> Option<PathBuf> {
        self.0.iter().find_map(|dir| {
            resolves_inside(&Self::folder(dir), path)
                .ok()
                .and_then(|()| std::fs::canonicalize(dir).ok())
        })
    }

    /// The first of these folders `check` accepts, or the first refusal.
    /// With no folder, `nothing` says why.
    pub(crate) fn first_inside<T, E>(
        &self,
        check: impl Fn(&Path) -> Result<T, E>,
        nothing: impl FnOnce() -> E,
    ) -> Result<T, E> {
        let mut refusal = None;
        for root in &self.0 {
            match check(root) {
                Ok(found) => return Ok(found),
                Err(why) => {
                    refusal.get_or_insert(why);
                }
            }
        }
        Err(refusal.unwrap_or_else(nothing))
    }
}

/// [`inside_folder`] for every folder of `roots`: inside one of them.
pub(crate) fn inside_roots(roots: &ConfineRoots, path: &Path) -> Result<(), String> {
    roots.first_inside(|dir| inside_folder(dir, path), || outside(path))
}

/// [`inside_folder`] for the project folder `dir`: a file or a folder.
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
    Err(outside(path))
}

fn outside(path: &Path) -> String {
    format!(
        "{} is outside the project folder (or a link out of it); a headless run does not read it",
        path.display()
    )
}

/// [`inside_roots`] for bytes already read from `path` (a file the
/// notebook tab holds): a place that does not resolve now, gone or a link
/// that leads nowhere, is refused, since what was read came from somewhere
/// (#3080).
pub(crate) fn resolves_inside(roots: &ConfineRoots, path: &Path) -> Result<(), String> {
    if std::fs::canonicalize(path).is_err() {
        return Err(format!(
            "{} is not in the project folder now; a headless run does not use what was read from it",
            path.display()
        ));
    }
    inside_roots(roots, path)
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

/// The rules of [`Signex::may_read_referenced`] for a file of a project
/// confined to `roots`, without saying anything: a job off the UI thread
/// reports the reason itself (a check: `check_erc`, `check_drc`, #2199, or
/// `check_requirements`, #2339).
pub(crate) fn confined_read(roots: &ConfineRoots, path: &Path) -> Result<(), String> {
    inside_roots(roots, path).and_then(|()| readable_file(path))
}

/// Blocking: the open sheets a run under `confine` may take as they are
/// held. A sheet the person opened through a link out of the project is
/// left out, so the guarded walk reads it from disk and refuses it, as a
/// held chapter out of the project is left out (#3080).
pub(crate) fn open_sheets_inside<'a>(
    open: &'a crate::app::project_sheets::OpenSheets,
    confine: Option<&ConfineRoots>,
) -> std::borrow::Cow<'a, crate::app::project_sheets::OpenSheets> {
    let Some(roots) = confine else {
        return std::borrow::Cow::Borrowed(open);
    };
    let inside = open
        .iter()
        .filter(|(path, _)| inside_roots(roots, path).is_ok())
        .map(|(path, sheet)| (path.clone(), sheet.clone()))
        .collect();
    std::borrow::Cow::Owned(inside)
}

/// What a confinement is for: a project's read, a write its caller named
/// for a project document, or a document no open project holds.
#[derive(Clone, Copy)]
enum Call<'a> {
    Read(&'a Path),
    NamedWrite(&'a Path),
    Loose,
}

impl Signex {
    /// The folders a read (or a write the caller did not name) for project
    /// folder `dir` must stay
    /// inside, by the confine rule's reach for this call's subject: `dir`
    /// plus the rule's allow roots (`--allow-path`) for a headless run or an
    /// agent on the app's agent channel, never the run's own folder (#2172);
    /// `None` (no check) for a person whose reach is the whole store (#3080).
    pub(crate) fn read_confinement(&self, dir: &Path) -> Option<ConfineRoots> {
        self.confinement(Call::Read(dir))
    }

    /// The folders a write the caller named (an export target) for project
    /// folder `dir` must stay inside: `dir`, the run's own folder and the
    /// allow roots, the set `signex-cli` checks a path operand against. Only
    /// a read taken from file content stays out of the run folder (#2172).
    pub(crate) fn named_write_confinement(&self, dir: &Path) -> Option<ConfineRoots> {
        self.confinement(Call::NamedWrite(dir))
    }

    /// [`Self::read_confinement`] for a document no open project holds (a
    /// loose board): the rule's run folder plus its allow roots. A desktop
    /// agent's rule has neither, so it reaches nothing there.
    pub(crate) fn loose_confinement(&self) -> Option<ConfineRoots> {
        self.confinement(Call::Loose)
    }

    fn confinement(&self, call: Call<'_>) -> Option<ConfineRoots> {
        // The one ambient read left here; SS-1 passes the subject in.
        let subject = if self.agent.serving {
            self.agent_subject()
        } else {
            self.window_subject()
        };
        let rule = self.document_state.admission.confine();
        match rule.reach(&subject) {
            ConfineReach::WholeStore => None,
            ConfineReach::ProjectRoots(roots) => Some(match call {
                Call::Read(dir) => ConfineRoots::project(dir, roots),
                Call::NamedWrite(dir) => {
                    ConfineRoots::project(dir, ConfineRoots::only(rule.run_folder(), roots).roots())
                }
                Call::Loose => ConfineRoots::only(rule.run_folder(), roots),
            }),
            ConfineReach::ServiceRows => Some(ConfineRoots::nothing()),
        }
    }

    /// Whether a query may read `path`, a file `project` references. Always
    /// for a person in a GUI session; for a headless run or an agent on the
    /// app's agent channel (#1924) only inside the project folder or a
    /// folder the run allowed. A refusal is named in Messages.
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
        let Some(roots) = self.read_confinement(project.dir()) else {
            return true;
        };
        match confined_read(&roots, path) {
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
