//! The pictures a Save Project As copy takes (#3275, #3660): every picture
//! file a sheet of the copy places, at the path the sheet names, never a
//! free name. A picture still waiting for its copy into the project comes
//! from memory; any other is read from the original project folder by
//! `images::read::read_placed_image`, which refuses a path out of the
//! project or through a link out of it, reads regular files only up to the
//! image cap, and checks the content is what the sheet placed. A picture it
//! cannot read is left out and said in Messages, as the original draws it
//! as missing too; the copy goes on. The writes go through `write`.

use std::path::{Path, PathBuf};

use signex_types::format::SnxSchematic;
use signex_types::image_asset::{ImageReadError, ImageRefusal, PendingImageCopy};
use signex_types::schematic::SchDrawing;

use super::plan::Listed;
use super::unsaved::UnsavedCopy;
use super::write::CopyFile;
use crate::app::file_extension::has_extension;
use crate::app::images::read::read_placed_image;

/// The pictures the copy's sheets place, noted as their bytes are written.
pub(super) struct PlacedPictures {
    /// The copy's sheets, below the project folder.
    sheets: Vec<PathBuf>,
    /// `(file, hash)` of each placed picture, once.
    placed: Vec<(String, String)>,
}

impl PlacedPictures {
    /// Note the pictures of the sheets `listed` holds.
    pub(super) fn of(listed: &[Listed]) -> Self {
        let sheets = listed
            .iter()
            .filter_map(|item| match item {
                Listed::File(rel) if has_extension(rel, "snxsch") => Some(rel.clone()),
                _ => None,
            })
            .collect();
        Self {
            sheets,
            placed: Vec::new(),
        }
    }

    /// The copy's file `rel` is written as `bytes`: when it is one of its
    /// sheets, note the pictures it places. Bytes that do not read as a
    /// sheet place none.
    pub(super) fn note(&mut self, rel: &Path, bytes: &[u8]) {
        if !self.sheets.iter().any(|sheet| sheet == rel) {
            return;
        }
        let Ok(text) = std::str::from_utf8(bytes) else {
            return;
        };
        let Ok(file) = SnxSchematic::parse(text) else {
            return;
        };
        for drawing in &file.sheet.drawings {
            if let SchDrawing::Image(image) = drawing {
                let key = (image.file.clone(), image.hash.clone());
                if !self.placed.contains(&key) {
                    self.placed.push(key);
                }
            }
        }
    }

    /// The picture files of the copy with their bytes: the `waiting` ones
    /// as they wait, then every other placed one read from `source`. A path
    /// the copy already writes (`files`, or a waiting picture) is not
    /// written twice. Blocking.
    pub(super) fn read(
        self,
        source: &Path,
        waiting: &[PendingImageCopy],
        files: &[CopyFile],
    ) -> Vec<UnsavedCopy> {
        let mut out: Vec<UnsavedCopy> = Vec::new();
        for copy in waiting {
            match path_in_copy(&copy.file) {
                Ok(rel) if is_free(&rel, files, &out) => out.push((rel, copy.bytes.to_vec())),
                Ok(_) => {}
                Err(refusal) => left_out(&copy.file, &refusal.to_string()),
            }
        }
        for (file, hash) in &self.placed {
            let rel = match path_in_copy(file) {
                Ok(rel) => rel,
                Err(refusal) => {
                    left_out(file, &refusal.to_string());
                    continue;
                }
            };
            if !is_free(&rel, files, &out) {
                continue;
            }
            match read_placed_image(source, file, hash) {
                Ok((_, bytes)) => out.push((rel, bytes.to_vec())),
                Err(error) => left_out(file, &read_error_text(&error)),
            }
        }
        out
    }
}

/// The project path `file` as a path below the copy's folder.
fn path_in_copy(file: &str) -> Result<PathBuf, ImageRefusal> {
    signex_types::image_asset::checked_asset_path(file).map(|path| path.split('/').collect())
}

/// Whether nothing else of the copy is written at `rel`.
fn is_free(rel: &Path, files: &[CopyFile], pictures: &[UnsavedCopy]) -> bool {
    let in_files = files.iter().any(|(_, known)| known == rel);
    !in_files && !pictures.iter().any(|(known, _)| known == rel)
}

/// Say in Messages that the picture `file` is not in the copy, and why.
fn left_out(file: &str, why: &str) {
    crate::diagnostics::log_warning(format!(
        "Save Project As: the picture {file} was not copied: {why}"
    ));
}

/// Why a placed picture could not be read, for Messages.
fn read_error_text(error: &ImageReadError) -> String {
    match error {
        ImageReadError::Refused(refusal) => refusal.to_string(),
        ImageReadError::Unreadable(reason) => reason.clone(),
        ImageReadError::Changed => "the file holds other content than the sheet placed".into(),
    }
}
