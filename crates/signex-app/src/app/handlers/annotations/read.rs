//! Reading the project's notebook files and finding the design's parts, on
//! a worker.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_notebook::{NOTEBOOK_DIR, NOTEBOOK_EXTENSION};

use super::placed::read_placed;
use super::{DesignInputs, ScanInputs};
use crate::app::notebook_references;
use crate::app::project_sheets::{self, ProjectSheetSet};
use crate::app::sheet_hierarchy::build_sheet_hierarchy;
use crate::panels::annotations::{
    FileReadError, NotebookFile, NotebookScan, PartIndex, PartPlace, PlacedRead,
};

/// Read every notebook file of the project and find the design's parts.
/// Blocking: runs on a worker.
pub(crate) fn scan_notebooks(inputs: &ScanInputs) -> Result<NotebookScan, String> {
    let set = assemble_design(inputs);
    scan_against(inputs, set.as_ref())
}

/// [`scan_notebooks`] and the notes placed on the design's sheets and
/// boards (#2679), the sheets read once for both. Blocking: runs on a
/// worker, for the panel.
pub(super) fn scan_with_placed(inputs: &ScanInputs) -> (Result<NotebookScan, String>, PlacedRead) {
    let set = assemble_design(inputs);
    let placed = read_placed(set.as_ref(), &inputs.boards, inputs.confine.as_ref());
    (scan_against(inputs, set.as_ref()), placed)
}

/// The notebook files, the parts of the design `set` and the references
/// resolved against it.
fn scan_against(
    inputs: &ScanInputs,
    set: Option<&ProjectSheetSet>,
) -> Result<NotebookScan, String> {
    let (scan, texts) = read_notebook_texts(&inputs.project_dir, inputs.confine.as_ref())?;
    let parts = inputs
        .design
        .as_ref()
        .zip(set)
        .and_then(|(design, set)| part_index(design, set));
    // Only a design read whole resolves references: a part on a sheet that
    // could not be read would wrongly read as deleted.
    let channel_format = (inputs.design.as_ref()).and_then(|design| design.channel_format.clone());
    let design = parts
        .as_ref()
        .and(set)
        .and_then(|set| notebook_references::read_design(set, &inputs.project_dir))
        .map(|design| match channel_format {
            Some(format) => design.with_channel_format(format),
            None => design,
        })
        .map(Arc::new);
    let references = design
        .as_deref()
        .map(|design| notebook_references::file_references(&scan.files, &texts, design))
        .unwrap_or_default();
    Ok(NotebookScan {
        parts,
        design,
        references,
        ..scan
    })
}

/// Read every `.snxnbk` file under the project's `notebook/` folder, its
/// chapter subfolders included (mockup row 195: one notebook that includes
/// chapter files), sorted by path. No parts are looked up. Blocking: runs
/// on a worker, for the panel and for `list_annotations`. With `confine`
/// (the project folder, for a headless or agent run) a file is read only
/// when it is a regular file inside it, reached through no link out of it,
/// and no larger than the headless cap (#3080).
pub(crate) fn read_notebook_files(
    project_dir: &Path,
    confine: Option<&crate::app::document_ids::ConfineRoots>,
) -> Result<NotebookScan, String> {
    read_notebook_texts(project_dir, confine).map(|(scan, _texts)| scan)
}

/// [`read_notebook_files`] and the text of each file, `None` where it
/// could not be read.
fn read_notebook_texts(
    project_dir: &Path,
    confine: Option<&crate::app::document_ids::ConfineRoots>,
) -> Result<(NotebookScan, Vec<Option<String>>), String> {
    let folder = project_dir.join(NOTEBOOK_DIR);
    // A `notebook` folder linked out of the project is not even listed: the
    // names in it are not the project's (#3080).
    if let Some(roots) = confine {
        crate::app::document_ids::inside_roots(roots, &folder)?;
    }
    let entries = match std::fs::read_dir(&folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok((NotebookScan::default(), Vec::new()));
        }
        Err(e) => return Err(e.to_string()),
    };
    // An entry that cannot be listed is said in Messages, never dropped.
    let (mut paths, mut unlisted) = (Vec::new(), Vec::new());
    let mut pending = vec![entries];
    while let Some(entries) = pending.pop() {
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    unlisted.push(e.to_string());
                    continue;
                }
            };
            let path = entry.path();
            // The entry's own type: a link to a folder is not followed.
            let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
            // The generated design report copies the notebook's decisions:
            // its blocks are not read again, so none counts twice (#3021).
            if is_dir && path == folder.join(signex_notebook::generate::GENERATED_DIR) {
                continue;
            }
            if is_dir {
                match std::fs::read_dir(&path) {
                    Ok(inner) => pending.push(inner),
                    Err(e) => unlisted.push(format!("{}: {e}", path.display())),
                }
                continue;
            }
            let notebook = path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case(NOTEBOOK_EXTENSION));
            if notebook && path.is_file() {
                paths.push(path);
            }
        }
    }
    paths.sort();
    let (files, texts): (Vec<NotebookFile>, Vec<Option<String>>) = paths
        .into_iter()
        .map(|path| read_notebook(&folder, path, confine))
        .unzip();
    let scan = NotebookScan {
        folder_found: true,
        files,
        unlisted,
        ..NotebookScan::default()
    };
    Ok((scan, texts))
}

fn read_notebook(
    folder: &Path,
    path: PathBuf,
    confine: Option<&crate::app::document_ids::ConfineRoots>,
) -> (NotebookFile, Option<String>) {
    let inside: Vec<String> = path
        .strip_prefix(folder)
        .unwrap_or(&path)
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    let label = format!("{NOTEBOOK_DIR}/{}", inside.join("/"));
    let text = crate::app::notebook_project::read_notebook_file(confine, &path)
        .map_err(|e| FileReadError::Io(e.to_string()))
        .and_then(|bytes| String::from_utf8(bytes).map_err(|_| FileReadError::NotUtf8));
    let (annotations, problems, read_error, text) = match text {
        Ok(text) => {
            let (annotations, problems) = signex_notebook::scan(&text);
            (annotations, problems, None, Some(text))
        }
        Err(why) => (Vec::new(), Vec::new(), Some(why), None),
    };
    let file = NotebookFile {
        path,
        label,
        annotations,
        problems,
        read_error,
    };
    (file, text)
}

/// The project's sheets, open ones with their unsaved edits; `None` without
/// a sheet. A headless or agent read takes a sheet from disk only inside the
/// project (#3080), decided on the opened file (#3443); one it may not read
/// is unreadable, and then no part is looked up.
fn assemble_design(inputs: &ScanInputs) -> Option<ProjectSheetSet> {
    let design: &DesignInputs = inputs.design.as_ref()?;
    let confine = inputs.confine.as_ref();
    let open = crate::app::document_ids::open_sheets_inside(&design.open, confine);
    Some(project_sheets::assemble_project_sheets_confined_from(
        &open,
        &design.pages,
        &design.root,
        design.fold,
        confine,
    ))
}

/// Every designator of the design and where its part is. `None` when a sheet
/// could not be read or is missing: a part there would wrongly read as gone.
fn part_index(design: &DesignInputs, set: &ProjectSheetSet) -> Option<PartIndex> {
    if !set.unreadable.is_empty() || !set.absent.is_empty() {
        return None;
    }
    let hierarchy = build_sheet_hierarchy(
        &set.sheets,
        &set.unreadable,
        &design.root,
        &set.pages_outside_the_hierarchy,
        design.fold,
    );
    let mut paths: Vec<&PathBuf> = set.sheets.keys().collect();
    paths.sort();
    let mut parts = PartIndex::new();
    for path in paths {
        let placements = hierarchy.designator_scope(path).placements;
        for symbol in set.sheets[path]
            .symbols
            .iter()
            .filter(|s| !s.reference.is_empty())
        {
            let place = |placement| PartPlace {
                sheet: path.clone(),
                symbol: symbol.uuid,
                placement,
            };
            for placement in &placements {
                let designator = symbol.designator_in(placement).to_string();
                parts
                    .entry(designator)
                    .or_insert_with(|| place(Some(placement.clone())));
            }
            parts
                .entry(symbol.reference.clone())
                .or_insert_with(|| place(None));
        }
    }
    Some(parts)
}
