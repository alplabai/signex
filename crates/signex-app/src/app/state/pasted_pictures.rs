//! The pasted pictures waiting for their reads (`core/pasted_picture.rs`):
//! their only writes. The reads themselves run in
//! `app::images::paste_pictures`.

use std::path::Path;

use super::DocumentState;
use crate::app::core::pasted_picture::PastedPicture;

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

    /// Take the read of `file` with `hash` owed to `root`, if it is owed.
    pub(crate) fn take_pasted_picture(
        &mut self,
        root: &Path,
        file: &str,
        hash: &str,
    ) -> Option<PastedPicture> {
        let at = (self.pasted_pictures.iter()).position(|p| p.owes(root, file, hash))?;
        Some(self.pasted_pictures.remove(at))
    }
}
