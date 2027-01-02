//! The unsaved edits a Save Project As copy takes (Caner, 2026-11-25): each
//! open, edited sheet, board and library document of the project is encoded
//! from memory with the encoder its save uses. Read only: the originals stay
//! unsaved and untouched, and nothing is written here.

use std::path::{Path, PathBuf};

use super::plan::{Listed, OpenSheetPictures, listed};
use crate::app::Signex;
use signex_types::image_asset::PendingImageCopy;
use signex_types::project::ProjectData;
use signex_types::schematic::SchDrawing;

/// One edited document as the copy writes it: its path below the project
/// folder and its bytes.
pub(crate) type UnsavedCopy = (PathBuf, Vec<u8>);

/// The folder below the project a listed library's documents live in: its
/// manifest's folder, or the library itself when it is kept as a folder.
fn library_dirs(items: &[Listed]) -> Vec<PathBuf> {
    items
        .iter()
        .filter_map(|item| match item {
            Listed::Library(rel) => Some(rel.parent().unwrap_or(Path::new("")).to_path_buf()),
            Listed::File(_) => None,
        })
        .collect()
}

fn is_unlisted_document_in(app: &Signex, path: &Path, dir: &Path) -> bool {
    let docs = &app.document_state;
    let is_open = docs.block_diagrams.editors.contains_key(path)
        || docs.output_jobs.contains_key(path)
        || app.notebook_at_path(path).is_some()
        || app.generated_report_at(path).is_some();
    is_open && docs.project_owning(path).is_some_and(|p| p.dir() == dir)
}

fn encode_unlisted(app: &Signex, path: &Path) -> Result<Option<String>, String> {
    let docs = &app.document_state;
    if let Some(id) = app.generated_report_at(path) {
        let report = docs.generated_reports.get(&id);
        return Ok(report.map(|report| report.text.clone()));
    }
    if let Some(editor) = docs.block_diagrams.editors.get(path) {
        if editor.is_read_only() {
            return Ok(None);
        }
        return signex_types::block_diagram::encode_block_diagram(&editor.diagram)
            .map(Some)
            .map_err(|e| e.to_string());
    }
    if let Some(job) = docs.output_jobs.get(path) {
        return signex_types::output_job::encode_output_job(job)
            .map(Some)
            .map_err(|e| e.to_string());
    }
    let notebook = app.notebook_at_path(path);
    let notebook = notebook.and_then(|id| docs.notebooks.get(&id));
    notebook
        .filter(|doc| !doc.is_read_only())
        .and_then(signex_notebook::NotebookDocument::written_text)
        .transpose()
        .map_err(|e| e.to_string())
}

impl Signex {
    /// The open documents of the project in `dir` (holding `data`) with
    /// unsaved edits that the copy takes: listed sheets and boards, and the
    /// symbol and footprint documents of its project libraries, and the block
    /// diagrams, notebook, design report and Export Jobs of its folder.
    pub(crate) fn unsaved_in_copy(&self, data: &ProjectData, dir: &Path) -> Vec<PathBuf> {
        let Ok(items) = listed(data) else {
            return Vec::new();
        };
        let libraries = library_dirs(&items);
        let docs = &self.document_state;
        let primitives = docs
            .symbol_editors
            .keys()
            .chain(docs.footprint_editors.keys());
        let mut out: Vec<PathBuf> = docs
            .stored_dirty_paths()
            .chain(primitives)
            .filter(|path| docs.is_document_dirty(path))
            .filter(|path| {
                let Ok(rel) = path.strip_prefix(dir) else {
                    return false;
                };
                let primitive = docs.symbol_editors.contains_key(path.as_path())
                    || docs.footprint_editors.contains_key(path.as_path());
                if primitive {
                    libraries.iter().any(|lib| rel.starts_with(lib))
                } else {
                    items.contains(&Listed::File(rel.to_path_buf()))
                        || self.is_unlisted_document_in(path, dir)
                }
            })
            .cloned()
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// Whether `path` is an open block diagram, notebook, unsaved design
    /// report or Export Job of the project in `dir` itself (not of one nested
    /// in it), which the project file does not list.
    fn is_unlisted_document_in(&self, path: &Path, dir: &Path) -> bool {
        is_unlisted_document_in(self, path, dir)
    }

    /// The pictures still waiting for their copy into the project (#3275)
    /// that an open sheet of the copy names: the copy writes them into its
    /// own folder, so it holds every picture its sheets show. The waiting
    /// list is not changed; the original still owes them.
    pub(crate) fn pictures_in_copy(&self, data: &ProjectData, dir: &Path) -> Vec<PendingImageCopy> {
        self.image_copies_named_by(&self.open_sheets_in_copy(data, dir))
    }

    /// The pictures each open sheet the copy encodes from memory (`unsaved`)
    /// places, from its engine (#3660): the writer takes them in place of
    /// reading those bytes. A clean open sheet is copied as its file is on
    /// disk, which may have changed since it was loaded, so its pictures are
    /// read from the bytes written, as a closed sheet's are.
    pub(crate) fn open_sheet_pictures(
        &self,
        data: &ProjectData,
        dir: &Path,
        unsaved: &[UnsavedCopy],
    ) -> Vec<OpenSheetPictures> {
        let engines = &self.document_state.engines;
        let open = self.open_sheets_in_copy(data, dir);
        let with_engine = open
            .iter()
            .filter_map(|path| Some((path, engines.get(path)?)));
        with_engine
            .filter_map(|(path, engine)| {
                let rel = path.strip_prefix(dir).ok()?.to_path_buf();
                if !unsaved.iter().any(|(encoded, _)| *encoded == rel) {
                    return None;
                }
                let sheet = engine.document();
                let drawn = sheet.drawings.iter().filter_map(|drawing| match drawing {
                    SchDrawing::Image(image) => Some(image),
                    _ => None,
                });
                // The pictures of its library bodies too (#4367).
                let placed = (drawn.chain(sheet.body_images()))
                    .map(|image| (image.file.clone(), image.hash.clone()))
                    .collect();
                Some((rel, placed))
            })
            .collect()
    }

    /// The open sheets the copy takes, by their paths, sorted.
    fn open_sheets_in_copy(&self, data: &ProjectData, dir: &Path) -> Vec<PathBuf> {
        let Ok(items) = listed(data) else {
            return Vec::new();
        };
        let in_copy = |path: &&PathBuf| {
            let rel = path.strip_prefix(dir);
            rel.is_ok_and(|rel| items.contains(&Listed::File(rel.to_path_buf())))
        };
        let engines = &self.document_state.engines;
        let mut sheets: Vec<PathBuf> = engines.keys().filter(in_copy).cloned().collect();
        sheets.sort();
        sheets
    }

    /// The bytes of each document [`Self::unsaved_in_copy`] lists, encoded as
    /// its save encodes it: a sheet by its engine, a board by its `.snxpcb`
    /// writer, a symbol or footprint document by its container writer (whole,
    /// as the editor holds it). A document opened read-only from a newer
    /// minor is left to its bytes on disk. Refused when one does not encode.
    pub(crate) fn unsaved_copies(
        &self,
        data: &ProjectData,
        dir: &Path,
    ) -> Result<Vec<UnsavedCopy>, String> {
        let mut out = Vec::new();
        for path in self.unsaved_in_copy(data, dir) {
            let Ok(rel) = path.strip_prefix(dir) else {
                continue;
            };
            if let Some(bytes) = self.encode_unsaved(&path)? {
                out.push((rel.to_path_buf(), bytes));
            }
        }
        Ok(out)
    }

    /// The document at `path` encoded from memory; `None` when it is kept as
    /// on disk.
    fn encode_unsaved(&self, path: &Path) -> Result<Option<Vec<u8>>, String> {
        let docs = &self.document_state;
        let failed =
            |e: &dyn std::fmt::Display| format!("could not encode {}: {e}", path.display());
        if let Some(engine) = docs.engines.get(path) {
            if engine.document().is_read_only() {
                return Ok(None);
            }
            let measure = crate::schematic_runtime::text_width::live_extent_measure();
            let text = engine
                .serialize_with_extents(measure)
                .map_err(|e| failed(&e))?;
            return Ok(Some(text.into_bytes()));
        }
        if docs.holds_pcb(path) {
            let Some(board) = docs.pcb_board(path) else {
                return Err(format!(
                    "{} could not be re-read after a History restore; close and reopen the tab",
                    path.display()
                ));
            };
            if board.unknown.newer_minor_source.is_some() {
                return Ok(None);
            }
            let text = signex_types::format::SnxPcb::new(board.clone())
                .write_string()
                .map_err(|e| failed(&e))?;
            return Ok(Some(text.into_bytes()));
        }
        let now = chrono::Utc::now();
        if let Some(editor) = docs.symbol_editors.get(path) {
            // Opened repaired: copied as it is on disk, like a newer-minor
            // sheet; only the person's Save writes the repair (#3129).
            if editor.draft.is_read_only() {
                return Ok(None);
            }
            let mut file = editor.draft.file.clone();
            let changed = file.changed_since(&editor.draft.baseline);
            for symbol in &mut file.symbols {
                if changed.contains(&symbol.uuid) {
                    symbol.updated = now;
                }
            }
            if !changed.is_empty() {
                file.updated = now;
            }
            let text = file.to_toml_string().map_err(|e| failed(&e))?;
            return Ok(Some(text.into_bytes()));
        }
        if let Some(editor) = docs.footprint_editors.get(path) {
            let mut file = editor.draft.file.clone();
            // The canvas pads are authoritative, as in the editor's save.
            let active = editor
                .draft
                .active_idx
                .min(file.footprints.len().saturating_sub(1));
            if let Some(footprint) = file.footprints.get_mut(active) {
                crate::app::FootprintContent::sync_pads_to_primitive(
                    &editor.draft.content,
                    footprint,
                );
            }
            let changed = file.changed_since(&editor.draft.baseline);
            let is_changed = file.is_changed_since(&editor.draft.baseline);
            for footprint in &mut file.footprints {
                if changed.contains(&footprint.uuid) {
                    footprint.updated = now;
                }
            }
            if is_changed {
                file.updated = now;
            }
            let text = file.to_toml_string().map_err(|e| failed(&e))?;
            return Ok(Some(text.into_bytes()));
        }
        let text = self.encode_unlisted(path).map_err(|why| failed(&why))?;
        Ok(text.map(String::into_bytes))
    }

    /// The open block diagram, notebook, unsaved design report or Export Job
    /// at `path` as its save writes it; `None` for one read-only from a newer
    /// minor.
    fn encode_unlisted(&self, path: &Path) -> Result<Option<String>, String> {
        encode_unlisted(self, path)
    }
}
