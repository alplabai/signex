//! The pictures of a part placed from a library (#4367). The library gives
//! each picture's checked bytes off the UI thread; when the part goes on the
//! cursor they wait as a copy into the sheet's project, written when a sheet
//! that holds the part is saved, as a picked sheet image is. A picture the
//! library could not give is said in Messages: the part still places and
//! the canvas draws the placeholder for it. Rules: docs/SCHEMATIC_IMAGES.md,
//! "Images in library symbols".

use std::path::Path;
use std::sync::Arc;

use signex_i18n::{ids, t};
use signex_types::image_asset::PendingImageCopy;

use crate::app::Signex;
use crate::library::messages::LibraryPicture;

impl Signex {
    /// Note the copies of `pictures`, of the part `part` going on the cursor
    /// over `sheet`, and say which could not be read.
    pub(crate) fn note_library_pictures(
        &mut self,
        sheet: &Path,
        part: &str,
        pictures: &[LibraryPicture],
    ) {
        note_library_pictures(self, sheet, part, pictures)
    }
}

fn note_library_pictures(app: &mut Signex, sheet: &Path, part: &str, pictures: &[LibraryPicture]) {
    if pictures.is_empty() {
        return;
    }
    let root = app.image_root(sheet);
    for picture in pictures {
        match &picture.read {
            Ok(bytes) => super::place::queue_image_copy(
                app,
                PendingImageCopy {
                    root: root.clone(),
                    file: picture.file.clone(),
                    hash: picture.hash.clone(),
                    bytes: Arc::clone(bytes),
                },
            ),
            Err(error) => {
                let i18n = &app.ui_state.i18n;
                let reason = super::read_error_text(i18n, error);
                // Kept whole: the path carries the reason past the log cut.
                crate::diagnostics::log_worded_warning(
                    t!(
                        i18n,
                        ids::IMAGES_SYMBOL_PICTURE_MISSING,
                        "file" => picture.file.as_str(),
                        "part" => part,
                        "reason" => reason
                    )
                    .into_string(),
                );
            }
        }
    }
}
