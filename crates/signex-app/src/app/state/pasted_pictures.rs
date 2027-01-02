//! The pasted pictures waiting for their reads (`core/pasted_picture.rs`):
//! what a paste owes, and their only writes. The reads themselves run in
//! `app::images::paste_pictures`.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_types::image_asset::{ImageReadError, PendingImageCopy};
use signex_types::schematic::SchematicSheet;

use super::DocumentState;
use crate::app::core::pasted_picture::PastedPicture;

/// What is left to do once the read of a pasted picture landed.
#[derive(Debug)]
pub(crate) enum AfterPastedRead {
    /// Nothing, or its next source is read on the next request.
    Nothing,
    /// The sheet owes the copy of it.
    CopyOwed,
    /// No project gives the picture: to be said.
    Missing(PastedPicture, ImageReadError),
}

/// The open sheets that name one picture, as a paste onto another sees them.
struct Holders {
    /// A sheet of the target's own project names it: that project knows it,
    /// whether it is held, owed or already said missing.
    is_known: bool,
    /// The sheets of other projects that name it, as `(folder, sheet)`.
    elsewhere: Vec<(PathBuf, PathBuf)>,
}

impl DocumentState {
    /// Owe the pictures of the library bodies in `fragment`, just pasted onto
    /// the sheet at `target` (#4367). A copy still owed elsewhere is owed to
    /// the target too, with no read; a picture its project knows needs
    /// nothing; any other is read, from the project's own folder first.
    pub(crate) fn note_pasted_pictures(&mut self, fragment: &SchematicSheet, target: &Path) {
        let pictures: BTreeSet<(String, String)> = (fragment.body_images())
            .map(|image| (image.file.clone(), image.hash.clone()))
            .collect();
        if pictures.is_empty() {
            return;
        }
        let root = self.image_root(target);
        let roots = self.image_roots();
        for (file, hash) in pictures {
            let copies = &self.image_copies;
            let reading = self.reads_pasted_picture(&root, &file, &hash);
            if reading || copies.iter().any(|copy| copy.writes(&root, &file, &hash)) {
                continue;
            }
            if let Some(owed) = copies.iter().find(|c| c.file == file && c.hash == hash) {
                let copy = PendingImageCopy {
                    root: root.clone(),
                    ..owed.clone()
                };
                self.owe_image_copy(copy);
                continue;
            }
            let holders = self.holders_of_picture(&roots, (target, &root), (&file, &hash));
            if holders.is_known {
                continue;
            }
            // The project's own folder first: a file it holds needs nothing.
            let mut sources = vec![(root.clone(), target.to_path_buf())];
            sources.extend(holders.elsewhere);
            self.owe_pasted_picture_read(PastedPicture {
                sheet: target.to_path_buf(),
                root: root.clone(),
                file,
                hash,
                sources,
                started: false,
            });
        }
    }

    /// The open sheets other than `target`, whose pictures belong to `root`,
    /// with a library body that names the picture `(file, hash)`; `roots` are
    /// the folders of the open sheets.
    fn holders_of_picture(
        &self,
        roots: &HashMap<PathBuf, PathBuf>,
        (target, root): (&Path, &Path),
        (file, hash): (&str, &str),
    ) -> Holders {
        let mut is_known = false;
        let mut elsewhere = BTreeSet::new();
        for (path, engine) in &self.engines {
            if path == target {
                continue;
            }
            let names = (engine.document().body_images()).any(|i| i.file == file && i.hash == hash);
            let Some(sheet_root) = roots.get(path).filter(|_| names) else {
                continue;
            };
            if sheet_root == root {
                is_known = true;
            } else {
                elsewhere.insert((sheet_root.clone(), path.clone()));
            }
        }
        Holders {
            is_known,
            elsewhere: elsewhere.into_iter().collect(),
        }
    }

    /// Whether the read of `file` with `hash` is already owed to `root`.
    fn reads_pasted_picture(&self, root: &Path, file: &str, hash: &str) -> bool {
        (self.pasted_pictures.iter()).any(|p| p.owes(root, file, hash))
    }

    /// Owe the read of `picture`; it starts on the next request.
    pub(crate) fn owe_pasted_picture_read(&mut self, picture: PastedPicture) {
        self.pasted_pictures.push(picture);
    }

    /// Mark the reads not started yet that have a source left as started,
    /// and hand them out to be run.
    pub(crate) fn start_pasted_picture_reads(&mut self) -> Vec<PastedPicture> {
        let waiting = (self.pasted_pictures.iter_mut()).filter(|p| !p.started);
        let mut started = Vec::new();
        for picture in waiting.filter(|p| !p.sources.is_empty()) {
            picture.started = true;
            started.push(picture.clone());
        }
        started
    }

    /// The read of `picture` landed: owe the copy of one another project gave,
    /// read the next source of one it did not. Nothing follows for a picture
    /// the project holds itself, or whose sheet closed without its paste.
    pub(crate) fn pasted_picture_landed(
        &mut self,
        picture: &PastedPicture,
        read: Result<Arc<[u8]>, ImageReadError>,
    ) -> AfterPastedRead {
        let (root, file, hash) = (&picture.root, &picture.file, &picture.hash);
        let Some(mut waiting) = self.take_pasted_picture(root, file, hash) else {
            return AfterPastedRead::Nothing;
        };
        if !self.engines.contains_key(&waiting.sheet) {
            return AfterPastedRead::Nothing;
        }
        let from_other = (waiting.sources.first()).is_some_and(|(root, _)| *root != waiting.root);
        match read {
            Ok(_) if !from_other => AfterPastedRead::Nothing,
            Ok(bytes) => {
                self.owe_image_copy(PendingImageCopy {
                    root: waiting.root.clone(),
                    file: waiting.file,
                    hash: waiting.hash,
                    bytes,
                });
                // A sheet saved before the read landed owes the copy now.
                self.keep_unsaved_while_copy_owed(&waiting.sheet, &waiting.root);
                AfterPastedRead::CopyOwed
            }
            Err(error) => {
                if !waiting.sources.is_empty() {
                    waiting.sources.remove(0);
                }
                if waiting.sources.is_empty() {
                    return AfterPastedRead::Missing(waiting, error);
                }
                waiting.started = false;
                self.owe_pasted_picture_read(waiting);
                AfterPastedRead::Nothing
            }
        }
    }

    /// Take the read of `file` with `hash` owed to `root`, if it is owed.
    fn take_pasted_picture(
        &mut self,
        root: &Path,
        file: &str,
        hash: &str,
    ) -> Option<PastedPicture> {
        let at = (self.pasted_pictures.iter()).position(|p| p.owes(root, file, hash))?;
        Some(self.pasted_pictures.remove(at))
    }
}
