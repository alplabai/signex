//! One timing block as standalone SVG text, for Copy as SVG, Save SVG… and
//! the `notebook_timing_svg` command: drawn in the page's print theme on a
//! transparent background (Q-N8), so it reads on whatever it is pasted on.

use signex_wavedrom::RenderOptions;

use super::page::TimingError;
use super::theme::page_theme;
use super::timing_blocks_in;

/// Why a block gave no SVG.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum TimingSvgError {
    /// The text has no drawable block with that label.
    #[error("no timing block is labelled `{label}`")]
    NoBlock { label: String },
    /// The block's WaveJSON does not read.
    #[error("line {}, column {}: {}", .0.line, .0.column, .0.kind)]
    Source(TimingError),
}

/// The block labelled `label` of the notebook file text `source`, drawn as
/// a standalone `<svg>` document. The error's line and column are lines of
/// `source`; its `file` is empty, as the caller knows which text it gave.
pub fn timing_svg(source: &str, label: &str) -> Result<String, TimingSvgError> {
    let (blocks, _) = timing_blocks_in("", source);
    let Some(block) = blocks.into_iter().find(|block| block.label == label) else {
        return Err(TimingSvgError::NoBlock {
            label: label.to_string(),
        });
    };
    match signex_wavedrom::render(&block.source, &page_theme(), &RenderOptions::default()) {
        Ok(rendered) => Ok(rendered.svg),
        Err(error) => {
            let (line, column) = block.file_position(error.span.start);
            Err(TimingSvgError::Source(TimingError {
                file: block.file,
                label: block.label,
                line,
                column,
                kind: error.kind,
            }))
        }
    }
}
