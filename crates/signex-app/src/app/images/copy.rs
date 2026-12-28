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

use std::collections::{BTreeMap, HashMap, HashSet};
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
use crate::app::{Message, Signex, UndoGroupKind};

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

/// `(file, hash)` of a picture a library body names: its copy keeps its path.
pub(crate) type BodyPictures = HashSet<(String, String)>;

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

/// `(file, hash)` of every image of `sheet`, the pictures of its library
/// bodies (#4367) included.
fn named_images(sheet: &SchematicSheet) -> HashSet<(&str, &str)> {
    sheet
        .drawings
        .iter()
        .filter_map(|d| match d {
            SchDrawing::Image(image) => Some(image),
            _ => None,
        })
        .chain(sheet.body_images())
        .map(|image| (image.file.as_str(), image.hash.as_str()))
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
    /// The folder the pictures of a save of `source` to `target` belong to:
    /// that of the project listing `target` once the save landed. A Save As
    /// of a listed sheet beside itself is listed only after its write, so
    /// its project's folder is taken before it lists the new file (#3275).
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

    /// [`Self::sheet_owes_image_copy`] for pictures that belong to `root`.
    fn sheet_owes_image_copy_into(&self, path: &Path, root: &Path) -> bool {
        sheet_owes_image_copy_into(self, path, root)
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

    /// A Save As landed `copy` at `file` of its root: kept until the write
    /// lands, so it is owed again should the project not list the target
    /// then (a project file held meanwhile, #3275).
    fn note_save_as_landed(&mut self, save: &CopiesFor, copy: &PendingImageCopy, file: &str) {
        note_save_as_landed(self, save, copy, file)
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

    /// Take the copy that landed off the waiting list.
    fn forget_image_copy(&mut self, landed: &PendingImageCopy) {
        forget_image_copy(self, landed)
    }

    /// The folder the open sheet at `path` reads its images from once
    /// `save` lands: the sheet being saved belongs to its target's.
    fn copy_root_of(&self, path: &Path, save: &CopiesFor) -> PathBuf {
        copy_root_of(self, path, save)
    }

    /// The open sheets of `root` whose images name `(file, hash)`, the
    /// sheet `save` writes counted in its target's root.
    fn sheets_naming(&self, save: &CopiesFor, root: &Path, file: &str, hash: &str) -> Vec<PathBuf> {
        sheets_naming(self, save, root, file, hash)
    }

    /// Keep `copy` on the waiting list, once.
    fn wait_for_copy(&mut self, copy: PendingImageCopy) {
        wait_for_copy(self, copy)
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
    if source != target
        && let Some(dir) = app.project_dir_after_save_as(source, target)
    {
        return dir;
    }
    app.image_root(target)
}

fn image_copies_for_save(app: &Signex, source: &Path, target: &Path) -> Vec<PendingImageCopy> {
    let Some(engine) = app.document_state.engines.get(source) else {
        return Vec::new();
    };
    let named = named_images(engine.document());
    let root = app.save_image_root(source, target);
    let mut out: Vec<PendingImageCopy> = Vec::new();
    for copy in &app.document_state.image_copies {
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
    let engines = app.document_state.engines.values();
    engines
        .flat_map(|engine| engine.document().body_images())
        .map(|image| (image.file.clone(), image.hash.clone()))
        .collect()
}

fn sheet_owes_image_copy(app: &Signex, path: &Path) -> bool {
    app.sheet_owes_image_copy_into(path, &app.image_root(path))
}

/// A picture the sheet names is owed to `root`: its copy waits, or the read
/// of a pasted part's picture that may become one is still pending
/// (`paste_pictures.rs`), so the save, close and quit gates keep the sheet.
fn sheet_owes_image_copy_into(app: &Signex, path: &Path, root: &Path) -> bool {
    let docs = &app.document_state;
    if docs.image_copies.is_empty() && docs.pasted_pictures.is_empty() {
        return false;
    }
    let Some(engine) = docs.engines.get(path) else {
        return false;
    };
    let named = named_images(engine.document());
    let copy_owed = (docs.image_copies.iter())
        .any(|copy| copy.root == root && named.contains(&(copy.file.as_str(), copy.hash.as_str())));
    let read_pending = (docs.pasted_pictures.iter())
        .any(|read| read.root == root && named.contains(&(read.file.as_str(), read.hash.as_str())));
    copy_owed || read_pending
}

fn keep_unsaved_while_copy_owed_into(app: &mut Signex, path: &Path, root: &Path) {
    if app.sheet_owes_image_copy_into(path, root) {
        app.document_state.mark_document_dirty_display_only(path);
    }
}

fn image_copies_named_by(app: &Signex, sheets: &[PathBuf]) -> Vec<PendingImageCopy> {
    let docs = &app.document_state;
    let mut taken: HashSet<(&str, &str)> = HashSet::new();
    let mut out: Vec<PendingImageCopy> = Vec::new();
    for engine in sheets.iter().filter_map(|path| docs.engines.get(path)) {
        let named = named_images(engine.document());
        for copy in &docs.image_copies {
            let key = (copy.file.as_str(), copy.hash.as_str());
            if named.contains(&key) && taken.insert(key) {
                out.push(copy.clone());
            }
        }
    }
    out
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
        if names(&bodies, &copy)
            && matches!(
                result,
                Ok(CopyLanded::Renamed(_)) | Err(CopyFailure::Exists(_))
            )
        {
            // A library body names this path: the copy never takes another
            // name, so the body stays its library's version (#4367). The
            // line is kept whole: the path carries its point past the log cut.
            crate::diagnostics::log_worded_warning(
                t!(i18n, ids::IMAGES_SYMBOL_PICTURE_NAME_TAKEN, "file" => file).into_string(),
            );
            app.keep_image_copy_owed(save, copy);
            continue;
        }
        match result {
            Ok(CopyLanded::Written) => {
                written = true;
                crate::diagnostics::log_info(
                    t!(i18n, ids::IMAGES_COPIED, "file" => file).into_string(),
                );
                app.note_save_as_landed(save, &copy, &copy.file);
                app.forget_image_copy(&copy);
            }
            Ok(CopyLanded::Renamed(to)) => {
                written = true;
                crate::diagnostics::log_warning(
                    t!(i18n, ids::IMAGES_COPY_RENAMED, "file" => file, "to" => to.as_str())
                        .into_string(),
                );
                app.note_save_as_landed(save, &copy, &to);
                app.images_follow_copy(save, copy, &to);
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
                app.keep_image_copy_owed(save, copy);
            }
        }
    }
    if written {
        app.ui_state.image_cache.retry_missing();
    }
}

fn note_save_as_landed(app: &mut Signex, save: &CopiesFor, copy: &PendingImageCopy, file: &str) {
    if save.source != save.target {
        let landed = PendingImageCopy {
            file: file.to_string(),
            ..copy.clone()
        };
        let target = save.target.clone();
        app.document_state.keep_save_as_landed_copy(target, landed);
    }
}

fn take_save_as_landed(app: &mut Signex, target: &Path) -> Vec<PendingImageCopy> {
    app.document_state.take_save_as_landed_copies(target)
}

fn owe_landed_copies_at(app: &mut Signex, landed: Vec<PendingImageCopy>, root: &Path) {
    for copy in landed {
        if copy.root != root {
            app.wait_for_copy(PendingImageCopy {
                root: root.to_path_buf(),
                ..copy
            });
        }
    }
}

fn forget_image_copy(app: &mut Signex, landed: &PendingImageCopy) {
    app.document_state
        .image_copies
        .retain(|copy| !copy.writes(&landed.root, &landed.file, &landed.hash));
}

fn copy_root_of(app: &Signex, path: &Path, save: &CopiesFor) -> PathBuf {
    if path == save.source {
        app.save_image_root(&save.source, &save.target)
    } else {
        app.image_root(path)
    }
}

fn sheets_naming(
    app: &Signex,
    save: &CopiesFor,
    root: &Path,
    file: &str,
    hash: &str,
) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = app
        .document_state
        .engines
        .iter()
        .filter(|(_, engine)| named_images(engine.document()).contains(&(file, hash)))
        .map(|(path, _)| path.clone())
        .filter(|path| app.copy_root_of(path, save) == root)
        .collect();
    paths.sort();
    paths
}

fn wait_for_copy(app: &mut Signex, copy: PendingImageCopy) {
    let docs = &mut app.document_state;
    if !docs
        .image_copies
        .iter()
        .any(|c| c.writes(&copy.root, &copy.file, &copy.hash))
    {
        docs.image_copies.push(copy);
    }
}

fn keep_image_copy_owed(app: &mut Signex, save: &CopiesFor, copy: PendingImageCopy) {
    for path in app.sheets_naming(save, &copy.root, &copy.file, &copy.hash) {
        app.document_state.mark_document_dirty(&path);
    }
    app.wait_for_copy(copy);
}

fn images_follow_copy(app: &mut Signex, save: &CopiesFor, copy: PendingImageCopy, to: &str) {
    let sheets = app.sheets_naming(save, &copy.root, &copy.file, &copy.hash);
    if sheets.is_empty() {
        app.forget_image_copy(&copy);
        return;
    }
    let source_root = app.image_root(&save.source);
    let stays_behind =
        (sheets.contains(&save.source) && source_root != copy.root).then(|| PendingImageCopy {
            root: source_root,
            file: to.to_string(),
            ..copy.clone()
        });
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
            app.forget_image_copy(&copy);
            if let Some(behind) = stays_behind {
                app.wait_for_copy(behind);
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
