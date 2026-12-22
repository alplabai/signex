//! The open library a `library` operand names (#2944, #4048, #4077): its id,
//! the path of its `.snxlib` file or folder, or its own name when exactly one
//! library the request may use has it. A relative path is read against the
//! base the request gives, and only within the run's scope. Rules:
//! `docs/CLI.md`, "Library rows"; on the agent channel `docs/AGENT_SOCKET.md`,
//! "Library scope".

use std::path::{Path, PathBuf};

use uuid::Uuid;

use super::library_run_scope::{outside_run_folders, run_reads};
use super::library_scope::agent_channel_scope;
use super::{CommandArgs, OperandValue};
use crate::app::Signex;
use crate::app::document_ids::DocumentTarget;
use crate::app::project_sheets::lexically_normalize;
use crate::app::state::LoadedProject;
use crate::app::state::project_case::fold_of;
use crate::app::state::scope::path_key_with;
use crate::library::state::OpenLibrary;

/// What a relative library path is read against.
pub(super) enum Base<'a> {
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
        open_library_requested(self, named, args)
    }

    /// [`Self::open_library_named`] for a runner that resolves a row write's
    /// library before the command runs: a row command takes no `document`.
    pub(crate) fn open_library_for_runner(&self, named: &str) -> Result<&OpenLibrary, String> {
        open_library_named(self, named, None, None)
    }
}

/// [`Signex::open_library_named`]: the base is the request's `document`.
fn open_library_requested<'app>(
    app: &'app Signex,
    named: &str,
    args: &CommandArgs,
) -> Result<&'app OpenLibrary, String> {
    let document = match args.operand("document") {
        Some(OperandValue::Document(target)) => Some(target),
        _ => None,
    };
    open_library_named(app, named, document, Some(args))
}

/// What a relative library path is read against (#4048): the project
/// `document` names, or the folder of a loose sheet it names. Without
/// `document`: in a headless run the file it was started on, `run`, whichever
/// sheet is edited; else the edited sheet's project (a loose sheet's folder),
/// else, with no sheet edited, the only open project.
fn library_base<'app>(
    app: &'app Signex,
    document: Option<&DocumentTarget>,
    run: Option<&Path>,
) -> Base<'app> {
    let docs = &app.document_state;
    if let Some(target) = document {
        if let Ok(project) = app.project_named(target) {
            return Base::Project(project);
        }
        return app
            .resolve_document_target(target)
            .ok()
            .and_then(|entry| entry.path)
            .and_then(|path| path.parent().map(Path::to_path_buf))
            .map_or(Base::Nowhere, Base::Folder);
    }
    if let Some(run) = run {
        return run_base(app, run);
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

/// The base a headless run started on `run` gives: that project, or the folder
/// of a loose sheet.
fn run_base<'app>(app: &'app Signex, run: &Path) -> Base<'app> {
    let started = lexically_normalize(run);
    let mut projects = app.document_state.projects.iter();
    match projects.find(|project| lexically_normalize(&project.path) == started) {
        Some(project) => Base::Project(project),
        None => run
            .parent()
            .map_or(Base::Nowhere, |home| Base::Folder(home.to_path_buf())),
    }
}

/// Whether a relative path may be read against `base`. On the agent
/// channel only the request's scoping project ([`agent_channel_scope`],
/// #3571). In a headless run, the file it was started on
/// (`agent.run_project`, a project or a loose sheet) decides: a project base
/// only when it is that project, a loose sheet's folder only inside the run
/// file's folder. In the window everything.
pub(super) fn library_base_in_scope(
    app: &Signex,
    base: &Base<'_>,
    args: Option<&CommandArgs>,
) -> bool {
    if let Some(scope) = agent_channel_scope(app, args) {
        let scope = scope.map(|project| project.id);
        return scope.is_some() && base.project().map(|p| p.id) == scope;
    }
    let Some(run) = &app.agent.run_project else {
        return true;
    };
    match base {
        Base::Project(project) => lexically_normalize(run) == lexically_normalize(&project.path),
        Base::Folder(folder) => run
            .parent()
            .is_some_and(|home| lexically_normalize(folder).starts_with(lexically_normalize(home))),
        Base::Nowhere => true,
    }
}

/// The refusal of a relative path read against a base out of scope. It looks
/// nothing up, so it tells nothing of what that base holds. In a headless run
/// the library may well be open, so it does not say that it is not (#4048).
fn out_of_scope(named: &str, on_channel: bool) -> String {
    if on_channel {
        return format!("library `{named}` is not open");
    }
    format!(
        "library `{named}` is not a library of the run's project; a relative path names only a \
         library of the project or sheet the run was started on, so name an open library by its \
         id or the absolute path of its .snxlib"
    )
}

/// [`find_open_library`]; for a request, a library the command client of a
/// headless run may not read ([`run_reads`]) is refused however it is
/// named. A runner's lookup (no `args`) confines the file itself.
fn open_library_named<'app>(
    app: &'app Signex,
    named: &str,
    document: Option<&DocumentTarget>,
    args: Option<&CommandArgs>,
) -> Result<&'app OpenLibrary, String> {
    let found = find_open_library(app, named, document, args)?;
    if args.is_some() && !run_reads(app, found) {
        return Err(outside_run_folders(app, found, names_by_path(named, found)));
    }
    Ok(found)
}

/// Whether `named` found `library` by its path, not by its id or its own
/// name: then the client has the path, and a refusal may give its folder.
fn names_by_path(named: &str, library: &OpenLibrary) -> bool {
    let named = named.trim();
    let by_name = is_bare_name(named) && library.display_name.trim() == named;
    Uuid::parse_str(named).is_err() && !by_name
}

fn find_open_library<'app>(
    app: &'app Signex,
    named: &str,
    document: Option<&DocumentTarget>,
    args: Option<&CommandArgs>,
) -> Result<&'app OpenLibrary, String> {
    let named = named.trim();
    let libraries = &app.library.open_libraries;
    // An id and an absolute path name a library whatever the base: every
    // open library, as before #4048 (the socket channel's project scope and
    // a headless run's folders narrow them after).
    if let Ok(id) = Uuid::parse_str(named) {
        return libraries
            .iter()
            .find(|lib| lib.library_id == id)
            .ok_or_else(|| not_open_reason(named, true, None, &|_: &Path| false));
    }
    let relative = !Path::new(named).is_absolute();
    let on_channel = agent_channel_scope(app, args).is_some();
    // An absolute path takes only its case rule and its reason from the base,
    // so the run's file does not move it.
    let run = (app.agent.run_project.as_deref()).filter(|_| relative && !on_channel);
    let base = library_base(app, document, run);
    let in_scope = library_base_in_scope(app, &base, args);
    // A relative path is read against an out-of-scope base never, and the
    // refusal tells nothing of it (#4048).
    if relative && !in_scope {
        return Err(out_of_scope(named, on_channel));
    }
    let project = base.project();
    let fold = fold_of(project);
    let key = |path: &Path| path_key_with(&lexically_normalize(path), fold);
    let wanted = key(&base.folder().join(named));
    let same = |path: &Path| key(path) == wanted;
    let found = libraries
        .iter()
        .find(|lib| same(&lib.root) || lib.root.parent().is_some_and(same));
    if let Some(library) = found {
        return Ok(library);
    }
    // Else the library's own name (#4077), among the libraries the request
    // may use, as `new_library` and `query_library` report it.
    let usable: Vec<&OpenLibrary> = libraries
        .iter()
        .filter(|lib| args.is_none_or(|args| app.library_in_scope(lib, args)))
        .collect();
    let folder = base.folder();
    let by_name: Vec<&OpenLibrary> = (usable.iter().copied())
        .filter(|lib| lib.display_name.trim() == named)
        .collect();
    match by_name.as_slice() {
        [one] => return Ok(*one),
        [] => {
            // A name only a library outside a headless run's folders has.
            if let Some(outside) = args.and_then(|_| outside_run_named(app, named)) {
                return Err(outside_run_folders(app, outside, false));
            }
        }
        several => {
            return Err(format!(
                "several libraries are named `{named}`; name one by its id or its path: {}",
                listing(several, &folder)
            ));
        }
    }
    if is_bare_name(named) {
        return Err(no_library_named(named, &usable, &folder));
    }
    // The detailed reason names the base project: only one in scope.
    let told = project.filter(|_| in_scope);
    Err(not_open_reason(named, false, told, &same))
}

/// The open library named `named` that the command client of a headless
/// run may not read, if one is.
fn outside_run_named<'app>(app: &'app Signex, named: &str) -> Option<&'app OpenLibrary> {
    (app.library.open_libraries.iter())
        .find(|lib| lib.display_name.trim() == named && !run_reads(app, lib))
}

/// Whether `named` reads as a library's name rather than a path: no folder
/// separator and no `.snxlib` extension. (A bare folder name is both.)
fn is_bare_name(named: &str) -> bool {
    !named.contains(['/', '\\']) && !named.to_ascii_lowercase().ends_with(".snxlib")
}

/// `name (id, path)` for each library, the path relative to `folder` when it
/// is inside it.
fn listing(libraries: &[&OpenLibrary], folder: &Path) -> String {
    let entries: Vec<String> = (libraries.iter())
        .map(|lib| {
            let path = lib.root.strip_prefix(folder).unwrap_or(lib.root.as_path());
            format!(
                "{} ({}, {})",
                lib.display_name,
                lib.library_id,
                path.display()
            )
        })
        .collect();
    entries.join(", ")
}

/// Why a bare name named no library (#4077): nothing the request may use has
/// that name or that folder. It lists what the operand takes and the
/// libraries the request can use, so it never sends the caller looking for
/// a library that is open.
fn no_library_named(named: &str, usable: &[&OpenLibrary], folder: &Path) -> String {
    let what = format!(
        "library `{named}` is not open: no library in scope is named or found at `{named}`; \
         name a library by its id, its path or its name"
    );
    if usable.is_empty() {
        return format!("{what}; no library is open in this request's scope");
    }
    format!("{what}: {}", listing(usable, folder))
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
