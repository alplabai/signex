//! Golden SVG helpers shared by the integration tests.
//!
//! A golden is written with `UPDATE_GOLDEN=1` and compared byte for byte
//! otherwise. Regenerate only for an intended drawing change, and review
//! the SVG diff:
//!
//! ```text
//! UPDATE_GOLDEN=1 cargo test -p signex-wavedrom --test golden
//! ```

#![allow(dead_code)]

use std::path::{Path, PathBuf};

use signex_wavedrom::{RenderOptions, Theme, render};

pub fn crate_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The input files of `suite` (`testdata/<suite>/*.json5`), by stem.
pub fn inputs(suite: &str) -> Vec<(String, PathBuf)> {
    let dir = crate_dir().join("testdata").join(suite);
    let mut inputs: Vec<(String, PathBuf)> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json5"))
        .filter_map(|path| {
            let stem = path.file_stem()?.to_str()?.to_string();
            Some((stem, path))
        })
        .collect();
    inputs.sort();
    inputs
}

/// The goldens of `suite` (`tests/golden/<suite>/*.svg`), by stem.
pub fn goldens(suite: &str) -> Vec<String> {
    let dir = crate_dir().join("tests/golden").join(suite);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut stems: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "svg"))
        .filter_map(|path| Some(path.file_stem()?.to_str()?.to_string()))
        .collect();
    stems.sort();
    stems
}

pub fn read_input(suite: &str, name: &str) -> String {
    let path = crate_dir()
        .join("testdata")
        .join(suite)
        .join(format!("{name}.json5"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The theme and options a golden is drawn with, read from its name:
/// `dark_*` uses the dark theme, `filled_*` a filled background and
/// `highlighted_*` highlights lane 1.
pub fn style_for(name: &str) -> (Theme, RenderOptions) {
    let mut theme = if name.starts_with("dark_") {
        Theme::dark()
    } else {
        Theme::light()
    };
    if name.starts_with("filled_") {
        theme.background = Some(theme.surface);
    }
    let mut options = RenderOptions::default();
    if name.starts_with("highlighted_") {
        options.highlight_lanes = vec![1];
    }
    (theme, options)
}

/// Draws input `name` of `suite`.
pub fn draw(suite: &str, name: &str) -> String {
    let source = read_input(suite, name);
    let (theme, options) = style_for(name);
    match render(&source, &theme, &options) {
        Ok(rendered) => rendered.svg,
        Err(error) => panic!("{suite}/{name}: {error}"),
    }
}

/// Whether this run rewrites the goldens (`UPDATE_GOLDEN=1`, exactly).
pub fn updating_goldens() -> bool {
    std::env::var_os("UPDATE_GOLDEN").is_some_and(|v| v == "1")
}

/// Writes `svg` as golden `suite/name` under `UPDATE_GOLDEN=1`, else
/// compares it with the golden.
pub fn check_golden(suite: &str, name: &str, svg: &str) {
    if let Err(error) = roxmltree::Document::parse(svg) {
        panic!("{suite}/{name} is not well-formed XML: {error}");
    }
    let path = crate_dir()
        .join("tests/golden")
        .join(suite)
        .join(format!("{name}.svg"));
    if updating_goldens() {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).expect("the golden folder");
        }
        std::fs::write(&path, svg).expect("the golden writes");
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "{}: {e} (run with UPDATE_GOLDEN=1 to write it)",
            path.display()
        )
    });
    assert!(
        svg == expected,
        "{suite}/{name} differs from its golden (an intended change: rerun with UPDATE_GOLDEN=1 and review the diff)"
    );
}
