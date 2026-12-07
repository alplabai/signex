//! The placed images a PDF prints, read through the port.
//!
//! The rules are `signex_output::svg::{placed_image_path,
//! verify_placed_image}`, the ones the GUI's `read_placed_image` reads: the
//! path stays inside the project, the file passes the image checks and holds
//! the content its `hash` names. A file that does not pass is left out, its
//! image prints as an empty box, and the run says so.

use std::collections::HashSet;
use std::path::Path;

use signex_output::SheetSnapshot;
use signex_output::svg::{ExportImages, placed_image_path, verify_placed_image};
use signex_types::image_asset::{ImageReadError, MAX_IMAGE_BYTES};
use signex_types::schematic::SchDrawing;

use crate::files::{FileError, ProjectFiles};

/// The bytes of every image the `sheets` place, and a note for each file left
/// out. `root` is the project folder the image paths are relative to.
pub(crate) fn read_placed_images(
    files: &dyn ProjectFiles,
    root: &Path,
    sheets: &[SheetSnapshot],
) -> (ExportImages, Vec<String>) {
    let mut images = ExportImages::default();
    let mut notes = Vec::new();
    let mut tried: HashSet<(String, String)> = HashSet::new();
    for sheet in sheets {
        for drawing in &sheet.schematic.drawings {
            let SchDrawing::Image(image) = drawing else {
                continue;
            };
            if !tried.insert((image.file.clone(), image.hash.clone())) {
                continue;
            }
            match read_image(files, root, &image.file, &image.hash) {
                Ok(bytes) => images.insert(image.file.clone(), image.hash.clone(), bytes.into()),
                Err(why) => notes.push(format!(
                    "PDF: image {} is left out and prints as an empty box: {why}",
                    image.file
                )),
            }
        }
    }
    (images, notes)
}

/// The checked bytes of the image `file` of the project at `root`.
fn read_image(
    files: &dyn ProjectFiles,
    root: &Path,
    file: &str,
    hash: &str,
) -> Result<Vec<u8>, String> {
    let path = placed_image_path(root, file).map_err(|e| e.to_string())?;
    let bytes = match files.read_capped(&path, MAX_IMAGE_BYTES) {
        Ok(bytes) => bytes,
        Err(FileError::NotFound) => return Err("the file is not there".to_string()),
        Err(why) => return Err(why.to_string()),
    };
    verify_placed_image(&bytes, hash).map_err(|why| match why {
        ImageReadError::Refused(refusal) => refusal.to_string(),
        ImageReadError::Unreadable(reason) => reason,
        ImageReadError::Changed => "the file changed since it was placed".to_string(),
    })?;
    Ok(bytes)
}
