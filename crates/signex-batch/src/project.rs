//! Reading a project through the file port: the `.snxprj`, then every sheet
//! it consists of.
//!
//! Parsing is the app's own pure parsers over bytes the port gave
//! (`parse_project_bytes`, `SnxSchematic::parse`), and the sheet set is
//! `signex_net::assemble::assemble_sheets`, the walker the GUI also calls, so
//! a headless run reads the same project the same way.

use std::collections::HashSet;
use std::fmt;
use std::path::{Path, PathBuf};

use signex_net::assemble::{
    AssembledSheets, ChildReferenceRefusal, DeclaredPageRefusal, assemble_sheets,
    resolve_declared_page,
};
use signex_types::format::SnxSchematic;
use signex_types::lexical_path::lexically_normalize;
use signex_types::listed_files::may_read_as_sheet;
use signex_types::path_key::CaseFold;
use signex_types::project::{ProjectData, ProjectError, parse_project_bytes};
use signex_types::schematic::SchematicSheet;

use crate::files::{FileError, MAX_FILE_BYTES, ProjectFiles};

#[cfg(test)]
mod tests;

/// A project file read and parsed, with where its sheets are.
pub(crate) struct Project {
    /// The folder of the project file, absolute and lexically normalised:
    /// every sheet key is relative to it.
    pub(crate) dir: PathBuf,
    pub(crate) data: ProjectData,
    /// The root sheet: the declared `schematic_root`, else the first page.
    pub(crate) root: PathBuf,
    /// The declared pages, as paths.
    pub(crate) pages: Vec<PathBuf>,
    /// Declared pages that name a file outside the project folder: never read.
    pub(crate) refused_pages: Vec<DeclaredPageRefusal>,
    /// The key rules of the project's volume. A headless run does not probe
    /// the volume, so this is the host default, as the app uses before its
    /// probe answers.
    pub(crate) fold: CaseFold,
}

/// Why a project could not be read at all.
#[derive(Debug)]
pub(crate) enum LoadError {
    /// The port could not give the file.
    Unreadable { path: PathBuf, why: FileError },
    /// The file is not a project this build opens.
    Invalid(ProjectError),
    /// The project file has no folder to hold sheets.
    NoFolder(PathBuf),
    /// The project names no root sheet and lists no page.
    NoRoot(PathBuf),
    /// The root sheet (or, with none declared, the first page) is outside the
    /// project folder, so there is nothing of the project to check.
    RootRefused(DeclaredPageRefusal),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable { path, why } => write!(f, "{} cannot be read: {why}", path.display()),
            Self::Invalid(error) => write!(f, "{error}"),
            Self::NoFolder(path) => write!(f, "{} has no folder", path.display()),
            Self::RootRefused(refusal) => write!(f, "the root sheet was refused: {refusal}"),
            Self::NoRoot(path) => write!(
                f,
                "{} names no root sheet and lists no sheet to check",
                path.display()
            ),
        }
    }
}

/// Read and parse the project file at `path` (as typed on the command line).
pub(crate) fn load_project(files: &dyn ProjectFiles, path: &Path) -> Result<Project, LoadError> {
    let unreadable = |path: &Path| {
        let path = path.to_path_buf();
        move |why| LoadError::Unreadable { path, why }
    };
    let path = files.absolute(path).map_err(unreadable(path))?;
    let path = lexically_normalize(&path);
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if extension != "snxprj" {
        return Err(LoadError::Invalid(ProjectError::UnsupportedExtension(
            extension,
        )));
    }
    let dir = path
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| LoadError::NoFolder(path.clone()))?;
    let bytes = files
        .read_capped(&path, MAX_FILE_BYTES)
        .map_err(unreadable(&path))?;
    // Only an empty or legacy marker project asks which files sit beside it.
    // A folder that cannot be listed leaves it nothing to find there, and the
    // project file in it was just read, so an empty answer is the honest one.
    let beside: HashSet<String> = files
        .list(&dir)
        .unwrap_or_default()
        .iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    let data = parse_project_bytes(&path, &bytes, |name| beside.contains(name))
        .map_err(LoadError::Invalid)?;
    // A page or root that leaves the project folder is not read (#3638).
    let mut pages: Vec<PathBuf> = Vec::new();
    let mut refused_pages: Vec<DeclaredPageRefusal> = Vec::new();
    for sheet in &data.sheets {
        match resolve_declared_page(&dir, &sheet.filename) {
            Ok(page) => pages.push(page),
            Err(refusal) => refused_pages.push(refusal),
        }
    }
    // With no declared root, the first declared page is the root, as in the
    // app: a refused first page refuses the run, it does not pass the root on.
    let root = match (&data.schematic_root, data.sheets.first()) {
        (Some(root), _) => resolve_declared_page(&dir, root).map_err(LoadError::RootRefused)?,
        (None, Some(first)) => {
            resolve_declared_page(&dir, &first.filename).map_err(LoadError::RootRefused)?
        }
        (None, None) => return Err(LoadError::NoRoot(path)),
    };
    Ok(Project {
        dir,
        data,
        root,
        pages,
        refused_pages,
        fold: CaseFold::host_default(),
    })
}

/// The sheets of a project and what the read said on the way.
pub(crate) struct SheetSet {
    /// Every sheet reached, with the ones that were absent, unreadable or
    /// refused.
    pub(crate) assembled: AssembledSheets<String>,
    /// Child references the walk refused, as the walker met them.
    pub(crate) refusals: Vec<ChildReferenceRefusal>,
    /// Sheets that still wait for their symbol bodies.
    pub(crate) bodies_pending: Vec<PathBuf>,
    /// Declared pages that were not read because they leave the project folder.
    pub(crate) refused_pages: Vec<DeclaredPageRefusal>,
}

/// Every sheet `project` consists of, read through `files`.
pub(crate) fn load_sheets(files: &dyn ProjectFiles, project: &Project) -> SheetSet {
    let mut bodies_pending = Vec::new();
    let mut refusals = Vec::new();
    let assembled = assemble_sheets(
        |path| load_sheet(files, project, path, &mut bodies_pending),
        &project.pages,
        &project.root,
        project.fold,
        |refusal| refusals.push(refusal.clone()),
    );
    SheetSet {
        assembled,
        refusals,
        bodies_pending,
        refused_pages: project.refused_pages.clone(),
    }
}

/// A project and its sheets, read once per run: the `--out` guard and the
/// subcommand use the same read (#3767).
pub(crate) type ProjectRead = Result<(Project, SheetSet), LoadError>;

/// Read the project file at `path` and every sheet it consists of.
pub(crate) fn read_project(files: &dyn ProjectFiles, path: &Path) -> ProjectRead {
    let project = load_project(files, path)?;
    let sheets = load_sheets(files, &project);
    Ok((project, sheets))
}

/// One sheet: `Ok(None)` when nothing is there, `Err` with the reason when
/// something is there that cannot be used.
fn load_sheet(
    files: &dyn ProjectFiles,
    project: &Project,
    path: &Path,
    bodies_pending: &mut Vec<PathBuf>,
) -> Result<Option<SchematicSheet>, String> {
    if let Err(why) = may_read_as_sheet(path) {
        // A file that is not there is missing, whatever its name.
        if files.has_entry(path) {
            return Err(why);
        }
        return Ok(None);
    }
    let bytes = match files.read_capped(path, MAX_FILE_BYTES) {
        Ok(bytes) => bytes,
        Err(FileError::NotFound) => return Ok(None),
        Err(why) => return Err(format!("could not be read ({why})")),
    };
    let text = String::from_utf8(bytes).map_err(|e| format!("is not UTF-8 text ({e})"))?;
    let mut sheet = SnxSchematic::parse(&text)
        .map_err(|e| format!("could not be parsed ({e})"))?
        .sheet;
    // A `snxsch/1.6` sheet holds its symbol bodies in the project's table.
    // Only this project's table is read, and not one a newer minor wrote or
    // one that could not be read: a body keeps no unknown keys, so that
    // table is short of its file (`ProjectData::gives_bodies`, the app's rule).
    if sheet.unknown.bodies_pending && project.data.gives_bodies() {
        project.data.lib_symbols.hydrate(&mut sheet);
    }
    if sheet.unknown.bodies_pending {
        bodies_pending.push(path.to_path_buf());
    }
    Ok(Some(sheet))
}
