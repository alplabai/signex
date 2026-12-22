//! A headless run's command client reads no library outside the run's
//! folders. Each library's file is judged when it is mounted
//! (`library.run_scope`); this module reads the verdict and words the
//! refusal. Rules: `docs/CLI.md`, "Only this run's folders are shown".

use std::collections::{BTreeMap, HashSet};

use serde_json::{Value, json};
use signex_library::ComponentRow;
use uuid::Uuid;

use super::CommandArgs;
use super::library_scope::entry_names_by_path;
use crate::app::Signex;
use crate::app::project_sheets::lexically_normalize;
use crate::app::state::LoadedProject;
use crate::library::state::OpenLibrary;

/// Whether the command client of a headless run may read `library`: the
/// bundled stock library, or one judged inside the run's folders when it
/// was mounted. Always without run folders (the window, an attached run).
pub(super) fn run_reads(app: &Signex, library: &OpenLibrary) -> bool {
    app.library.run_reads_root(&library.root)
}

/// The refusal for `library`, outside the folders a headless run was given.
/// It gives the folder to allow only when the client has the library's
/// path already: it named the library by path (`named_by_path`), or the
/// run's project file lists that path. Else it names the library alone and
/// says where to find its folder, and no path is told.
pub(crate) fn outside_run_folders(
    app: &Signex,
    library: &OpenLibrary,
    named_by_path: bool,
) -> String {
    let name = format!(
        "library `{}` ({})",
        library.display_name.trim(),
        library.library_id
    );
    let told = named_by_path || run_project_lists_path(app, library);
    match library.root.parent().filter(|_| told) {
        Some(folder) => format!(
            "{name} is outside the folders this run was given; give its folder with \
             `--allow-path {}`",
            folder.display()
        ),
        None => format!(
            "{name} is outside the folders this run was given; start the run with \
             `--allow-path` and the folder that holds it, which the library settings in the \
             app show"
        ),
    }
}

/// Whether the project file the headless run was started on lists
/// `library` by its path (not only by its id).
fn run_project_lists_path(app: &Signex, library: &OpenLibrary) -> bool {
    let Some(run) = app.agent.run_project.as_deref() else {
        return false;
    };
    let started = lexically_normalize(run);
    let mut projects = app.document_state.projects.iter();
    let project = projects.find(|project| lexically_normalize(&project.path) == started);
    project.is_some_and(|project| lists_path(project, library))
}

fn lists_path(project: &LoadedProject, library: &OpenLibrary) -> bool {
    let mut entries = project.data.libraries.iter();
    entries.any(|entry| entry_names_by_path(project, entry, library))
}

impl Signex {
    /// Whether the command client of a headless run may read `library`
    /// ([`run_reads`]); always outside one.
    pub(crate) fn run_reads_library(&self, library: &OpenLibrary) -> bool {
        run_reads(self, library)
    }

    /// Whether the open library `id` is one the command client of a
    /// headless run may not read. A library that is not open is not.
    pub(crate) fn library_id_outside_run(&self, id: Uuid) -> bool {
        library_id_outside_run(self, id)
    }

    /// The refusal for the open library `id` when the command client of a
    /// headless run may not read it, named by its id.
    pub(crate) fn outside_run_refusal(&self, id: Uuid) -> Option<String> {
        outside_run_refusal(self, id)
    }

    /// The refusal for the first library the row `row` takes its symbol or
    /// a footprint from that the command client of a headless run may not
    /// read: a part placed from a library inside the run's folders whose
    /// footprint lives outside them. Read from the row the panel cached.
    pub(crate) fn row_outside_run(&self, row: &ComponentRow) -> Option<String> {
        row_outside_run(self, row)
    }

    /// Why each open library the command client of a headless run may not
    /// read is left out, by id: for a read that meets one through another
    /// library's row, or a set of libraries it narrows. Empty outside one.
    pub(crate) fn run_outside_reasons(&self) -> BTreeMap<Uuid, String> {
        run_outside_reasons(self)
    }

    /// The libraries `search_parts` on `args` left out because they are
    /// outside a headless run's folders: each one's name, id and what to
    /// do. Empty outside a headless run.
    pub(crate) fn search_skipped_libraries(&self, args: &CommandArgs) -> Vec<Value> {
        search_skipped_libraries(self, args)
    }

    /// [`Self::project_library_ids`] for a command that copies the libraries'
    /// content into a document: in a headless run only the ones its command
    /// client may read ([`run_reads`]).
    pub(crate) fn client_project_library_ids(
        &self,
        project: Option<&LoadedProject>,
    ) -> Option<HashSet<Uuid>> {
        client_project_library_ids(self, project)
    }
}

fn library_id_outside_run(app: &Signex, id: Uuid) -> bool {
    app.outside_run_refusal(id).is_some()
}

fn outside_run_refusal(app: &Signex, id: Uuid) -> Option<String> {
    let mut libraries = app.library.open_libraries.iter();
    let library = libraries.find(|library| library.library_id == id)?;
    if run_reads(app, library) {
        return None;
    }
    Some(outside_run_folders(app, library, false))
}

fn row_outside_run(app: &Signex, row: &ComponentRow) -> Option<String> {
    let alternates = row.alternate_footprints.iter();
    let mut refs = std::iter::once(&row.symbol_ref)
        .chain(&row.footprint_ref)
        .chain(alternates.map(|binding| &binding.footprint));
    refs.find_map(|address| app.outside_run_refusal(address.library_id))
}

fn run_outside_reasons(app: &Signex) -> BTreeMap<Uuid, String> {
    (app.library.open_libraries.iter())
        .filter(|library| !run_reads(app, library))
        .map(|library| (library.library_id, outside_run_folders(app, library, false)))
        .collect()
}

fn search_skipped_libraries(app: &Signex, args: &CommandArgs) -> Vec<Value> {
    let scope = app.project_library_ids(app.library_scope_project(args));
    let in_scope = |id: &Uuid| scope.as_ref().is_none_or(|ids| ids.contains(id));
    (app.library.open_libraries.iter())
        .filter(|library| in_scope(&library.library_id))
        .filter(|library| !run_reads(app, library))
        .map(|library| {
            json!({
                "library": library.display_name.trim(),
                "id": library.library_id.to_string(),
                "reason": outside_run_folders(app, library, false),
            })
        })
        .collect()
}

fn client_project_library_ids(
    app: &Signex,
    project: Option<&LoadedProject>,
) -> Option<HashSet<Uuid>> {
    readable_ids(app, app.project_library_ids(project))
}

/// `ids` (`None`: every open library) narrowed to the libraries the command
/// client of a headless run may read; unchanged outside one.
fn readable_ids(app: &Signex, ids: Option<HashSet<Uuid>>) -> Option<HashSet<Uuid>> {
    if app.run_folders().is_none() {
        return ids;
    }
    let listed = |id: &Uuid| ids.as_ref().is_none_or(|ids| ids.contains(id));
    let readable = (app.library.open_libraries.iter())
        .filter(|library| listed(&library.library_id))
        .filter(|library| run_reads(app, library))
        .map(|library| library.library_id)
        .collect();
    Some(readable)
}
