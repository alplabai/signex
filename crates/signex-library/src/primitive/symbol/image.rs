//! Pictures in library symbols (#4367). A picture is a
//! [`SymbolGraphicKind::Image`] holding the sheet image's fields
//! ([`SchImage`]); its file is stored once under the library root, at
//! `assets/images/<sha256>.<ext>`, and the symbol names it by that path and
//! the content hash. A part placed in a project draws the same path of the
//! project, where the placement copies it. Rules: docs/LIBRARY_FORMAT.md,
//! section 3.4, and docs/SCHEMATIC_IMAGES.md, "Images in library symbols".

use signex_types::image_asset::{IMAGE_ASSET_DIR, ImageFormat};
use signex_types::schematic::SchImage;

use super::{Symbol, SymbolFile, SymbolGraphicKind};

/// Written when any symbol of the file holds a picture. A build that reads up
/// to v5 has no `image` kind and refuses the file by name, rather than open
/// it and drop the picture.
pub(super) const SYMBOL_FILE_FORMAT_TOKEN_V6: &str = "snxsym/v6";

/// Whether any symbol of `file` holds a picture.
pub(super) fn file_has_images(file: &SymbolFile) -> bool {
    file.symbols.iter().any(|s| s.images().next().is_some())
}

/// The library path a picture of `format` with content `hash` is stored at:
/// `assets/images/<hash>.<ext>`. Named by content, so the same picture in two
/// symbols is one file, and the same path in a project holds the same bytes.
#[must_use]
pub fn symbol_picture_path(hash: &str, format: ImageFormat) -> String {
    format!("{IMAGE_ASSET_DIR}/{hash}.{}", format.extension())
}

impl Symbol {
    /// The pictures of the symbol, every unit and body style.
    pub fn images(&self) -> impl Iterator<Item = &SchImage> {
        self.graphics.iter().filter_map(|g| match &g.kind {
            SymbolGraphicKind::Image(image) => Some(image),
            _ => None,
        })
    }
}
