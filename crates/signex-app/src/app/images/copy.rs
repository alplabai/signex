//! The copy into the project on save (#1116, mockup row 204): a picked file
//! from outside the project is written to `assets/images/` when a sheet that
//! places it is saved, and nothing is written before that.
//!
//! A waiting copy is keyed by what it writes (`root`, `file`, `hash`), never
//! by the sheet it was picked on, so a cut and paste to another sheet, a
//! rename or a Save As into another folder still writes it (#3249). It stays
//! waiting until it lands: a copy that fails keeps its bytes, holds the
//! sheets that name it dirty and runs again on the next save. The copies run
//! before the sheet's write, inside the save the quit waits for, and a sheet
//! that still owes one is not marked clean. A file already there with other
//! content is never replaced; the copy takes a free name and the images
//! follow it. Rules: docs/SCHEMATIC_IMAGES.md, "Copy on save".

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use iced::Task;
use signex_engine::Command;
use signex_i18n::{ids, t};
use signex_types::image_asset::PendingImageCopy;
use signex_types::schematic::{SchDrawing, SchematicSheet};

use super::ImagesMsg;
use super::read::{CopyFailure, CopyLanded, write_image_copy};
use crate::app::sheet_write::SheetWrite;
use crate::app::{Message, Signex, UndoGroupKind};

/// What one copy came to.
pub(crate) type CopyResult = Result<CopyLanded, CopyFailure>;

/// Write each copy, blocking: run it off the UI thread.
pub(crate) fn write_image_copies(
    copies: Vec<PendingImageCopy>,
) -> Vec<(PendingImageCopy, CopyResult)> {
    copies
        .into_iter()
        .map(|copy| {
            let result = write_image_copy(&copy);
            (copy, result)
        })
        .collect()
}

/// `(file, hash)` of every image of `sheet`.
fn named_images(sheet: &SchematicSheet) -> HashSet<(&str, &str)> {
    sheet
        .drawings
        .iter()
        .filter_map(|d| match d {
            SchDrawing::Image(image) => Some((image.file.as_str(), image.hash.as_str())),
            _ => None,
        })
        .collect()
}

/// The commands that point the images of `sheet` naming `(from, hash)` at
/// `to`; the box, the pixels and every other field stay.
fn follow_commands(sheet: &SchematicSheet, from: &str, hash: &str, to: &str) -> Vec<Command> {
    sheet
        .drawings
        .iter()
        .filter_map(|d| match d {
            SchDrawing::Image(image) if image.file == from && image.hash == hash => {
                let mut moved = image.clone();
                moved.file = to.to_string();
                Some(Command::UpdateSchDrawing {
                    drawing: SchDrawing::Image(moved),
                })
            }
            _ => None,
        })
        .collect()
}

impl Signex {
    /// The copies a save of the sheet at `source` to `target` makes: every
    /// waiting pick whose path and content an image of the sheet names,
    /// written under `target`'s project (its folder for a loose sheet). The
    /// waiting list is not changed: a copy leaves it only once it landed.
    pub(crate) fn image_copies_for_save(
        &self,
        source: &Path,
        target: &Path,
    ) -> Vec<PendingImageCopy> {
        let Some(engine) = self.document_state.engines.get(source) else {
            return Vec::new();
        };
        let named = named_images(engine.document());
        let root = self.image_root(target);
        let mut out: Vec<PendingImageCopy> = Vec::new();
        for copy in &self.document_state.image_copies {
            if !named.contains(&(copy.file.as_str(), copy.hash.as_str())) {
                continue;
            }
            if out.iter().any(|c| c.writes(&root, &copy.file, &copy.hash)) {
                continue;
            }
            out.push(PendingImageCopy {
                root: root.clone(),
                ..copy.clone()
            });
        }
        out
    }

    /// Start the copies a save of `source` to `target` makes, off the UI
    /// thread. The caller runs it before the sheet's write, so the results
    /// are in before the write's completion decides whether the sheet is
    /// clean, and the write's slot holds the quit until they landed.
    pub(crate) fn begin_image_copies(&self, source: &Path, target: &Path) -> Task<Message> {
        let copies = self.image_copies_for_save(source, target);
        if copies.is_empty() {
            return Task::none();
        }
        let held = copies.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || write_image_copies(copies))
                    .await
                    .unwrap_or_else(|error| {
                        // The writer stopped: every copy waits for the next save.
                        held.into_iter()
                            .map(|copy| (copy, Err(CopyFailure::Io(error.to_string()))))
                            .collect()
                    })
            },
            |results| ImagesMsg::CopiesWritten(results).into(),
        )
    }

    /// The copies a save of `path` makes, written now on the calling
    /// thread: for a save that already blocks (Exclude from Project's Save).
    pub(crate) fn write_image_copies_blocking(&mut self, path: &Path) {
        let copies = self.image_copies_for_save(path, path);
        if !copies.is_empty() {
            let results = write_image_copies(copies);
            self.image_copies_written(results);
        }
    }

    /// Whether the open sheet at `path` shows a picture whose copy into its
    /// project has not landed: until it has, the sheet is unsaved work.
    pub(crate) fn sheet_owes_image_copy(&self, path: &Path) -> bool {
        let docs = &self.document_state;
        if docs.image_copies.is_empty() {
            return false;
        }
        let Some(engine) = docs.engines.get(path) else {
            return false;
        };
        let named = named_images(engine.document());
        let root = self.image_root(path);
        docs.image_copies.iter().any(|copy| {
            copy.root == root && named.contains(&(copy.file.as_str(), copy.hash.as_str()))
        })
    }

    /// A write of the sheet at `path` landed: while a picture it shows
    /// still owes its copy, the sheet stays unsaved, so the close and quit
    /// gates keep it and ask (#3249).
    pub(crate) fn keep_unsaved_while_copy_owed(&mut self, path: &Path) {
        if self.sheet_owes_image_copy(path) {
            self.document_state.mark_document_dirty_display_only(path);
        }
    }

    /// The copies landed: say each in the Messages panel, take a landed one
    /// off the waiting list, point the images at a renamed one, and keep a
    /// failed one waiting with the sheets that name it dirty.
    pub(super) fn image_copies_written(&mut self, results: Vec<(PendingImageCopy, CopyResult)>) {
        let mut written = false;
        for (copy, result) in results {
            let i18n = &self.ui_state.i18n;
            let file = copy.file.as_str();
            match result {
                Ok(CopyLanded::Written) => {
                    written = true;
                    crate::diagnostics::log_info(
                        t!(i18n, ids::IMAGES_COPIED, "file" => file).into_string(),
                    );
                    self.forget_image_copy(&copy);
                }
                Ok(CopyLanded::Renamed(to)) => {
                    written = true;
                    crate::diagnostics::log_warning(
                        t!(i18n, ids::IMAGES_COPY_RENAMED, "file" => file, "to" => to.as_str())
                            .into_string(),
                    );
                    self.images_follow_copy(copy, &to);
                }
                Err(failure) => {
                    let line = match &failure {
                        CopyFailure::Exists(taken) => {
                            t!(i18n, ids::IMAGES_COPY_EXISTS, "file" => taken.as_str())
                        }
                        CopyFailure::Refused(refusal) => {
                            let error = super::refusal_text(i18n, refusal);
                            t!(i18n, ids::IMAGES_COPY_FAILED, "file" => file, "error" => error)
                        }
                        CopyFailure::Io(error) => {
                            t!(i18n, ids::IMAGES_COPY_FAILED, "file" => file, "error" => error.as_str())
                        }
                    };
                    crate::diagnostics::log_warning(line.into_string());
                    self.keep_image_copy_owed(copy);
                }
            }
        }
        if written {
            self.ui_state.image_cache.retry_missing();
        }
    }

    /// Take the copy that landed off the waiting list.
    fn forget_image_copy(&mut self, landed: &PendingImageCopy) {
        self.document_state
            .image_copies
            .retain(|copy| !copy.writes(&landed.root, &landed.file, &landed.hash));
    }

    /// The open sheets of `root` whose images name `(file, hash)`.
    fn sheets_naming(&self, root: &Path, file: &str, hash: &str) -> Vec<PathBuf> {
        let mut paths: Vec<PathBuf> = self
            .document_state
            .engines
            .iter()
            .filter(|(_, engine)| named_images(engine.document()).contains(&(file, hash)))
            .map(|(path, _)| path.clone())
            .filter(|path| self.image_root(path) == root)
            .collect();
        paths.sort();
        paths
    }

    /// A copy is still owed: keep its bytes waiting and the sheets that name
    /// it dirty, so the quit and close prompts ask before they are lost.
    fn keep_image_copy_owed(&mut self, copy: PendingImageCopy) {
        for path in self.sheets_naming(&copy.root, &copy.file, &copy.hash) {
            self.document_state.mark_document_dirty(&path);
        }
        let docs = &mut self.document_state;
        if !docs
            .image_copies
            .iter()
            .any(|c| c.writes(&copy.root, &copy.file, &copy.hash))
        {
            docs.image_copies.push(copy);
        }
    }

    /// The copy went to `to` because another file held its path: point the
    /// open sheets' images at it as one undo step. The changed sheets are
    /// dirty, so the next save writes the new path.
    fn images_follow_copy(&mut self, copy: PendingImageCopy, to: &str) {
        let sheets = self.sheets_naming(&copy.root, &copy.file, &copy.hash);
        if sheets.is_empty() {
            self.forget_image_copy(&copy);
            return;
        }
        let edits: BTreeMap<PathBuf, ()> = sheets.into_iter().map(|path| (path, ())).collect();
        let loaded: HashMap<PathBuf, SchematicSheet> = HashMap::new();
        let write = SheetWrite {
            label: "image_copy_renamed",
            outcome: "relinked",
            kind: UndoGroupKind::ImageRelink,
            loaded: &loaded,
        };
        let (from, hash) = (copy.file.clone(), copy.hash.clone());
        let to_file = to.to_string();
        let followed = self.write_sheets_as_group(&write, edits, move |sheet, _| {
            follow_commands(sheet, &from, &hash, &to_file)
        });
        match followed {
            Ok(_) => self.forget_image_copy(&copy),
            Err(refusal) => {
                let reason = super::relink::refusal_text(refusal);
                crate::diagnostics::log_warning(
                    t!(self.ui_state.i18n, ids::IMAGES_RELINK_FAILED, "reason" => reason)
                        .into_string(),
                );
                // The next save finds the renamed file and tries again.
                self.keep_image_copy_owed(copy);
            }
        }
    }
}
