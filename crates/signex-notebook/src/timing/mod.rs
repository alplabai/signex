//! Timing diagrams in a notebook (#3522): a `#wavedrom(label: "...")[```json
//! ... ```]` block holds WaveJSON, which `signex-wavedrom` draws as SVG.
//! This module finds the blocks ([`timing_blocks`]), draws them for the
//! page ([`TimingCache`], [`draw_timings`]) in the page's print theme
//! ([`page_theme`]), draws one as SVG to copy or save ([`timing_svg`])
//! and writes a new block ([`block_text`]). A file that
//! holds a block is written as `snxnbk/1.1` ([`has_timing_block`]).
//! Rules: `docs/WAVEFORMS.md` and `docs/FORMAT_VERSIONS.md`.

mod cache;
mod page;
mod svg;
mod theme;

use std::collections::BTreeSet;

use crate::fenced::{
    FencedKind, FencedProblem, calls_function, column_of, fence_for, fenced_calls, line_of,
};
use crate::outline::Outline;
use crate::sources::NotebookSources;

pub use cache::{TimingCache, draw_timings};
pub use page::{PageTiming, PageTimings, TimingDrawing, TimingError, TimingKind, TimingWarning};
pub use svg::{TimingSvgError, timing_svg};
pub use theme::{greyed_theme, page_theme};

/// The Typst function of a timing block.
pub const TIMING_FUNCTION: &str = "wavedrom";
/// The language a timing block's raw block names.
pub const TIMING_LANGUAGE: &str = "json";
/// The named arguments a timing block takes besides `label:`.
const TIMING_ARGUMENTS: [&str; 1] = ["caption"];

/// What a new signal diagram starts with.
pub const TIMING_SKELETON: &str = r#"{ "signal": [
  { "name": "clk", "wave": "p......." }
] }"#;
/// What a new register diagram starts with.
pub const REGISTER_SKELETON: &str = r#"{ "reg": [
  { "bits": 8, "name": "" }
] }"#;

/// One `#wavedrom` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimingBlock {
    /// The file it is in, as a path inside the notebook folder.
    pub file: String,
    /// Its `label:`, which names it to the page and the commands.
    pub label: String,
    /// The 1-based line the `#wavedrom` is on.
    pub line: u32,
    /// The 1-based file line and column (in characters) the WaveJSON
    /// starts at.
    pub source_line: u32,
    pub source_column: u32,
    /// The WaveJSON, as written between the fences.
    pub source: String,
}

impl TimingBlock {
    /// The file line and column of `at`, a place in the WaveJSON. Columns
    /// count characters, as `signex-wavedrom` does.
    pub fn file_position(&self, at: signex_wavedrom::Position) -> (u32, u32) {
        let line = self.source_line.saturating_add(at.line.max(1) - 1);
        let column = if at.line <= 1 {
            self.source_column.saturating_add(at.column.max(1) - 1)
        } else {
            at.column
        };
        (line, column)
    }
}

/// A `#wavedrom` call that is not a block that can be drawn, or an argument
/// of one that is ignored.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct TimingProblem {
    pub file: String,
    pub line: u32,
    pub kind: TimingProblemKind,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TimingProblemKind {
    /// No `label:`; the block is not drawn and its page says so.
    NoLabel,
    /// A `label:` that is not a quoted string; the block is not drawn.
    LabelNotText,
    /// A second block with a label already used; only the first is drawn.
    DuplicateLabel { label: String },
    /// No ```` ```json ```` raw block in the body.
    NoSource,
    /// The raw block names another language.
    NotJson { language: String },
    /// An argument a block does not take; it is ignored.
    UnknownArgument { argument: String },
}

fn problem_kind(problem: FencedProblem) -> TimingProblemKind {
    match problem {
        FencedProblem::NoLabel => TimingProblemKind::NoLabel,
        FencedProblem::LabelNotText => TimingProblemKind::LabelNotText,
        FencedProblem::DuplicateLabel { label } => TimingProblemKind::DuplicateLabel { label },
        FencedProblem::NoSource => TimingProblemKind::NoSource,
        FencedProblem::WrongLanguage { language } => TimingProblemKind::NotJson { language },
        FencedProblem::UnknownArgument { argument } => {
            TimingProblemKind::UnknownArgument { argument }
        }
    }
}

/// The blocks of the file text `source` at `file`, in source order, and
/// what kept a call from being a block. Labels are unique within the list.
pub fn timing_blocks_in(file: &str, source: &str) -> (Vec<TimingBlock>, Vec<TimingProblem>) {
    read_blocks(file, source, &mut BTreeSet::new())
}

/// The blocks of every notebook file of `sources`, by path, and their
/// problems. A label is unique across the files: the first, by path, is
/// drawn.
pub fn timing_blocks(sources: &NotebookSources) -> (Vec<TimingBlock>, Vec<TimingProblem>) {
    let mut seen = BTreeSet::new();
    let (mut blocks, mut problems) = (Vec::new(), Vec::new());
    let is_notebook = |path: &&str| path.ends_with(&format!(".{}", crate::NOTEBOOK_EXTENSION));
    for path in sources.paths().filter(is_notebook) {
        let text = String::from_utf8_lossy(sources.get(path).unwrap_or_default());
        let (found, wrong) = read_blocks(path, &text, &mut seen);
        blocks.extend(found);
        problems.extend(wrong);
    }
    (blocks, problems)
}

/// True when the Typst `body` calls `#wavedrom` anywhere: a build that
/// reads only `snxnbk/1` cannot compile it, so its file takes
/// `snxnbk/1.1`.
pub fn has_timing_block(body: &str) -> bool {
    calls_function(body, TIMING_FUNCTION)
}

/// A new block labelled `label` holding `source`, with a fence its source
/// cannot close; reading it back gives `source` unchanged.
pub fn block_text(label: &str, source: &str) -> String {
    let fence = fence_for(source);
    let open = format!(
        "#{TIMING_FUNCTION}(label: {})[",
        crate::reference::quote(label)
    );
    format!("{open}\n{fence}{TIMING_LANGUAGE}\n{source}\n{fence}\n]\n")
}

/// `base`, or the first of `base-2`, `base-3`, … that no timing block of
/// `outline` is labelled: a new block's label never takes another's
/// drawing.
pub(crate) fn free_label(base: &str, outline: &Outline) -> String {
    let taken: BTreeSet<&str> = outline.timing_labels().collect();
    if !taken.contains(base) {
        return base.to_string();
    }
    (2u32..)
        .map(|n| format!("{base}-{n}"))
        .find(|label| !taken.contains(label.as_str()))
        .unwrap_or_else(|| base.to_string())
}

fn read_blocks(
    file: &str,
    source: &str,
    seen: &mut BTreeSet<String>,
) -> (Vec<TimingBlock>, Vec<TimingProblem>) {
    let kind = FencedKind {
        function: TIMING_FUNCTION,
        language: TIMING_LANGUAGE,
        arguments: &TIMING_ARGUMENTS,
    };
    let (found, wrong) = fenced_calls(source, &kind, seen);
    let problems = wrong
        .into_iter()
        .map(|(line, problem)| TimingProblem {
            file: file.to_string(),
            line,
            kind: problem_kind(problem),
        })
        .collect();
    let blocks = found
        .into_iter()
        .map(|call| TimingBlock {
            file: file.to_string(),
            label: call.label,
            line: call.line,
            source_line: line_of(source, call.offset),
            source_column: column_of(source, call.offset),
            source: call.text,
        })
        .collect();
    (blocks, problems)
}
