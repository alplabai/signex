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
//! content is never replaced; the copy takes a free name and the sheet
//! images follow it. A picture a library body names (#4367) never takes a
//! free name: rewriting the body would make it another version than its
//! library's, so the copy is refused and stays owed. Rules:
//! docs/SCHEMATIC_IMAGES.md, "Copy on save".

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use iced::Task;
use signex_engine::Command;
use signex_i18n::{ids, t};
use signex_types::image_asset::PendingImageCopy;
use signex_types::schematic::{SchDrawing, SchematicSheet};

use super::ImagesMsg;
use super::read::{CopyFailure, CopyLanded, write_image_copy, write_image_copy_at_its_path};
use super::reencode::Reencoded;
use crate::app::sheet_write::SheetWrite;
use crate::app::state::StepLease;
use crate::app::state::owed_pictures::{AfterCopy, BodyPictures, CopyEnd, SavedSheet, after_copy};
use crate::app::{Message, Signex, UndoGroupKind};
use crate::extension::EditKind;

/// What one copy came to.
pub(crate) type CopyResult = Result<CopyLanded, CopyFailure>;

/// The save a batch of copies ran for. The copies land before the write, so
/// the sheet's engine is still keyed at `source`; a Save As then moves it to
/// `target`, whose project the copies were written into.
#[derive(Debug, Clone)]
pub struct CopiesFor {
    pub source: PathBuf,
    pub target: PathBuf,
}

/// Write each copy, blocking: run it off the UI thread.
#[cfg(test)]
pub(crate) fn write_image_copies(
    copies: Vec<PendingImageCopy>,
) -> Vec<(PendingImageCopy, CopyResult)> {
    write_image_copies_keeping(copies, &BodyPictures::new())
}

/// Write each copy, blocking; a copy of a picture `bodies` names is written
/// at its own path only (#4367): another file of other content there
/// refuses it rather than send it to a free name.
pub(crate) fn write_image_copies_keeping(
    copies: Vec<PendingImageCopy>,
    bodies: &BodyPictures,
) -> Vec<(PendingImageCopy, CopyResult)> {
    copies
        .into_iter()
        .map(|copy| {
            let result = if names(bodies, &copy) {
                write_image_copy_at_its_path(&copy)
            } else {
                write_image_copy(&copy)
            };
            (copy, result)
        })
        .collect()
}

/// Whether `copy` writes a picture `bodies` names.
fn names(bodies: &BodyPictures, copy: &PendingImageCopy) -> bool {
    bodies.contains(&(copy.file.clone(), copy.hash.clone()))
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
    /// The folder the pictures of a save of `source` to `target` belong to
    /// ([`crate::app::DocumentState::image_root_of_save`]), with the lease
    /// hook's answer. Asked when the copies start and again when the write
    /// lands; a project held in between is owed the pictures again there.
    pub(crate) fn save_image_root(&self, source: &Path, target: &Path) -> PathBuf {
        save_image_root(self, source, target)
    }

    /// The copies a save of the sheet at `source` to `target` makes: every
    /// waiting pick whose path and content an image of the sheet names,
    /// written under `target`'s project (its folder for a loose sheet). The
    /// waiting list is not changed: a copy leaves it only once it landed.
    pub(crate) fn image_copies_for_save(
        &self,
        source: &Path,
        target: &Path,
    ) -> Vec<PendingImageCopy> {
        image_copies_for_save(self, source, target)
    }

    /// Start the copies a save of `source` to `target` makes, off the UI
    /// thread. The caller runs it before the sheet's write, so the results
    /// are in before the write's completion decides whether the sheet is
    /// clean, and the write's slot holds the quit until they landed.
    pub(crate) fn begin_image_copies(&self, source: &Path, target: &Path) -> Task<Message> {
        begin_image_copies(self, source, target)
    }

    /// `copies` with the ones renamed to a free name noted in `renamed` as
    /// their results are mapped, before a chained write starts, which
    /// encodes the sheet again on its own blocking thread (#3275).
    pub(crate) fn noting_renamed_copies(
        copies: Task<Message>,
        renamed: Option<Reencoded>,
    ) -> Task<Message> {
        let Some(renamed) = renamed else {
            return copies;
        };
        copies.map(move |message| {
            if let Message::Edit(crate::app::EditMsg::Images(ImagesMsg::CopiesWritten {
                results,
                ..
            })) = &message
            {
                renamed.note(results);
            }
            message
        })
    }

    /// The copies a save of `path` makes, written now on the calling
    /// thread: for a save that already blocks (`try_save_dirty_path`, tests
    /// only).
    #[cfg(test)]
    pub(crate) fn write_image_copies_blocking(&mut self, path: &Path) {
        let copies = self.image_copies_for_save(path, path);
        if !copies.is_empty() {
            let results = write_image_copies_keeping(copies, &self.body_pictures());
            let save = CopiesFor {
                source: path.to_path_buf(),
                target: path.to_path_buf(),
            };
            self.image_copies_written(&save, results);
        }
    }

    /// `(file, hash)` of every picture a library body of an open sheet holds
    /// (#4367): a copy of one keeps its path.
    pub(crate) fn body_pictures(&self) -> BodyPictures {
        body_pictures(self)
    }

    /// Whether the open sheet at `path` shows a picture whose copy into its
    /// project has not landed: until it has, the sheet is unsaved work.
    pub(crate) fn sheet_owes_image_copy(&self, path: &Path) -> bool {
        sheet_owes_image_copy(self, path)
    }

    /// A write of the sheet at `path` landed: while a picture it shows
    /// still owes its copy, the sheet stays unsaved, so the close and quit
    /// gates keep it and ask (#3249). For the blocking save (tests only); the
    /// async save passes its picture root.
    #[cfg(test)]
    pub(crate) fn keep_unsaved_while_copy_owed(&mut self, path: &Path) {
        let root = self.image_root(path);
        self.keep_unsaved_while_copy_owed_into(path, &root);
    }

    /// [`Self::keep_unsaved_while_copy_owed`] for pictures that belong to
    /// `root`: a Save As whose project lists the new file only later passes
    /// that project's folder ([`Self::save_image_root`]).
    pub(crate) fn keep_unsaved_while_copy_owed_into(&mut self, path: &Path, root: &Path) {
        keep_unsaved_while_copy_owed_into(self, path, root)
    }

    /// Every waiting copy an open sheet of `sheets` names, once, as it
    /// waits: what a copy of the project writes into its own folder.
    pub(crate) fn image_copies_named_by(&self, sheets: &[PathBuf]) -> Vec<PendingImageCopy> {
        image_copies_named_by(self, sheets)
    }

    /// The copies landed: say each in the Messages panel, take a landed one
    /// off the waiting list, point the images at a renamed one, and keep a
    /// failed one waiting with the sheets that name it dirty.
    pub(super) fn image_copies_written(
        &mut self,
        save: &CopiesFor,
        results: Vec<(PendingImageCopy, CopyResult)>,
    ) {
        image_copies_written(self, save, results)
    }

    /// The copies a Save As to `target` landed, taken off the list: its
    /// write finished, landed or not.
    pub(crate) fn take_save_as_landed(&mut self, target: &Path) -> Vec<PendingImageCopy> {
        take_save_as_landed(self, target)
    }

    /// A Save As landed and its sheet's pictures belong to `root`: each of
    /// its copies that went to another root is owed there again, so the
    /// sheet never reads saved while a picture is missing beside it.
    pub(crate) fn owe_landed_copies_at(&mut self, landed: Vec<PendingImageCopy>, root: &Path) {
        owe_landed_copies_at(self, landed, root)
    }

    /// A copy is still owed: keep its bytes waiting and the sheets that name
    /// it dirty, so the quit and close prompts ask before they are lost.
    fn keep_image_copy_owed(&mut self, save: &CopiesFor, copy: PendingImageCopy) {
        keep_image_copy_owed(self, save, copy)
    }

    /// The copy went to `to` because another file held its path: point the
    /// open sheets' images at it as one undo step. The changed sheets are
    /// dirty, so the next save writes the new path. The sheet a Save As into
    /// another folder writes is among them; should that write fail, it stays
    /// in its own folder naming `to`, so the copy waits there too (#3249).
    fn images_follow_copy(&mut self, save: &CopiesFor, copy: PendingImageCopy, to: &str) {
        images_follow_copy(self, save, copy, to)
    }
}

fn save_image_root(app: &Signex, source: &Path, target: &Path) -> PathBuf {
    let docs = &app.document_state;
    let is_held = (docs.project_followed_by_save(source, target))
        .is_some_and(|project| (app.lease_refusal_line(&project.path, EditKind::Edit)).is_some());
    docs.image_root_of_save(source, target, StepLease::of(!is_held))
}

fn image_copies_for_save(app: &Signex, source: &Path, target: &Path) -> Vec<PendingImageCopy> {
    let root = app.save_image_root(source, target);
    app.document_state.image_copies_into(source, &root)
}

fn begin_image_copies(app: &Signex, source: &Path, target: &Path) -> Task<Message> {
    let copies = app.image_copies_for_save(source, target);
    if copies.is_empty() {
        return Task::none();
    }
    let held = copies.clone();
    let bodies = app.body_pictures();
    let save = CopiesFor {
        source: source.to_path_buf(),
        target: target.to_path_buf(),
    };
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || write_image_copies_keeping(copies, &bodies))
                .await
                .unwrap_or_else(|error| {
                    // The writer stopped: every copy waits for the next save.
                    held.into_iter()
                        .map(|copy| (copy, Err(CopyFailure::Io(error.to_string()))))
                        .collect()
                })
        },
        move |results| {
            ImagesMsg::CopiesWritten {
                save: save.clone(),
                results,
            }
            .into()
        },
    )
}

fn body_pictures(app: &Signex) -> BodyPictures {
    app.document_state.body_pictures()
}

fn sheet_owes_image_copy(app: &Signex, path: &Path) -> bool {
    let docs = &app.document_state;
    docs.owes_image_copy(path, &docs.image_root(path))
}

fn keep_unsaved_while_copy_owed_into(app: &mut Signex, path: &Path, root: &Path) {
    app.document_state.keep_unsaved_while_copy_owed(path, root);
}

fn image_copies_named_by(app: &Signex, sheets: &[PathBuf]) -> Vec<PendingImageCopy> {
    app.document_state.image_copies_named_by(sheets)
}

/// How the copy that came to `result` ended, for the core.
fn copy_end(result: CopyResult) -> CopyEnd<CopyFailure> {
    match result {
        Ok(CopyLanded::Written) => CopyEnd::Written,
        Ok(CopyLanded::Renamed(to)) => CopyEnd::Renamed(to),
        Err(taken @ CopyFailure::Exists(_)) => CopyEnd::NameTaken(taken),
        Err(failure) => CopyEnd::Failed(failure),
    }
}

fn image_copies_written(
    app: &mut Signex,
    save: &CopiesFor,
    results: Vec<(PendingImageCopy, CopyResult)>,
) {
    let mut written = false;
    let bodies = app.body_pictures();
    for (copy, result) in results {
        let i18n = &app.ui_state.i18n;
        let file = copy.file.as_str();
        match after_copy(copy_end(result), names(&bodies, &copy)) {
            AfterCopy::NameHeld => {
                // The body stays its library's version (#4367). The line is
                // kept whole: the path carries its point past the log cut.
                crate::diagnostics::log_worded_warning(
                    t!(i18n, ids::IMAGES_SYMBOL_PICTURE_NAME_TAKEN, "file" => file).into_string(),
                );
                app.keep_image_copy_owed(save, copy);
            }
            AfterCopy::Landed => {
                written = true;
                crate::diagnostics::log_info(
                    t!(i18n, ids::IMAGES_COPIED, "file" => file).into_string(),
                );
                let (source, target) = (&save.source, &save.target);
                (app.document_state).note_save_as_landed(source, target, &copy, &copy.file);
                app.document_state.forget_image_copy(&copy);
            }
            AfterCopy::ImagesFollow(to) => {
                written = true;
                crate::diagnostics::log_warning(
                    t!(i18n, ids::IMAGES_COPY_RENAMED, "file" => file, "to" => to.as_str())
                        .into_string(),
                );
                let (source, target) = (&save.source, &save.target);
                (app.document_state).note_save_as_landed(source, target, &copy, &to);
                app.images_follow_copy(save, copy, &to);
            }
            AfterCopy::Owed(failure) => {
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
                app.keep_image_copy_owed(save, copy);
            }
        }
    }
    if written {
        app.ui_state.image_cache.retry_missing();
    }
}

fn take_save_as_landed(app: &mut Signex, target: &Path) -> Vec<PendingImageCopy> {
    app.document_state.take_save_as_landed_copies(target)
}

fn owe_landed_copies_at(app: &mut Signex, landed: Vec<PendingImageCopy>, root: &Path) {
    app.document_state.owe_landed_copies_at(landed, root);
}

fn keep_image_copy_owed(app: &mut Signex, save: &CopiesFor, copy: PendingImageCopy) {
    let root = app.save_image_root(&save.source, &save.target);
    let saved = SavedSheet {
        source: &save.source,
        root: &root,
    };
    app.document_state.keep_image_copy_owed(&saved, copy);
}

fn images_follow_copy(app: &mut Signex, save: &CopiesFor, copy: PendingImageCopy, to: &str) {
    let root = app.save_image_root(&save.source, &save.target);
    let saved = SavedSheet {
        source: &save.source,
        root: &root,
    };
    let sheets = app.document_state.sheets_naming(&saved, &copy);
    if sheets.is_empty() {
        app.document_state.forget_image_copy(&copy);
        return;
    }
    let stays_behind = (app.document_state).copy_owed_at_source(&saved, &sheets, &copy, to);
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
    let followed = app.write_sheets_as_group(&write, edits, move |sheet, _| {
        follow_commands(sheet, &from, &hash, &to_file)
    });
    match followed {
        Ok(_) => {
            app.document_state.forget_image_copy(&copy);
            if let Some(behind) = stays_behind {
                app.document_state.owe_image_copy(behind);
            }
        }
        Err(refusal) => {
            let reason = super::relink::refusal_text(refusal);
            crate::diagnostics::log_warning(
                t!(app.ui_state.i18n, ids::IMAGES_RELINK_FAILED, "reason" => reason).into_string(),
            );
            // The next save finds the renamed file and tries again.
            app.keep_image_copy_owed(save, copy);
        }
    }
}
