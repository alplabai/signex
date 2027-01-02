//! What a Save Project As copies, planned from the open project in `update`
//! without touching the disk.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use signex_i18n::I18n;
use signex_types::document_id::DocumentId;
use signex_types::image_asset::PendingImageCopy;
use signex_types::lexical_path::windows_rooted_on_another_host;
use signex_types::project::{LibraryEntryKind, ProjectData, encode_project};

/// One item the project lists in its own folder, relative to that folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Listed {
    /// A sheet or the board.
    File(PathBuf),
    /// A project library: its manifest and the library folders beside it.
    Library(PathBuf),
}

impl Listed {
    pub(crate) fn path(&self) -> &Path {
        match self {
            Self::File(path) | Self::Library(path) => path,
        }
    }
}

/// An open sheet of the copy, below the project folder, and the
/// `(file, hash)` of each picture it places.
pub(crate) type OpenSheetPictures = (PathBuf, Vec<(String, String)>);

/// The copy of one project: what is read from `source_dir`, and the new
/// `.snxprj` written as `<location>/<name>/<name>.snxprj`.
#[derive(Debug, Clone)]
pub(crate) struct CopyPlan {
    /// The open project's folder: only ever read.
    pub source_dir: PathBuf,
    pub listed: Vec<Listed>,
    /// Which of the `listed` files the project lists as its board.
    pub board: Option<PathBuf>,
    pub name: String,
    pub location: PathBuf,
    /// The new `.snxprj`, encoded in this build's format.
    pub project_bytes: Vec<u8>,
    /// The listed documents with unsaved edits, encoded from memory: the copy
    /// writes these bytes in place of the file on disk.
    pub unsaved: Vec<super::unsaved::UnsavedCopy>,
    /// The pictures its sheets name that still wait for their copy into the
    /// project (#3275): written into the copy's folder, each at its path.
    pub pictures: Vec<PendingImageCopy>,
    /// The `(file, hash)` of each picture an open sheet the copy encodes
    /// from memory places, from its engine, by the sheet's path below the
    /// project folder: taken in place of reading those bytes (#3660).
    pub open_sheet_pictures: Vec<OpenSheetPictures>,
    /// The `(file, hash)` of each picture a body of the project's table
    /// holds (#4367): the copy's `.snxprj` keeps those bodies, so it takes
    /// their pictures too.
    pub table_pictures: Vec<(String, String)>,
    /// The language the writer's Messages lines are worded in.
    pub i18n: Arc<I18n>,
    /// Set for a project read from a newer minor: its `.snxprj` is checked
    /// for the keys this build would not keep before anything is written
    /// (`dropped_keys`).
    pub keys_check: Option<KeysCheck>,
}

/// The check a newer-minor copy waits for: the source `.snxprj`, and the
/// keys the person agreed the copy leaves out or changes. A key not agreed to
/// stops the copy before anything is written.
#[derive(Debug, Clone)]
pub(crate) struct KeysCheck {
    pub source_file: PathBuf,
    pub accepted: Vec<String>,
}

/// `text` as a path inside the project folder, or `None` when it would land
/// outside it (absolute, or climbing out with `..`).
fn inside(text: &str) -> Option<PathBuf> {
    let path = Path::new(text);
    let relative = !text.trim().is_empty()
        && path
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    relative.then(|| path.to_path_buf())
}

fn outside(text: &str) -> String {
    format!(
        "{text} is listed by the project but lies outside its folder, so it cannot be \
         copied with it"
    )
}

/// Everything `data` lists in its own folder, each once, in list order: the
/// root sheet, the sheets, the board, then the project libraries. Shared and
/// global libraries stay where they are, and the copy lists each by the file
/// it names (`copy_bytes`). Refused when an entry lies outside the folder:
/// the copy would list a file it does not hold.
pub(crate) fn listed(data: &ProjectData) -> Result<Vec<Listed>, String> {
    let mut files: Vec<&str> = Vec::new();
    files.extend(data.schematic_root.as_deref());
    files.extend(data.sheets.iter().map(|sheet| sheet.filename.as_str()));
    files.extend(data.pcb_file.as_deref());
    let mut out: Vec<Listed> = Vec::new();
    for file in files {
        let item = Listed::File(inside(file).ok_or_else(|| outside(file))?);
        if !out.contains(&item) {
            out.push(item);
        }
    }
    for entry in &data.libraries {
        if entry.kind != LibraryEntryKind::ProjectLocal {
            continue;
        }
        let text = entry.path.to_string_lossy();
        let item = Listed::Library(inside(&text).ok_or_else(|| outside(&text))?);
        if !out.contains(&item) {
            out.push(item);
        }
    }
    Ok(out)
}

/// The `.snxprj` of the copy: the open project's settings as they are now,
/// unsaved ones included, named `name` in `folder`, with a new id when the
/// project has one (a Save As is a new document, docs/DOCUMENT_IDS.md). A
/// project read from a newer minor is written in this build's format; the
/// keys this build does not know are kept as they were read, and what it
/// reads leniently or into an object with no bag is checked by `KeysCheck`.
/// A relative shared or global entry is written as the full path it names
/// from the open project's folder (`rewritten_libraries`), as the copy would
/// read it from its own folder and mount another library (Caner, #4217).
pub(crate) fn copy_bytes(data: &ProjectData, name: &str, folder: &Path) -> Result<Vec<u8>, String> {
    let mut copy = data.clone();
    for index in rewritten_libraries(data) {
        copy.libraries[index].path = data.resolve_library_path(&data.libraries[index]);
    }
    copy.unknown.newer_minor_source = None;
    copy.name = name.to_string();
    copy.dir = folder.to_string_lossy().into_owned();
    if copy.document_id.is_some() {
        copy.document_id = Some(DocumentId::new());
    }
    encode_project(&copy).map_err(|e| e.to_string())
}

/// The positions in `data.libraries` of the shared and global entries the
/// copy writes as full paths: each stored relative, with no root. A rooted
/// entry keeps its text on every host: `/home/…` read on Windows is another
/// host's full path, and a `C:\…` entry read off Windows names no file in
/// either folder (`windows_rooted_on_another_host`). Cost: a hand-typed
/// `\Libs\…` copied to another drive takes the copy's drive.
pub(crate) fn rewritten_libraries(data: &ProjectData) -> Vec<usize> {
    (data.libraries.iter().enumerate())
        .filter(|(_, entry)| {
            entry.kind != LibraryEntryKind::ProjectLocal
                && !entry.path.is_absolute()
                && !entry.path.has_root()
                && !windows_rooted_on_another_host(&entry.path)
        })
        .map(|(index, _)| index)
        .collect()
}

/// Plan the copy of the project read from `source_file` (its `.snxprj`)
/// holding `data` as `name` under `location`, with the `unsaved` documents
/// encoded from memory. A newer-minor project's copy waits for its keys
/// check, with nothing accepted yet.
pub(crate) fn plan_copy(
    data: &ProjectData,
    source_file: &Path,
    name: &str,
    location: &Path,
    unsaved: Vec<super::unsaved::UnsavedCopy>,
) -> Result<CopyPlan, String> {
    let folder = location.join(name);
    let source_dir = source_file.parent().unwrap_or(Path::new("."));
    let keys_check = data
        .unknown
        .newer_minor_source
        .is_some()
        .then(|| KeysCheck {
            source_file: source_file.to_path_buf(),
            accepted: Vec::new(),
        });
    Ok(CopyPlan {
        source_dir: source_dir.to_path_buf(),
        listed: listed(data)?,
        board: data.pcb_file.as_deref().and_then(inside),
        name: name.to_string(),
        location: location.to_path_buf(),
        project_bytes: copy_bytes(data, name, &folder)?,
        unsaved,
        pictures: Vec::new(),
        open_sheet_pictures: Vec::new(),
        table_pictures: (data.lib_symbols.images())
            .map(|image| (image.file.clone(), image.hash.clone()))
            .collect(),
        i18n: I18n::en_us(),
        keys_check,
    })
}
