//! The timing blocks of an export (Q-N7): drawn with the tab's cache when
//! the caller has one, so a block whose source does not read prints its
//! last good drawing greyed with its error line, and listed in the summary.
//! The export is never refused for one.

use serde::Serialize;

use crate::sources::NotebookSources;
use crate::timing::{PageTimings, TimingCache, TimingError, timing_blocks};

/// A timing block whose WaveJSON does not read, as the export summary
/// lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BrokenTimingBlock {
    pub label: String,
    /// The 1-based file line of the error.
    pub line: usize,
    /// What is wrong, as the page prints it after the line and column.
    pub message: String,
}

impl BrokenTimingBlock {
    fn of(error: &TimingError) -> Self {
        Self {
            label: error.label.clone(),
            line: usize::try_from(error.line).unwrap_or(usize::MAX),
            message: error.kind.to_string(),
        }
    }
}

/// What the timing blocks of `sources` print, drawn from a copy of `cache`
/// (a fresh one for `None`), and the blocks that do not read.
pub(super) fn export_timings(
    sources: &NotebookSources,
    cache: Option<&TimingCache>,
    print_source: bool,
) -> (PageTimings, Vec<BrokenTimingBlock>) {
    let (blocks, _problems) = timing_blocks(sources);
    let mut cache = cache.cloned().unwrap_or_default();
    let drawing = cache.draw(&blocks, print_source);
    let broken = drawing.errors.iter().map(BrokenTimingBlock::of).collect();
    (drawing.page, broken)
}
