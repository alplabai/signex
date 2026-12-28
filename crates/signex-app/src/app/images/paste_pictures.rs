//! The pictures of library bodies a paste brings into another project
//! (#4367). A part pasted from a sheet of another project names a picture
//! under the same `assets/images/` path, which the target project may lack.
//! The pictures are noted once the part has landed, never for a paste that
//! was cancelled. A copy still owed elsewhere is owed to the target too,
//! with no read. Any other picture is read off the UI thread through the
//! canvas's own picture read (`cache::read_picture`): first from the
//! target's own folder, where a file already there needs nothing; then from
//! the open sheets of other projects that hold it, whose bytes wait as a
//! copy into the target, written when the sheet is saved, as placement does.
//! A picture none of them gives is said in Messages.
//! While a read is pending the sheet owes the picture, so the close and quit
//! gates keep it unsaved (`copy::sheet_owes_image_copy_into`).
//! Rules: docs/SCHEMATIC_IMAGES.md, "Images in library symbols".

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_i18n::{ids, t};
use signex_types::image_asset::{ImageFormat, ImageReadError, PendingImageCopy};
use signex_types::schematic::SchematicSheet;

use super::{ImageKey, ImagesMsg};
use crate::app::{EditMsg, Message, Signex};

/// A picture a paste brought onto `sheet`, whose file the project at `root`
/// may lack: read off the UI thread before anything is owed.
#[derive(Debug, Clone)]
pub struct PastedPicture {
    pub sheet: PathBuf,
    pub root: PathBuf,
    pub file: String,
    pub hash: String,
    /// Where the picture is still to be read from, as `(project folder,
    /// sheet)`, in order: the target's own folder first, then the open
    /// sheets of other projects whose bodies hold it.
    pub sources: Vec<(PathBuf, PathBuf)>,
    /// Its read is running.
    pub started: bool,
}

impl PastedPicture {
    /// Whether this is the read of `file` with `hash` owed to `root`.
    pub(crate) fn owes(&self, root: &Path, file: &str, hash: &str) -> bool {
        self.root == root && self.file == file && self.hash == hash
    }
}

impl Signex {
    /// Note the pictures of the bodies in `fragment`, just pasted onto
    /// `target`. Call it only once the paste has landed.
    pub(crate) fn note_pasted_pictures(&mut self, fragment: &SchematicSheet, target: &Path) {
        note_pasted_pictures(self, fragment, target)
    }

    /// Start the reads of the pasted pictures not started yet.
    pub(super) fn request_pasted_picture_reads(&mut self) -> Task<Message> {
        request_pasted_picture_reads(self)
    }

    /// The read of a pasted picture landed: owe the copy of one another
    /// project gave, read the next source of one it did not, and say one
    /// that no project gives.
    pub(super) fn pasted_picture_read(
        &mut self,
        picture: PastedPicture,
        read: Result<(ImageFormat, Arc<[u8]>), ImageReadError>,
    ) {
        pasted_picture_read(self, picture, read)
    }
}

fn note_pasted_pictures(app: &mut Signex, fragment: &SchematicSheet, target: &Path) {
    let pictures: BTreeSet<(String, String)> = (fragment.body_images())
        .map(|image| (image.file.clone(), image.hash.clone()))
        .collect();
    if pictures.is_empty() {
        return;
    }
    let root = app.image_root(target);
    let roots = app.image_roots();
    for (file, hash) in pictures {
        let docs = &app.document_state;
        let copies = &docs.image_copies;
        let reading = (docs.pasted_pictures.iter()).any(|p| p.owes(&root, &file, &hash));
        if reading || copies.iter().any(|copy| copy.writes(&root, &file, &hash)) {
            continue;
        }
        if let Some(owed) = copies.iter().find(|c| c.file == file && c.hash == hash) {
            let copy = PendingImageCopy {
                root: root.clone(),
                ..owed.clone()
            };
            super::place::queue_image_copy(app, copy);
            continue;
        }
        let (known, others) = holders(app, &roots, target, &root, &file, &hash);
        if known {
            continue;
        }
        // The project's own folder first: a file it holds needs nothing.
        let mut sources = vec![(root.clone(), target.to_path_buf())];
        sources.extend(others);
        app.document_state.pasted_pictures.push(PastedPicture {
            sheet: target.to_path_buf(),
            root: root.clone(),
            file,
            hash,
            sources,
            started: false,
        });
    }
}

/// Whether an open sheet of `root` other than `target` already names the
/// picture (the project knows it: held, owed or already said missing), and
/// the open sheets of other projects that name it, as `(folder, sheet)`.
fn holders(
    app: &Signex,
    roots: &HashMap<PathBuf, PathBuf>,
    target: &Path,
    root: &Path,
    file: &str,
    hash: &str,
) -> (bool, Vec<(PathBuf, PathBuf)>) {
    let mut known = false;
    let mut sources = BTreeSet::new();
    for (path, engine) in &app.document_state.engines {
        if path == target {
            continue;
        }
        let names = (engine.document().body_images()).any(|i| i.file == file && i.hash == hash);
        let Some(sheet_root) = roots.get(path).filter(|_| names) else {
            continue;
        };
        if sheet_root == root {
            known = true;
        } else {
            sources.insert((sheet_root.clone(), path.clone()));
        }
    }
    (known, sources.into_iter().collect())
}

fn request_pasted_picture_reads(app: &mut Signex) -> Task<Message> {
    let mut tasks = Vec::new();
    for picture in (app.document_state.pasted_pictures.iter_mut()).filter(|p| !p.started) {
        let Some((root, sheet)) = picture.sources.first().cloned() else {
            continue;
        };
        picture.started = true;
        let key = ImageKey {
            file: picture.file.clone(),
            hash: picture.hash.clone(),
            mirrored: false,
            library: None,
        };
        let landed = picture.clone();
        let read = super::cache::read_picture(root, sheet, key, None);
        tasks.push(read.map(move |message| paste_answer(&landed, message)));
    }
    Task::batch(tasks)
}

/// The canvas read's answer as the answer of the paste read `picture`.
fn paste_answer(picture: &PastedPicture, message: Message) -> Message {
    let read = match message {
        Message::Edit(EditMsg::Images(ImagesMsg::PictureRead { read, .. })) => read,
        // Only a flip is undecodable, and a pasted picture is read upright.
        Message::Edit(EditMsg::Images(ImagesMsg::PictureUndecodable { error, .. })) => {
            Err(ImageReadError::Unreadable(error))
        }
        // The read answers nothing else.
        _ => Err(ImageReadError::Unreadable(String::new())),
    };
    ImagesMsg::PastedPictureRead {
        picture: picture.clone(),
        read,
    }
    .into()
}

fn pasted_picture_read(
    app: &mut Signex,
    picture: PastedPicture,
    read: Result<(ImageFormat, Arc<[u8]>), ImageReadError>,
) {
    let pending = &mut app.document_state.pasted_pictures;
    let Some(at) =
        (pending.iter()).position(|p| p.owes(&picture.root, &picture.file, &picture.hash))
    else {
        return;
    };
    let mut waiting = pending.remove(at);
    // The sheet was closed without its paste: nothing is owed any more.
    if !app.document_state.engines.contains_key(&waiting.sheet) {
        return;
    }
    let read_root = waiting.sources.first().map(|(root, _)| root.clone());
    let from_other = read_root.is_some_and(|read_root| read_root != waiting.root);
    match read {
        // The project holds the picture itself.
        Ok(_) if !from_other => {}
        Ok((_, bytes)) => {
            let copy = PendingImageCopy {
                root: waiting.root.clone(),
                file: waiting.file,
                hash: waiting.hash,
                bytes,
            };
            super::place::queue_image_copy(app, copy);
            // A sheet saved before the read landed owes the copy now.
            app.keep_unsaved_while_copy_owed_into(&waiting.sheet, &waiting.root);
            app.ui_state.image_cache.retry_missing();
        }
        // The next place to read it from; with none left, it is missing.
        Err(error) => {
            if !waiting.sources.is_empty() {
                waiting.sources.remove(0);
            }
            if waiting.sources.is_empty() {
                say_missing(app, &waiting, &error);
            } else {
                waiting.started = false;
                app.document_state.pasted_pictures.push(waiting);
            }
        }
    }
}

/// Say that no project gives the picture of a part pasted on its sheet, and
/// count the sheet as warned.
fn say_missing(app: &mut Signex, picture: &PastedPicture, error: &ImageReadError) {
    app.ui_state.image_cache.note_warned(&picture.sheet);
    let i18n = &app.ui_state.i18n;
    let reason = super::read_error_text(i18n, error);
    let sheet = picture.sheet.file_name().map_or_else(
        || picture.sheet.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    // Kept whole: the path carries the reason past the log cut.
    crate::diagnostics::log_worded_warning(
        t!(
            i18n,
            ids::IMAGES_PASTED_PICTURE_MISSING,
            "file" => picture.file.as_str(),
            "sheet" => sheet,
            "reason" => reason
        )
        .into_string(),
    );
}
