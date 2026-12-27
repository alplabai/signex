//! The placed images a PDF prints and the ERC rule `image_file_missing`
//! checks, read through the port.
//!
//! The rules are `signex_output::svg::{placed_image_path,
//! verify_placed_image}`, the ones the GUI's `read_placed_image` reads: the
//! path stays inside the project, the file passes the image checks and holds
//! the content its `hash` names. A file that does not pass is left out, its
//! image prints as an empty box, and the run says so.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_erc::missing_images::{ImageKey, MissingImages, placed_images};
use signex_i18n::{RenderTranslatable as _, Translatable, ids};
use signex_output::SheetSnapshot;
use signex_output::svg::{ExportImages, FILE_NOT_THERE, placed_image_path, verify_placed_image};
use signex_types::image_asset::{ImageReadError, ImageRefusal, MAX_IMAGE_BYTES};
use signex_types::image_asset_report::image_uses;
use signex_types::schematic::{SchDrawing, SchematicSheet};

use crate::files::{FileError, ProjectFiles};

/// The bytes of every image the `sheets` place, and a note for each file left
/// out. `root` is the project folder the image paths are relative to.
pub(crate) fn read_placed_images(
    files: &dyn ProjectFiles,
    root: &Path,
    sheets: &[SheetSnapshot],
) -> (ExportImages, Vec<String>) {
    let (images, left_out) = read_each(files, root, sheets);
    let notes = left_out
        .into_iter()
        .map(|(file, why)| {
            format!(
                "PDF: image {file} is left out and prints as an empty box: {}",
                reason_text(&why)
            )
        })
        .collect();
    (images, notes)
}

/// [`read_placed_images`] for an Export Job's pages: a file left out is said
/// in the words the app's job says it in (the Export dialog's,
/// `images-pdf-left-out`), one line each (#3650).
pub(crate) fn read_job_images(
    files: &dyn ProjectFiles,
    root: &Path,
    sheets: &[SheetSnapshot],
) -> (ExportImages, Vec<String>) {
    let (images, left_out) = read_each(files, root, sheets);
    let warnings = left_out
        .into_iter()
        .map(|(file, why)| {
            Translatable::new(ids::IMAGES_PDF_LEFT_OUT)
                .arg("file", file)
                .arg("reason", job_reason_text(&why))
                .render_en_us()
        })
        .collect();
    (images, warnings)
}

/// The bytes of each distinct image the `sheets` place, and the `(file,
/// why)` of each one that cannot be used.
fn read_each(
    files: &dyn ProjectFiles,
    root: &Path,
    sheets: &[SheetSnapshot],
) -> (ExportImages, Vec<(String, ImageReadError)>) {
    let mut images = ExportImages::default();
    let mut left_out = Vec::new();
    let mut tried: HashSet<(String, String)> = HashSet::new();
    for sheet in sheets {
        let sheet_images = sheet.schematic.drawings.iter().filter_map(|d| match d {
            SchDrawing::Image(image) => Some(image),
            _ => None,
        });
        // The pictures of the placed parts read like the sheet's own (#4373).
        let part_images = sheet
            .schematic
            .placed_symbol_images()
            .into_iter()
            .map(|placed| placed.image);
        for image in sheet_images.chain(part_images) {
            if !tried.insert((image.file.clone(), image.hash.clone())) {
                continue;
            }
            match read_image_checked(files, root, &image.file, &image.hash) {
                Ok(bytes) => images.insert(image.file.clone(), image.hash.clone(), bytes.into()),
                Err(why) => left_out.push((image.file.clone(), why)),
            }
        }
    }
    (images, left_out)
}

/// Why a file was left out, plainly (the `pdf` subcommand's notes).
fn reason_text(why: &ImageReadError) -> String {
    match why {
        ImageReadError::Refused(refusal) => refusal.to_string(),
        ImageReadError::Unreadable(reason) => reason.clone(),
        ImageReadError::Changed => "the file changed since it was placed".to_string(),
    }
}

/// Why a file was left out, as the app words it (`read_error_text`), in en-US.
fn job_reason_text(why: &ImageReadError) -> String {
    let id = match why {
        ImageReadError::Unreadable(error) => {
            return Translatable::new(ids::IMAGES_REFUSAL_UNREADABLE)
                .arg("error", error.clone())
                .render_en_us();
        }
        ImageReadError::Changed => ids::IMAGES_REFUSAL_CHANGED,
        ImageReadError::Refused(refusal) => match refusal {
            ImageRefusal::EmptyPath => ids::IMAGES_REFUSAL_EMPTY_PATH,
            ImageRefusal::AbsolutePath(_) => ids::IMAGES_REFUSAL_ABSOLUTE,
            ImageRefusal::LeavesProject(_) => ids::IMAGES_REFUSAL_LEAVES_PROJECT,
            ImageRefusal::TooLarge { bytes, limit } => {
                return Translatable::new(ids::IMAGES_REFUSAL_TOO_LARGE)
                    .arg("bytes", *bytes)
                    .arg("limit", *limit)
                    .render_en_us();
            }
            ImageRefusal::UnknownFormat => ids::IMAGES_REFUSAL_UNKNOWN_FORMAT,
            ImageRefusal::NoSize => ids::IMAGES_REFUSAL_NO_SIZE,
            ImageRefusal::TooManyPixels { width, height } => {
                return Translatable::new(ids::IMAGES_REFUSAL_TOO_MANY_PIXELS)
                    .arg("width", *width)
                    .arg("height", *height)
                    .render_en_us();
            }
            ImageRefusal::ExternalReference(reference) => {
                return Translatable::new(ids::IMAGES_REFUSAL_EXTERNAL)
                    .arg("reference", reference.clone())
                    .render_en_us();
            }
            ImageRefusal::NotARegularFile => ids::IMAGES_REFUSAL_NOT_A_FILE,
            ImageRefusal::UnsupportedJpegColour => ids::IMAGES_REFUSAL_JPEG_COLOUR,
        },
    };
    Translatable::new(id).render_en_us()
}

/// Per sheet, the `(file, hash)` its images name and cannot show, for the
/// ERC rule `image_file_missing` (#3641). Every sheet of a batch run is a
/// sheet of the project at `dir`, so every image is read against it, by the
/// same check the PDF uses; which reads are made and what they mean per
/// sheet is `signex_erc::missing_images`'s, as in the app's Run ERC.
pub(crate) fn missing_images_by_sheet(
    files: &dyn ProjectFiles,
    dir: &Path,
    sheets: &HashMap<PathBuf, SchematicSheet>,
) -> MissingImages {
    let project_sheets: HashSet<PathBuf> = sheets.keys().cloned().collect();
    let placed = placed_images(
        Some(dir),
        &project_sheets,
        &image_uses(sheets.iter()),
        &HashMap::new(),
        &[],
    );
    let gone: HashSet<ImageKey> = placed
        .to_read()
        .iter()
        .filter(|(root, file, hash)| read_image(files, root, file, hash).is_err())
        .cloned()
        .collect();
    placed.missing_by_sheet(&gone)
}

/// The checked bytes of the image `file` of the project at `root`.
fn read_image(
    files: &dyn ProjectFiles,
    root: &Path,
    file: &str,
    hash: &str,
) -> Result<Vec<u8>, String> {
    read_image_checked(files, root, file, hash).map_err(|why| reason_text(&why))
}

/// [`read_image`] with the reason as the type the app's read gives.
fn read_image_checked(
    files: &dyn ProjectFiles,
    root: &Path,
    file: &str,
    hash: &str,
) -> Result<Vec<u8>, ImageReadError> {
    let path = placed_image_path(root, file).map_err(ImageReadError::Refused)?;
    // A link in the path is the caller's to check (`placed_image_path`).
    if files.escapes_through_symlink(root, &path) {
        return Err(ImageReadError::Refused(ImageRefusal::LeavesProject(
            file.to_string(),
        )));
    }
    let bytes = match files.read_capped(&path, MAX_IMAGE_BYTES) {
        Ok(bytes) => bytes,
        Err(FileError::NotFound) => {
            return Err(ImageReadError::Unreadable(FILE_NOT_THERE.to_string()));
        }
        Err(why) => return Err(ImageReadError::Unreadable(why.to_string())),
    };
    verify_placed_image(&bytes, hash)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use signex_types::image_asset::content_hash;

    use super::read_image;
    use crate::testing::MemoryFiles;

    const SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"></svg>"#;

    #[test]
    fn an_image_inside_the_project_is_read() {
        let files = MemoryFiles::new().with("/work/p/assets/images/a.svg", SVG);

        let bytes = read_image(
            &files,
            Path::new("/work/p"),
            "assets/images/a.svg",
            &content_hash(SVG),
        );

        assert_eq!(bytes, Ok(SVG.to_vec()));
    }

    /// The GUI refuses an image whose folder is a link out of the project;
    /// so does the batch run, and it never reads the file.
    #[test]
    fn an_image_reached_through_a_link_out_of_the_project_is_refused() {
        let files = MemoryFiles::new()
            .with("/work/p/assets/images/a.svg", SVG)
            .escaping("/work/p/assets");

        let why = read_image(
            &files,
            Path::new("/work/p"),
            "assets/images/a.svg",
            &content_hash(SVG),
        )
        .expect_err("refused");

        assert!(why.contains("leaves the project folder"), "{why}");
    }
}
