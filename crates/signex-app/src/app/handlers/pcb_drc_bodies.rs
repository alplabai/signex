//! The parts' 3D bodies a DRC run and `query_part_heights` measure (#2939):
//! the library models of the footprints a board's parts came from, read
//! with `signex_library::footprint_model` (blocking IO, so only in a worker,
//! and no 3D view) and turned into `signex_drc` body models. The libraries
//! a read opens are an input of the run (`LibraryRoot`s): the
//! `libraries` operand when the command gives one, else the session's open
//! libraries. Which are chosen is decided here, on the update thread; the
//! worker reads only what it is handed.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_drc::BodyModels;
use signex_i18n::{Translatable, ids};
use signex_library::footprint_model::{self, LibraryRoot, ModelsRead, read_footprint_models};
use signex_types::part::FootprintSourceRef;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::{CommandArgs, OperandValue};
use crate::app::document_ids::{readable_file, resolves_inside};

impl Signex {
    /// The open libraries by id and root, for a worker that reads models.
    pub(crate) fn open_library_roots(&self) -> Vec<(Uuid, PathBuf)> {
        open_library_roots(self)
    }

    /// The libraries a DRC read of the command `args` opens: the ones its
    /// `libraries` operand names, else the session's open libraries. A
    /// confined run (an agent or a headless one, `read_confinement`) may
    /// name only files inside `project_dir` (the board's folder when it is
    /// in no project) or open libraries, links followed; any other is
    /// refused, naming it, and said in Messages, before anything is read
    /// (#3032). Only a person in the GUI is unconfined.
    pub(crate) fn drc_library_roots(
        &self,
        args: &CommandArgs,
        project_dir: Option<&Path>,
        board: &Path,
    ) -> Result<DrcLibraries, Translatable> {
        drc_library_roots(self, args, project_dir, board)
    }

    /// [`Self::drc_library_roots`] for a read whose answer carries library
    /// content (`query_part_heights`): a headless run's command client
    /// reads no library outside the run's folders, so such a library is
    /// left out of the session's and refused when `libraries` names it.
    pub(crate) fn client_body_library_roots(
        &self,
        args: &CommandArgs,
        project_dir: Option<&Path>,
        board: &Path,
    ) -> Result<DrcLibraries, Translatable> {
        client_body_library_roots(self, args, project_dir, board)
    }

    /// The open libraries whose id is in `ids`, as roots to read (#3571).
    pub(crate) fn session_library_roots_of(
        &self,
        ids: &std::collections::HashSet<Uuid>,
    ) -> DrcLibraries {
        session_library_roots_of(self, ids)
    }

    /// The session's open libraries, the roots a run from the GUI reads.
    pub(crate) fn session_library_roots(&self) -> DrcLibraries {
        session_library_roots(self)
    }
}

fn open_library_roots(app: &Signex) -> Vec<(Uuid, PathBuf)> {
    app.library
        .open_libraries
        .iter()
        .map(|l| (l.library_id, l.root.clone()))
        .collect()
}

/// The open libraries' ids and files a read of the request may open.
type LibraryRoots = fn(&Signex, &CommandArgs) -> Vec<(Uuid, PathBuf)>;

fn drc_library_roots(
    app: &Signex,
    args: &CommandArgs,
    project_dir: Option<&Path>,
    board: &Path,
) -> Result<DrcLibraries, Translatable> {
    let checked = Signex::checked_library_roots;
    library_roots_with(app, args, project_dir, board, checked)
}

fn client_body_library_roots(
    app: &Signex,
    args: &CommandArgs,
    project_dir: Option<&Path>,
    board: &Path,
) -> Result<DrcLibraries, Translatable> {
    let readable = Signex::scoped_open_library_roots;
    library_roots_with(app, args, project_dir, board, readable)
}

fn library_roots_with(
    app: &Signex,
    args: &CommandArgs,
    project_dir: Option<&Path>,
    board: &Path,
    readable: LibraryRoots,
) -> Result<DrcLibraries, Translatable> {
    let confine = app.document_read_confinement(project_dir, board);
    let Some(roots) = libraries_operand(args) else {
        // On the agent channel only the document's project's libraries
        // are read (#3571); a person or a headless run's check reads all
        // open, a headless run's content read those `readable` keeps.
        let session = DrcLibraries::open(
            readable(app, args)
                .into_iter()
                .map(|(id, file)| LibraryRoot::known(id, file))
                .collect(),
        );
        let Some(_) = confine else {
            return Ok(session);
        };
        return Ok(session.kept_to_their_folders());
    };
    let Some(confine) = confine else {
        return Ok(DrcLibraries::open(roots));
    };
    let disk: &dyn LibraryFiles = &DiskLibraryFiles;
    disk.confine_roots(readable(app, args), confine, roots)
}

/// How a confined read checks the library files it is asked for on disk, so
/// the choice of libraries holds no file IO of its own.
trait LibraryFiles {
    /// `roots` kept to the `readable` libraries' folders and the project
    /// folder `confine`, links followed; the first other is refused.
    fn confine_roots(
        &self,
        readable: Vec<(Uuid, PathBuf)>,
        confine: PathBuf,
        roots: Vec<LibraryRoot>,
    ) -> Result<DrcLibraries, Translatable>;
}

struct DiskLibraryFiles;

impl LibraryFiles for DiskLibraryFiles {
    fn confine_roots(
        &self,
        readable: Vec<(Uuid, PathBuf)>,
        confine: PathBuf,
        roots: Vec<LibraryRoot>,
    ) -> Result<DrcLibraries, Translatable> {
        // Resolved once, here: the worker opens exactly the file checked.
        let open: Vec<PathBuf> = readable
            .iter()
            .filter_map(|(_, file)| std::fs::canonicalize(file).ok())
            .collect();
        let project = std::fs::canonicalize(&confine).ok();
        let mut confined = DrcLibraries::confined();
        for root in roots {
            let resolved = std::fs::canonicalize(&root.file)
                .ok()
                .filter(|file| readable_file(file).is_ok());
            let allowed = resolved.as_ref().and_then(|file| {
                if open.contains(file) {
                    file.parent().map(Path::to_path_buf)
                } else if resolves_inside(&confine, file).is_ok() {
                    project.clone()
                } else {
                    None
                }
            });
            let (Some(file), Some(allowed)) = (resolved, allowed) else {
                let path = root.file.display().to_string();
                crate::diagnostics::log_warning(format!(
                    "DRC: `libraries` refused, outside the project: {path}"
                ));
                return Err(Translatable::new(ids::DRC_LIBRARY_OUTSIDE).arg("path", path));
            };
            confined.push(LibraryRoot::at(file), allowed);
        }
        Ok(confined)
    }
}

fn session_library_roots_of(app: &Signex, ids: &std::collections::HashSet<Uuid>) -> DrcLibraries {
    DrcLibraries::open(
        app.open_library_roots()
            .into_iter()
            .filter(|(id, _)| ids.contains(id))
            .map(|(id, file)| LibraryRoot::known(id, file))
            .collect(),
    )
}

fn session_library_roots(app: &Signex) -> DrcLibraries {
    DrcLibraries::open(
        app.open_library_roots()
            .into_iter()
            .map(|(id, file)| LibraryRoot::known(id, file))
            .collect(),
    )
}

/// The libraries a DRC run reads the parts' 3D bodies from, handed to its
/// worker. A confined run (#1924) also holds, per library file, the canonical
/// folder every footprint or model file read for it must resolve into.
#[derive(Debug, Clone, Default)]
pub(crate) struct DrcLibraries {
    roots: Vec<LibraryRoot>,
    /// `Some` for a confined run: library file -> its allowed folder.
    folders: Option<HashMap<PathBuf, PathBuf>>,
}

impl DrcLibraries {
    /// Libraries read with no limit on the files under them: a person in the GUI.
    pub(crate) fn open(roots: Vec<LibraryRoot>) -> Self {
        Self {
            roots,
            folders: None,
        }
    }

    /// No library yet, the files of each added to stay in a folder.
    fn confined() -> Self {
        Self {
            roots: Vec::new(),
            folders: Some(HashMap::new()),
        }
    }

    fn push(&mut self, root: LibraryRoot, folder: PathBuf) {
        if let Some(folders) = &mut self.folders {
            folders.insert(root.file.clone(), folder);
        }
        self.roots.push(root);
    }

    /// These libraries for a confined run: an open library's files stay in
    /// its own folder, and one whose file no longer resolves is not read at
    /// all (fail closed). Libraries already confined are kept as they are.
    /// Blocking IO: each library file is resolved.
    pub(crate) fn kept_to_their_folders(self) -> Self {
        if self.folders.is_some() {
            return self;
        }
        // The loop line keeps its text from before it moved here: it is an
        // IO line (docs/architecture/io-census.md, the edit rule).
        let session = self;
        let mut confined = DrcLibraries::confined();
        for root in session.roots.into_iter().filter_map(confined_open) {
            confined.push(root.0, root.1);
        }
        confined
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    /// How many libraries the run reads (tests count the roots kept).
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.roots.len()
    }

    /// The model of each of `sources`; in a confined run a file that does
    /// not resolve into its library's folder is not read. Blocking IO.
    pub(crate) fn read(&self, sources: &[FootprintSourceRef]) -> ModelsRead {
        match &self.folders {
            None => read_footprint_models(sources, &self.roots, None),
            Some(folders) => {
                let may_read = |library: &Path, file: &Path| {
                    folders
                        .get(library)
                        .is_some_and(|folder| resolves_inside(folder, file).is_ok())
                };
                read_footprint_models(sources, &self.roots, Some(&may_read))
            }
        }
    }
}

/// `root`, an open library, and the canonical folder its files stay in.
/// `None` when its file or folder does not resolve: a confined run then
/// reads nothing of it, never an unconfined root.
fn confined_open(root: LibraryRoot) -> Option<(LibraryRoot, PathBuf)> {
    let file = std::fs::canonicalize(&root.file).ok()?;
    let folder = file.parent()?.to_path_buf();
    Some((LibraryRoot { file, ..root }, folder))
}

/// The libraries the `libraries` operand names: `.snxlib` files, separated
/// as a PATH list is on this host (`;` on Windows, `:` elsewhere). `None`
/// when the operand is not given.
fn libraries_operand(args: &CommandArgs) -> Option<Vec<LibraryRoot>> {
    let Some(OperandValue::Text(list)) = args.operand("libraries") else {
        return None;
    };
    Some(
        std::env::split_paths(list)
            .filter(|path| !path.as_os_str().is_empty())
            .map(LibraryRoot::at)
            .collect(),
    )
}

/// The models of `board`'s parts from `libraries`, and a catalog note per
/// model that could not be read (that part's stored height is used). Nothing
/// is read when no library is given. Blocking IO. Built by
/// `footprint_model::body_models`, as `signex-batch` builds its own (#3663).
pub(crate) fn body_models(
    board: &PcbBoard,
    libraries: &DrcLibraries,
) -> (BodyModels, Vec<Translatable>) {
    if libraries.is_empty() {
        return (BodyModels::new(), Vec::new());
    }
    let sources = footprint_model::board_model_sources(board);
    let read = libraries.read(&sources);
    footprint_model::body_models(&read)
}
