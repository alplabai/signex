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
    read_frames_checked(files, dir, sheets, label, notes).frames
}

/// The project's frame templates, and what of them could not be read. The
/// app finds a template by the id inside its file, and a project file can
/// replace a built-in of the same id, so any file that is not read may be the
/// frame a sheet names.
#[derive(Debug, Default)]
pub(crate) struct ProjectFrames {
    pub(crate) frames: FrameSet,
    /// The template files that could not be used.
    pub(crate) unread_files: Vec<PathBuf>,
    /// The folder is there and cannot be listed: any file may be missing.
    pub(crate) listing_failed: bool,
}

impl ProjectFrames {
    /// Whether a sheet that names a template may be drawn on a frame that is
    /// not the design's.
    pub(crate) fn is_unsure(&self) -> bool {
        self.listing_failed || !self.unread_files.is_empty()
    }
}

/// [`read_project_frames`], with what could not be read.
pub(crate) fn read_frames_checked(
    files: &dyn ProjectFiles,
    dir: &Path,
    sheets: &HashMap<PathBuf, SchematicSheet>,
    label: &str,
    notes: &mut Vec<String>,
) -> ProjectFrames {
    let mut read = ProjectFrames::default();
    if !sheets.values().any(|sheet| sheet.page_template.is_some()) {
        return read;
    }
    let folder = ReuseKind::FrameTemplate.folder(dir);
    let entries = match files.list(&folder) {
        Ok(entries) => entries,
        Err(FileError::NotFound) => return read,
        Err(why) => {
            notes.push(format!(
                "{label}: frame templates in {} cannot be listed: {why}",
                folder.display()
            ));
            read.listing_failed = true;
            return read;
        }
    };
    for (path, stem) in entries
        .iter()
        .filter_map(|entry| frame_file_stem(entry).map(|stem| (entry.as_path(), stem)))
    {
        match read_template(files, path, stem) {
            Ok(Some(template)) => {
                if let Err(duplicate) = read.frames.add(template) {
                    notes.push(format!(
                        "{label}: frame template {} has the id `{}` of an earlier file and is not used",
                        path.display(),
                        duplicate.id.0
                    ));
                }
            }
            Ok(None) => {}
            Err(why) => {
                notes.push(format!(
                    "{label}: frame template {} cannot be used: {why}",
                    path.display()
                ));
                read.unread_files.push(path.to_path_buf());
            }
        }
    }
    read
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
