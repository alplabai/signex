//! The pictures a symbol carries when it is copied into another library
//! (#4367): Copy into library from a file in no library, and a Save As of a
//! symbol file into another library. Each picture its symbols name is read
//! from the folder the source file reads its pictures from
//! (`symbol_library_root`) and checked as a placed image file is, then
//! written into the target library before the symbol, so a symbol never
//! lands naming a picture its library lacks. A picture that cannot be read
//! refuses the copy. Blocking IO: call it from a worker.

use std::path::Path;

use signex_library::picture_asset::PictureFile;
use signex_library::primitive::Symbol;

/// `(file, bytes)` of every distinct picture of `symbols`, read from the
/// folder `root`; the first one that cannot be read is named in the error.
pub(crate) fn carried_pictures<'a>(
    root: &Path,
    symbols: impl IntoIterator<Item = &'a Symbol>,
) -> Result<Vec<PictureFile>, String> {
    let mut out: Vec<PictureFile> = Vec::new();
    for symbol in symbols {
        for image in symbol.images() {
            if out.iter().any(|(file, _)| *file == image.file) {
                continue;
            }
            let read = crate::app::images::read::read_placed_image(root, &image.file, &image.hash);
            let (_, bytes) = read.map_err(|error| {
                format!(
                    "the picture {} of symbol {} could not be read ({error:?})",
                    image.file, symbol.name
                )
            })?;
            out.push((image.file.clone(), bytes));
        }
    }
    Ok(out)
}

/// Whether a picture of a symbol file at `from` is already where a symbol
/// file at `to` reads it: both read their pictures from one folder.
pub(crate) fn same_picture_folder(from: &Path, to: &Path) -> bool {
    let (from, to) = (
        crate::app::images::symbol_library_root(from),
        crate::app::images::symbol_library_root(to),
    );
    from == to
        || matches!(
            (from.canonicalize(), to.canonicalize()),
            (Ok(a), Ok(b)) if a == b
        )
}
