//! The pictures of library bodies a paste brings into another project
//! (#4367). A part pasted from a sheet of another project names a picture
//! under the same `assets/images/` path, which the target project may lack.
//! A copy still owed elsewhere is owed to the target too, with no read. Any
//! other picture is read off the UI thread: one the target already holds
//! needs nothing, one an open sheet of another project holds waits as a copy
//! into the target, written when the sheet is saved, as placement does; one
//! that neither gives is said in Messages and the sheet is named as missing
//! it. Rules: docs/SCHEMATIC_IMAGES.md, "Images in library symbols".

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_i18n::{ids, t};
use signex_types::image_asset::{ImageReadError, PendingImageCopy};
use signex_types::schematic::SchematicSheet;

use super::ImagesMsg;
use crate::app::{Message, Signex};

/// A picture a paste brought onto `sheet`, whose file the project at `root`
/// may lack: read off the UI thread before anything is owed.
#[derive(Debug, Clone)]
pub struct PastedPicture {
    pub sheet: PathBuf,
    pub root: PathBuf,
    pub file: String,
    pub hash: String,
    /// The folders of the open sheets of other projects whose bodies hold
    /// the picture, in order: where its copy is read from.
    pub sources: Vec<PathBuf>,
}

/// What the read of a pasted picture came to.
#[derive(Debug, Clone)]
pub enum PastedPictureRead {
    /// The project already holds it.
    Held,
    /// Another project gave it: it waits as a copy into the project.
    Read(Arc<[u8]>),
    /// Neither the project nor another open project gives it: the project's
    /// own read error.
    Missing(ImageReadError),
}

impl Signex {
    /// Note the pictures of the bodies in `fragment`, pasted onto `target`.
    pub(crate) fn note_pasted_pictures(&mut self, fragment: &SchematicSheet, target: &Path) {
        note_pasted_pictures(self, fragment, target)
    }

    /// Start the reads of the pasted pictures noted so far.
    pub(super) fn request_pasted_picture_reads(&mut self) -> Task<Message> {
        request_pasted_picture_reads(self)
    }

    /// The reads of pasted pictures landed: owe the copy of one read from
    /// another project, and say one no project gives.
    pub(super) fn pasted_pictures_read(
        &mut self,
        results: Vec<(PastedPicture, PastedPictureRead)>,
    ) {
        pasted_pictures_read(self, results)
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
        let copies = &app.document_state.image_copies;
        if copies.iter().any(|copy| copy.writes(&root, &file, &hash)) {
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
        let (known, sources) = holders(app, &roots, &root, &file, &hash);
        if known {
            continue;
        }
        app.document_state.pasted_pictures.push(PastedPicture {
            sheet: target.to_path_buf(),
            root: root.clone(),
            file,
            hash,
            sources,
        });
    }
}

/// Whether an open sheet of `root` already names the picture (the project
/// knows it: held, owed or already said missing), and the folders of the
/// open sheets of other projects that name it.
fn holders(
    app: &Signex,
    roots: &HashMap<PathBuf, PathBuf>,
    root: &Path,
    file: &str,
    hash: &str,
) -> (bool, Vec<PathBuf>) {
    let mut known = false;
    let mut sources = BTreeSet::new();
    for (path, engine) in &app.document_state.engines {
        let names = (engine.document().body_images()).any(|i| i.file == file && i.hash == hash);
        let Some(sheet_root) = roots.get(path).filter(|_| names) else {
            continue;
        };
        if sheet_root == root {
            known = true;
        } else {
            sources.insert(sheet_root.clone());
        }
    }
    (known, sources.into_iter().collect())
}

fn request_pasted_picture_reads(app: &mut Signex) -> Task<Message> {
    let reads = std::mem::take(&mut app.document_state.pasted_pictures);
    if reads.is_empty() {
        return Task::none();
    }
    let held = reads.clone();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                (reads.into_iter())
                    .map(|picture| {
                        let read = read_pasted_picture(&picture);
                        (picture, read)
                    })
                    .collect::<Vec<_>>()
            })
            .await
            .unwrap_or_else(|error| {
                let missing = ImageReadError::Unreadable(error.to_string());
                (held.into_iter())
                    .map(|picture| (picture, PastedPictureRead::Missing(missing.clone())))
                    .collect()
            })
        },
        |results| ImagesMsg::PastedPicturesRead { results }.into(),
    )
}

/// Read `picture` from its project, else from the first other project that
/// gives it. Blocking: run it off the UI thread.
fn read_pasted_picture(picture: &PastedPicture) -> PastedPictureRead {
    let own = super::read::read_placed_image(&picture.root, &picture.file, &picture.hash);
    let Err(error) = own else {
        return PastedPictureRead::Held;
    };
    (picture.sources.iter())
        .find_map(|source| {
            super::read::read_placed_image(source, &picture.file, &picture.hash).ok()
        })
        .map_or(PastedPictureRead::Missing(error), |(_, bytes)| {
            PastedPictureRead::Read(bytes)
        })
}

fn pasted_pictures_read(app: &mut Signex, results: Vec<(PastedPicture, PastedPictureRead)>) {
    for (picture, read) in results {
        match read {
            PastedPictureRead::Held => {}
            PastedPictureRead::Read(bytes) => {
                let copy = PendingImageCopy {
                    root: picture.root.clone(),
                    file: picture.file,
                    hash: picture.hash,
                    bytes,
                };
                super::place::queue_image_copy(app, copy);
                // A sheet saved before the read landed owes the copy now.
                app.keep_unsaved_while_copy_owed_into(&picture.sheet, &picture.root);
            }
            PastedPictureRead::Missing(error) => {
                app.ui_state.image_cache.note_warned(&picture.sheet);
                let i18n = &app.ui_state.i18n;
                let reason = super::read_error_text(i18n, &error);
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
        }
    }
}
