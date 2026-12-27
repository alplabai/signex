//! Placed images in a PDF export and its print preview (#1116, mockup row
//! 204): which files the exported sheets' images name, taken in `update`,
//! and their checked bytes, read on the export's or the preview's blocking
//! thread into `PdfOptions::images`. A pick not saved yet is taken from
//! memory; a file that is missing, refused or changed is left out, its image
//! prints as an empty box, and the export says so (#3249). The pictures of
//! placed parts (#4367) are read and said the same way (#4373).

use std::path::PathBuf;
use std::sync::Arc;

use signex_i18n::{I18n, RenderTranslatable, Translatable, ids};
use signex_output::svg::ExportImages;
use signex_types::schematic::{SchDrawing, SchImage};

use crate::app::Signex;

/// What the reads gave: the bytes by file and hash, and one warning per
/// file left out.
#[derive(Debug, Default)]
pub(crate) struct ReadImages {
    pub(crate) images: ExportImages,
    pub(crate) warnings: Vec<String>,
}

/// The Messages line for the image files a PDF printed as empty boxes
/// because it could not embed their picture; `None` when there are none.
pub(crate) fn blank_images_warning(files: &[String]) -> Option<String> {
    if files.is_empty() {
        return None;
    }
    Some(
        Translatable::new(ids::IMAGES_PDF_BLANK)
            .arg("count", files.len())
            .arg("files", files.join(", "))
            .render_en_us(),
    )
}

/// The image files an export reads, and the ones it already has.
#[derive(Debug, Default)]
pub(crate) struct ExportImageReads {
    /// `(folder, file, hash)`: the file relative to the folder.
    reads: Vec<(PathBuf, String, String)>,
    /// `(file, hash, bytes)` of the picks a save will copy.
    ready: Vec<(String, String, Arc<[u8]>)>,
}

impl ExportImageReads {
    /// The bytes of every file that passes the checks, and a warning for
    /// each that does not. Blocking: it reads the files.
    pub(crate) fn read(self) -> ReadImages {
        let mut out = ReadImages::default();
        for (file, hash, bytes) in self.ready {
            out.images.insert(file, hash, bytes);
        }
        let i18n = I18n::en_us();
        for (root, file, hash) in self.reads {
            match super::read::read_placed_image(&root, &file, &hash) {
                Ok((_, bytes)) => out.images.insert(file, hash, bytes),
                Err(error) => out.warnings.push(
                    Translatable::new(ids::IMAGES_PDF_LEFT_OUT)
                        .arg("file", file)
                        .arg("reason", super::read_error_text(&i18n, &error))
                        .render_en_us(),
                ),
            }
        }
        out
    }

    /// `options` with the bytes of every file that passes the checks, and
    /// the warnings of the files left out. Blocking: it reads the files.
    pub(crate) fn into_options(
        self,
        mut options: signex_output::PdfOptions,
    ) -> (signex_output::PdfOptions, Vec<String>) {
        let read = self.read();
        options.images = read.images;
        (options, read.warnings)
    }

    /// How many files it reads and has.
    #[cfg(test)]
    pub(crate) fn counts(&self) -> (usize, usize) {
        (self.reads.len(), self.ready.len())
    }
}

impl Signex {
    /// The image files the sheets of `ctx` name, each with the folder it is
    /// relative to; a pick waiting for its save comes with its bytes.
    pub(crate) fn export_image_reads(
        &self,
        ctx: &signex_output::ExportContext,
    ) -> ExportImageReads {
        export_image_reads(self, ctx)
    }
}

fn export_image_reads(app: &Signex, ctx: &signex_output::ExportContext) -> ExportImageReads {
    let mut out = ExportImageReads::default();
    for sheet in &ctx.sheets {
        let root = app.image_root(&sheet.path);
        let sheet_images = sheet.schematic.drawings.iter().filter_map(|d| match d {
            SchDrawing::Image(image) => Some(image),
            _ => None,
        });
        // The pictures of the placed parts read as the sheet's own do
        // (#4373): a missing one gets the same line.
        let part_images =
            (sheet.schematic.placed_symbol_images().into_iter()).map(|placed| placed.image);
        for image in sheet_images.chain(part_images) {
            out.want(app, &root, image);
        }
    }
    out
}

impl ExportImageReads {
    /// Take `image` once: from a copy a save will write, else to be read
    /// from the project at `root`.
    fn want(&mut self, app: &Signex, root: &std::path::Path, image: &SchImage) {
        let waiting = app
            .document_state
            .image_copies
            .iter()
            .find(|copy| copy.file == image.file && copy.hash == image.hash);
        if let Some(copy) = waiting {
            let entry = (
                copy.file.clone(),
                copy.hash.clone(),
                Arc::clone(&copy.bytes),
            );
            if !self
                .ready
                .iter()
                .any(|(f, h, _)| *f == entry.0 && *h == entry.1)
            {
                self.ready.push(entry);
            }
            return;
        }
        let read = (root.to_path_buf(), image.file.clone(), image.hash.clone());
        if !self.reads.contains(&read) {
            self.reads.push(read);
        }
    }
}
