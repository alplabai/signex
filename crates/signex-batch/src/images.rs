//! The placed images a PDF prints, read through the port.
//!
//! The rules are the GUI's (`read_placed_image`): the path stays inside the
//! project, the file passes `signex_types::image_asset::check_image` and holds
//! the content its `hash` names. A file that does not pass is left out, its
//! image prints as an empty box, and the run says so.

use std::collections::HashSet;
use std::path::Path;

use signex_output::SheetSnapshot;
use signex_output::svg::ExportImages;
use signex_types::image_asset::{self, MAX_IMAGE_BYTES};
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
    let relative = image_asset::checked_asset_path(file).map_err(|e| e.to_string())?;
    let bytes = match files.read_capped(&root.join(relative), MAX_IMAGE_BYTES) {
        Ok(bytes) => bytes,
        Err(FileError::NotFound) => return Err("the file is not there".to_string()),
        Err(why) => return Err(why.to_string()),
    };
    let facts = image_asset::check_image(&bytes).map_err(|e| e.to_string())?;
    if facts.hash != hash {
        return Err("the file changed since it was placed".to_string());
    }
    Ok(bytes)
}
