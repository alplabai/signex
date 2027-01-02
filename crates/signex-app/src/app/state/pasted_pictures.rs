//! The pasted pictures waiting for their reads (`core/pasted_picture.rs`):
//! their only writes. The reads themselves run in
//! `app::images::paste_pictures`.

use std::path::Path;
use std::sync::Arc;

use signex_types::image_asset::{ImageReadError, PendingImageCopy};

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

impl DocumentState {
    /// Whether the read of `file` with `hash` is already owed to `root`.
    pub(crate) fn reads_pasted_picture(&self, root: &Path, file: &str, hash: &str) -> bool {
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
