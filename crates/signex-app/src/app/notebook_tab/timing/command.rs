//! A timing block's drawing as SVG (#3522, mockup row 230, Q-N8): the print
//! theme on a transparent background, as the PDF shows it. The same text
//! is what Copy as SVG puts on the clipboard, what Save SVG… writes to the
//! picked file and what `notebook_timing_svg` answers or writes to its
//! `path`.

use std::path::Path;

use serde_json::{Value, json};
use signex_i18n::{Translatable, ids};
use signex_notebook::NotebookSources;
use signex_notebook::timing::{TimingSvgError, timing_svg};

use crate::app::command_export::FileRefusal;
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

/// `notebook_timing_svg`'s answer for `sources`: `{label, svg}` without a
/// `path`, else `{label, path, bytes}`, which holds once the bytes given
/// with it are written there.
pub(crate) fn timing_svg_answer(
    sources: &NotebookSources,
    label: &str,
    path: Option<&Path>,
) -> Result<(Value, Option<Vec<u8>>), Translatable> {
    let svg = svg_of(sources, label)?;
    let Some(path) = path else {
        return Ok((json!({ "label": label, "svg": svg }), None));
    };
    let answer = json!({
        "label": label,
        "path": path.display().to_string(),
        "bytes": svg.len(),
    });
    Ok((answer, Some(svg.into_bytes())))
}

/// Why the timing diagram `label` was not written to `path`.
pub(crate) fn timing_svg_refused(label: &str, path: &Path, refusal: FileRefusal) -> Translatable {
    let shown = path.display();
    let why = match refusal {
        FileRefusal::Outside(_) => format!(
            "{shown} is outside the project folder (or a link out of it); a confined run does \
             not use it"
        ),
        other => other.worded(|why| why),
    };
    because(format!(
        "the timing diagram {label} was not written to {shown}: {why}"
    ))
}
