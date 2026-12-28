//! The pictures a symbol carries when it is copied into another library
//! (#4367): Copy into library from a file in no library, and a Save As of a
//! symbol file into another library. Each picture its symbols name is read
//! from the folder the source file reads its pictures from
//! (`symbol_library_root`), its content checked against its hash, then
//! written into the target library before the symbol, so a symbol never
//! lands naming a picture its library lacks. A picture that cannot be read
//! refuses the copy. The source read goes through the library's folder read
//! (`signex_library::picture_asset::read_folder_picture`), not an open
//! library's adapter: see docs/SCHEMATIC_IMAGES.md, "Not yet covered".
//! Blocking IO: call it from a worker.

use std::path::Path;
use std::sync::Arc;

use signex_library::adapter::CommitOutcome;
use signex_library::picture_asset::{PictureFile, read_folder_picture};
use signex_library::primitive::Symbol;

/// `(file, bytes)` of every distinct picture of `symbols`, read from the
/// folder `root`; the first one that cannot be read, or that holds other
/// content than its hash, is named in the error.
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
            let unreadable = |why: String| {
                format!(
                    "the picture {} of symbol {} could not be read ({why})",
                    image.file, symbol.name
                )
            };
            let bytes = read_folder_picture(root, &image.file)
                .map_err(|error| unreadable(error.to_string()))?;
            signex_output::svg::verify_placed_image(&bytes, &image.hash)
                .map_err(|error| unreadable(format!("{error:?}")))?;
            out.push((image.file.clone(), Arc::from(bytes)));
        }
    }
    Ok(out)
}

/// Say in Messages that the pictures stored into `library` are on disk but
/// not committed; they stay in its uncommitted changes until a commit lands.
pub(crate) fn report_picture_commit(library: &str, outcome: &CommitOutcome) {
    if let CommitOutcome::NotCommitted { reason } = outcome {
        // The library leads: the Messages panel cuts long lines.
        crate::diagnostics::log_warning(format!(
            "{library}: the symbol's pictures are saved but not committed ({reason}); \
             Commit now records them."
        ));
    }
}

/// Whether a symbol file at `from` and one at `to` read their pictures from
/// one folder, so nothing needs to be carried. Compared as written: two
/// spellings of one folder only cost a store that finds the same bytes.
pub(crate) fn same_picture_folder(from: &Path, to: &Path) -> bool {
    crate::app::images::symbol_library_root(from) == crate::app::images::symbol_library_root(to)
}

#[cfg(test)]
#[path = "symbol_pictures_tests.rs"]
mod tests;
