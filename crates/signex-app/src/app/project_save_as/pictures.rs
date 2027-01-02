//! The pictures a Save Project As copy takes (#3275, #3660): every picture
//! file a sheet of the copy places, at the path the sheet names, never a
//! free name, and every picture of a library body a sheet or the project's
//! table holds (#4367). An open sheet gives its pictures from its engine;
//! any other sheet is read as the copy writes it, and one that does not
//! read is named in Messages. A picture still waiting for its copy into the
//! project comes from memory; any other is read from the original project
//! folder by `images::read::read_placed_image`, which refuses a path out of the
//! project or through a link out of it, reads regular files only up to the
//! image cap, and checks the content is what the sheet placed. A picture it
//! cannot read is left out and said in Messages, as the original draws it
//! as missing too; the copy goes on. The writes go through `write`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_i18n::{I18n, ids, t};
use signex_types::format::SnxSchematic;
use signex_types::image_asset::{ImageRefusal, PendingImageCopy};
use signex_types::listed_files::may_read_as_sheet;
use signex_types::schematic::SchDrawing;

use super::plan::{Listed, OpenSheetPictures};
use super::unsaved::UnsavedCopy;
use super::write::CopyFile;
use crate::app::images::read::read_placed_image;
use crate::app::images::{read_error_text, refusal_text};

/// The pictures the copy's sheets place, noted as their bytes are written.
pub(super) struct PlacedPictures {
    /// The copy's sheets not open in an engine, below the project folder:
    /// their pictures are read from the bytes the copy writes.
    sheets: Vec<PathBuf>,
    /// `(file, hash)` of each placed picture, once.
    placed: Vec<(String, String)>,
    /// The language the Messages lines are worded in.
    i18n: Arc<I18n>,
}

impl PlacedPictures {
    /// The pictures of the sheets `listed` holds, every file but the `board`:
    /// those of the `open` ones now, the others as their bytes are noted; and
    /// those of the bodies of the project's table (`table`, #4367).
    pub(super) fn of(
        listed: &[Listed],
        board: Option<&Path>,
        open: &[OpenSheetPictures],
        table: &[(String, String)],
        i18n: Arc<I18n>,
    ) -> Self {
        let is_open = |rel: &PathBuf| open.iter().any(|(sheet, _)| sheet == rel);
        let sheets = listed
            .iter()
            .filter_map(|item| match item {
                Listed::File(rel) if board != Some(rel.as_path()) => Some(rel.clone()),
                _ => None,
            })
            .filter(|rel| !is_open(rel))
            .collect();
        let mut pictures = Self {
            sheets,
            placed: Vec::new(),
            i18n,
        };
        for key in open.iter().flat_map(|(_, placed)| placed).chain(table) {
            pictures.place(key.clone());
        }
        pictures
    }

    fn place(&mut self, key: (String, String)) {
        if !self.placed.contains(&key) {
            self.placed.push(key);
        }
    }

    /// The copy's file `rel` is written as `bytes`: when it is one of its
    /// sheets, note the pictures it places. A sheet whose bytes do not read as
    /// one, or whose name is no sheet's, is named in Messages: the pictures it
    /// places are not known.
    pub(super) fn note(&mut self, rel: &Path, bytes: &[u8]) {
        if !self.sheets.iter().any(|sheet| sheet == rel) {
            return;
        }
        let parsed = may_read_as_sheet(rel)
            .ok()
            .and_then(|()| std::str::from_utf8(bytes).ok())
            .and_then(|text| SnxSchematic::parse(text).ok());
        let Some(file) = parsed else {
            let sheet = rel.display().to_string();
            let id = ids::DIALOG_SAVE_PROJECT_AS_SHEET_NOT_READ;
            let line = t!(self.i18n, id, "sheet" => sheet);
            crate::diagnostics::log_worded_warning(line.into_string());
            return;
        };
        let drawn = (file.sheet.drawings.iter()).filter_map(|drawing| match drawing {
            SchDrawing::Image(image) => Some(image),
            _ => None,
        });
        // The pictures of the library bodies the sheet embeds (#4367).
        for image in drawn.chain(file.sheet.body_images()) {
            self.place((image.file.clone(), image.hash.clone()));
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
                Err(refusal) => self.left_out(&copy.file, &refusal_text(&self.i18n, &refusal)),
            }
        }
        for (file, hash) in &self.placed {
            let rel = match path_in_copy(file) {
                Ok(rel) => rel,
                Err(refusal) => {
                    self.left_out(file, &refusal_text(&self.i18n, &refusal));
                    continue;
                }
            };
            if !is_free(&rel, files, &out) {
                continue;
            }
            match read_placed_image(source, file, hash) {
                Ok((_, bytes)) => out.push((rel, bytes.to_vec())),
                Err(error) => self.left_out(file, &read_error_text(&self.i18n, &error)),
            }
        }
        out
    }

    /// Say in Messages that the picture `file` is not in the copy, and why.
    fn left_out(&self, file: &str, why: &str) {
        let id = ids::DIALOG_SAVE_PROJECT_AS_PICTURE_LEFT_OUT;
        let line = t!(self.i18n, id, "file" => file, "why" => why);
        crate::diagnostics::log_worded_warning(line.into_string());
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
