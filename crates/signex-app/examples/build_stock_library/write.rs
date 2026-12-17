//! Writing the generated library to disk, leaving every file whose content
//! is already right exactly as it is (#3472).
//!
//! The committed files are the source of truth (#1892). A reseed with
//! `--force` therefore touches a file only when its content changed:
//!
//! - a file with identical bytes is not written;
//! - a footprint that differs from the committed file only in its
//!   `format = "snxfpt/…"` line keeps the committed token. The writer picks
//!   the lowest token that holds the content (`FootprintFile::format_token`),
//!   and 19 stock footprints were committed under the older `snxfpt/1`, which
//!   reads the same content as `snxfpt/1.1`;
//! - any other difference writes the generated text, token included.
//!
//! Policy: docs/STOCK_LIBRARY.md, "Adding a part".

use std::error::Error;
use std::path::Path;

use signex_types::atomic_io::atomic_write;

use super::symbols::RenderedSymbol;
use super::{RenderedStockFile, manifest, symbols};

/// Start of the format line every `.snxfpt` file opens with.
const FORMAT_LINE_PREFIX: &str = "format = \"snxfpt/";

/// `text` without its `format = "snxfpt/…"` line: the content a token names.
pub fn without_format_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut dropped = false;
    for line in text.split_inclusive('\n') {
        if !dropped && line.starts_with(FORMAT_LINE_PREFIX) {
            dropped = true;
            continue;
        }
        out.push_str(line);
    }
    out
}

/// Write `bytes` to `path` unless the file already holds them. Returns
/// whether the file was written.
fn write_if_changed(path: &Path, bytes: &[u8]) -> Result<bool, Box<dyn Error>> {
    if std::fs::read(path).is_ok_and(|current| current == bytes) {
        return Ok(false);
    }
    atomic_write(path, bytes)?;
    Ok(true)
}

/// Write one footprint, keeping the committed file (and so its token) when
/// only the token differs. Returns whether the file was left as committed.
fn write_footprint(path: &Path, text: &str) -> Result<bool, Box<dyn Error>> {
    let same_content = std::fs::read_to_string(path)
        .is_ok_and(|committed| without_format_line(&committed) == without_format_line(text));
    if same_content {
        return Ok(true);
    }
    atomic_write(path, text.as_bytes())?;
    Ok(false)
}

/// Write the whole stock library under `root`: the `Stock.snxlib`
/// manifest, the `symbols/` set and the footprints. Pure function of
/// the id tables, so a rerun rewrites identical bytes, and a rerun over the
/// committed library changes no file. Never runs `git init`: the bundled tree
/// is a plain directory inside the Signex repo.
pub fn write_library(root: &Path) -> Result<WrittenLibrary, Box<dyn Error>> {
    let footprints = root.join("footprints");
    std::fs::create_dir_all(&footprints)?;
    let symbols_dir = root.join("symbols");
    std::fs::create_dir_all(&symbols_dir)?;
    let mut symbols_rendered = symbols::render_all()?;
    for sym in &mut symbols_rendered {
        sym.written = write_if_changed(&symbols_dir.join(&sym.file_name), sym.text.as_bytes())?;
    }
    let manifest_written = write_if_changed(
        &root.join(manifest::SNXLIB_FILE_NAME),
        manifest::render_manifest()?.as_bytes(),
    )?;
    let mut footprints_rendered = super::render_all()?;
    for file in &mut footprints_rendered {
        file.kept_committed = write_footprint(&footprints.join(&file.file_name), &file.text)?;
    }
    Ok(WrittenLibrary {
        footprints: footprints_rendered,
        symbols: symbols_rendered,
        manifest_written,
    })
}

/// What [`write_library`] rendered and which files it wrote.
pub struct WrittenLibrary {
    /// Every footprint; `kept_committed` says which were left as they were.
    pub footprints: Vec<RenderedStockFile>,
    /// Every symbol; `written` says which were written.
    pub symbols: Vec<RenderedSymbol>,
    /// Whether the `Stock.snxlib` manifest was written.
    pub manifest_written: bool,
}
