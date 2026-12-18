//! The open library a `library` operand names (#2944, #4048): its id, or the
//! path of its `.snxlib` file or folder. A relative path is read against the
//! base the request gives, and only within the run's scope. Rules:
//! `docs/CLI.md`, "Library rows"; on the agent channel `docs/AGENT_SOCKET.md`,
//! "Library scope".

use std::path::{Path, PathBuf};

use uuid::Uuid;

use super::{CommandArgs, OperandValue};
use crate::app::Signex;
use crate::app::document_ids::DocumentTarget;
use crate::app::project_sheets::lexically_normalize;
use crate::app::state::LoadedProject;
use crate::app::state::project_case::fold_of;
use crate::app::state::scope::path_key_with;
use crate::library::state::OpenLibrary;

/// What a relative library path is read against.
enum Base<'a> {
    /// A project's folder.
    Project(&'a LoadedProject),
    /// A loose sheet's own folder.
    Folder(PathBuf),
    /// Nothing: a relative path names no library.
    Nowhere,
}

impl<'a> Base<'a> {
    fn project(&self) -> Option<&'a LoadedProject> {
        match self {
            Self::Project(project) => Some(project),
            Self::Folder(_) | Self::Nowhere => None,
        }
    }

    fn folder(&self) -> PathBuf {
        match self {
            Self::Project(project) => project.dir().to_path_buf(),
            Self::Folder(folder) => folder.clone(),
            Self::Nowhere => PathBuf::new(),
        }
    }
}

impl Signex {
    /// The open library `named` names for the request `args`. Paths are
    /// compared spelled out (`..` folded) under the project's case rule; no
    /// file is looked at.
    pub(crate) fn open_library_named(
        &self,
        named: &str,
        args: &CommandArgs,
    ) -> Result<&OpenLibrary, String> {
        let document = match args.operand("document") {
            Some(OperandValue::Document(target)) => Some(target),
            _ => None,
        };
        open_library_named(self, named, document, Some(args))
    }

    /// [`Self::open_library_named`] for a runner that resolves a row write's
    /// library before the command runs: a row command takes no `document`.
    pub(crate) fn open_library_for_runner(&self, named: &str) -> Result<&OpenLibrary, String> {
        open_library_named(self, named, None, None)
    }

    /// What a relative library path is read against (#4048): the project
    /// `document` names, or the folder of a loose sheet it names; without
    /// `document`, the edited sheet's project (a loose sheet's folder), else,
    /// with no sheet edited, the only open project.
    fn library_base(&self, document: Option<&DocumentTarget>) -> Base<'_> {
        let docs = &self.document_state;
        if let Some(target) = document {
            if let Ok(project) = self.project_named(target) {
                return Base::Project(project);
            }
            return self
                .resolve_document_target(target)
                .ok()
                .and_then(|entry| entry.path)
                .and_then(|path| path.parent().map(Path::to_path_buf))
                .map_or(Base::Nowhere, Base::Folder);
        }
        match (docs.edit_path(), docs.projects.as_slice()) {
            (Some(path), _) => match docs.document_project(path) {
                Some(project) => Base::Project(project),
                None => path
                    .parent()
                    .map_or(Base::Nowhere, |folder| Base::Folder(folder.to_path_buf())),
            },
            (None, [only]) => Base::Project(only),
            (None, _) => Base::Nowhere,
        }
    }

    /// Whether the run may read against `base`. On the agent channel only the
    /// request's scoping project ([`Self::library_scope_project`], #3571); in
    /// a headless run only the project it was started on
    /// (`agent.run_project`), or a loose sheet's folder; in the window every
    /// open project.
    fn library_base_in_scope(&self, base: &Base<'_>, args: Option<&CommandArgs>) -> bool {
        let project = base.project();
        if self.agent.serving {
            let scope = args
                .and_then(|args| self.library_scope_project(args))
                .map(|project| project.id);
            return scope.is_some() && project.map(|p| p.id) == scope;
        }
        match (&self.agent.run_project, project) {
            (Some(run), Some(project)) => {
                lexically_normalize(run) == lexically_normalize(&project.path)
            }
            _ => true,
        }
    }
}

/// The plain refusal: it tells nothing of a project outside the run's scope.
fn not_open(named: &str) -> String {
    format!("library `{named}` is not open")
}

fn open_library_named<'app>(
    app: &'app Signex,
    named: &str,
    document: Option<&DocumentTarget>,
    args: Option<&CommandArgs>,
) -> Result<&'app OpenLibrary, String> {
    let named = named.trim();
    let id = Uuid::parse_str(named).ok();
    let base = app.library_base(document);
    // Outside the run's scope nothing is resolved, and nothing told (#4048).
    if !app.library_base_in_scope(&base, args) {
        return Err(not_open(named));
    }
    let project = base.project();
    let fold = fold_of(project);
    let key = |path: &Path| path_key_with(&lexically_normalize(path), fold);
    let wanted = key(&base.folder().join(named));
    let same = |path: &Path| key(path) == wanted;
    let found = app.library.open_libraries.iter().find(|lib| {
        Some(lib.library_id) == id || same(&lib.root) || lib.root.parent().is_some_and(same)
    });
    found.ok_or_else(|| not_open_reason(named, id.is_some(), project, &same))
}

/// Why no open library is `named`, by what the name was read against
/// (#4048): an id, a path with no project, or a path the project declares
/// or does not. `same` is whether a path is the one `named` spells. Only
/// called for a base in the run's scope.
fn not_open_reason(
    named: &str,
    is_id: bool,
    project: Option<&LoadedProject>,
    same: &dyn Fn(&Path) -> bool,
) -> String {
    if is_id {
        return format!(
            "library `{named}` is not open: no open library has that id; a project's libraries \
             open with the project"
        );
    }
    let Some(project) = project else {
        return format!(
            "library `{named}` is not open: no open library has that path; name an open library \
             by its id or the path of its .snxlib"
        );
    };
    let project_name = project.path.file_name().map_or_else(
        || project.path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let declared = project.data.libraries.iter().any(|entry| {
        let listed = project.dir().join(&entry.path);
        same(&listed) || listed.parent().is_some_and(same)
    });
    if declared {
        format!(
            "library `{named}` is not open: {project_name} declares it, but it did not load \
             when the project opened"
        )
    } else {
        format!(
            "library `{named}` is not open: it is not declared by {project_name}; name a library \
             the project lists, or an open library by its id"
        )
    }
}
