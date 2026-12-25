//! A timing block's drawing as SVG (#3522, mockup row 230, Q-N8): the print
//! theme on a transparent background, as the PDF shows it. The same text
//! is what Copy as SVG puts on the clipboard, what Save SVG… writes and
//! what `notebook_timing_svg` answers or writes to its `path`.

use std::path::Path;

use serde_json::{Value, json};
use signex_i18n::{Translatable, ids};
use signex_notebook::NotebookSources;
use signex_notebook::timing::{TimingSvgError, timing_svg};

use crate::app::notebook_measurements::{NotebookPlace, write_bytes};
use crate::app::notebook_project::because;

/// The SVG of the block labelled `label` in any notebook file of
/// `sources`, or why there is none: no block has the label, or its
/// WaveJSON does not read (its file line and column).
pub(crate) fn svg_of(sources: &NotebookSources, label: &str) -> Result<String, Translatable> {
    let is_notebook =
        |path: &&str| path.ends_with(&format!(".{}", signex_notebook::NOTEBOOK_EXTENSION));
    for path in sources.paths().filter(is_notebook) {
        let text = String::from_utf8_lossy(sources.get(path).unwrap_or_default());
        match timing_svg(&text, label) {
            Ok(svg) => return Ok(svg),
            Err(TimingSvgError::NoBlock { .. }) => continue,
            Err(TimingSvgError::Source(error)) => {
                let why = format!(
                    "{path}, line {}, column {}: {}",
                    error.line, error.column, error.kind
                );
                return Err(Translatable::new(ids::NOTEBOOK_TAB_CMD_TIMING_NOT_DRAWN)
                    .arg("label", label.to_string())
                    .arg("why", why));
            }
        }
    }
    Err(Translatable::new(ids::NOTEBOOK_TAB_CMD_TIMING_NO_LABEL).arg("value", label.to_string()))
}

/// Blocking: write `svg` to `path`, replacing a file that is there; with
/// `confine` (a headless or agent run) only inside that project folder,
/// through no link. The notebook jobs' one writer.
pub(crate) fn write_svg(confine: Option<&Path>, path: &Path, svg: &str) -> Result<(), String> {
    let place = NotebookPlace {
        folder: path.parent().unwrap_or(path),
        confine,
        // An export: it is written where the caller named it.
        plans_writes: false,
    };
    write_bytes(&place, path.to_path_buf(), svg.as_bytes().to_vec()).map_err(|e| e.to_string())
}

/// Blocking: `notebook_timing_svg`'s answer for `sources`: `{label, svg}`
/// without a `path`, `{label, path, bytes}` once it is written there.
pub(crate) fn timing_svg_answer(
    sources: &NotebookSources,
    label: &str,
    path: Option<&Path>,
    confine: Option<&Path>,
) -> Result<Value, Translatable> {
    let svg = svg_of(sources, label)?;
    let Some(path) = path else {
        return Ok(json!({ "label": label, "svg": svg }));
    };
    write_svg(confine, path, &svg).map_err(|why| {
        because(format!(
            "the timing diagram {label} was not written to {}: {why}",
            path.display()
        ))
    })?;
    Ok(json!({
        "label": label,
        "path": path.display().to_string(),
        "bytes": svg.len(),
    }))
}
