//! The sheet frame templates a PDF draws with, and `erc` checks the layout
//! against (#3665): the project's own `.snxsht` files, read through the
//! port, then the built-ins.
//!
//! The GUI's `TemplateSet` reads the same `templates/frames` folder of the
//! project and of every open library. A headless run has no open libraries,
//! so only the project's folder is read (see the gaps in `pdf.rs`). Which
//! files qualify, how one reads and which template a sheet draws with are
//! `signex_output::template::frame_set`'s.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_output::template::{FrameSet, frame_file_stem, template_from_bytes};
use signex_types::reuse::ReuseKind;
use signex_types::schematic::SchematicSheet;

use crate::files::{FileError, MAX_FILE_BYTES, ProjectFiles};

/// The templates in `<project dir>/templates/frames`, read only when a sheet
/// names a template at all. A file that cannot be used is a note and never
/// stops the others; the first file of an id wins. `label` leads the notes
/// (`PDF`, `ERC`).
pub(crate) fn read_project_frames(
    files: &dyn ProjectFiles,
    dir: &Path,
    sheets: &HashMap<PathBuf, SchematicSheet>,
    label: &str,
    notes: &mut Vec<String>,
) -> FrameSet {
    let mut frames = FrameSet::default();
    if !sheets.values().any(|sheet| sheet.page_template.is_some()) {
        return frames;
    }
    let folder = ReuseKind::FrameTemplate.folder(dir);
    let entries = match files.list(&folder) {
        Ok(entries) => entries,
        Err(FileError::NotFound) => return frames,
        Err(why) => {
            notes.push(format!(
                "{label}: frame templates in {} cannot be listed: {why}",
                folder.display()
            ));
            return frames;
        }
    };
    for (path, stem) in entries
        .iter()
        .filter_map(|entry| frame_file_stem(entry).map(|stem| (entry.as_path(), stem)))
    {
        match read_template(files, path, stem) {
            Ok(Some(template)) => {
                if let Err(duplicate) = frames.add(template) {
                    notes.push(format!(
                        "{label}: frame template {} has the id `{}` of an earlier file and is not used",
                        path.display(),
                        duplicate.id.0
                    ));
                }
            }
            Ok(None) => {}
            Err(why) => notes.push(format!(
                "{label}: frame template {} cannot be used: {why}",
                path.display()
            )),
        }
    }
    frames
}

/// The template in `path`, its id the file's own or else `stem`; `None` when
/// the file went away since it was listed.
fn read_template(
    files: &dyn ProjectFiles,
    path: &Path,
    stem: &str,
) -> Result<Option<signex_output::template::Template>, String> {
    let bytes = match files.read_capped(path, MAX_FILE_BYTES) {
        Ok(bytes) => bytes,
        Err(FileError::NotFound) => return Ok(None),
        Err(why) => return Err(why.to_string()),
    };
    template_from_bytes(bytes, stem).map(Some)
}
