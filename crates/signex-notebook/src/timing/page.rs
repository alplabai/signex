//! What the page prints for each timing block: its drawing as an SVG file
//! in the package root and a manifest entry the package's `wavedrom()`
//! reads (`typst/notebook/lib.typ`). The editor's errors and warnings come
//! with it, placed in the file.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};
use signex_wavedrom::{ErrorKind, WarningKind};

/// The manifest's path in the package root.
pub(crate) const TIMINGS_MANIFEST: &str = "derived/timings.json";

/// Every timing block's page content, by label.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PageTimings {
    /// Print each block's WaveJSON above its drawing. Off by default: the
    /// source is hidden in print (the export's source option also sets it).
    pub print_source: bool,
    pub blocks: BTreeMap<String, PageTiming>,
}

/// Whether a block draws signals or a register.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimingKind {
    Timing,
    Register,
}

impl TimingKind {
    /// The name the manifest gives it.
    pub fn token(self) -> &'static str {
        match self {
            Self::Timing => "timing",
            Self::Register => "register",
        }
    }
}

/// One block as printed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageTiming {
    pub kind: TimingKind,
    /// The drawing; `None` when the source never read.
    pub svg: Option<Arc<str>>,
    /// The drawing is the last good one, greyed: the source does not read.
    pub greyed: bool,
    /// Why the source does not read, as the page prints it: `line 217,
    /// column 22: …`, file positions.
    pub error: Option<String>,
    /// The file line of that error: the header then reads "JSON error,
    /// line N" in place of the facts.
    pub error_line: Option<u32>,
    /// The facts at the right of the block's header: `5 lanes`.
    pub facts: String,
}

/// A block whose WaveJSON does not read, placed in its file.
#[derive(Debug, Clone, PartialEq)]
pub struct TimingError {
    pub file: String,
    pub label: String,
    /// 1-based file line and column (in characters) of the error.
    pub line: u32,
    pub column: u32,
    pub kind: ErrorKind,
}

/// Something drawn differently from what was probably meant, placed in its
/// file. It never stops a drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct TimingWarning {
    pub file: String,
    pub label: String,
    pub line: u32,
    pub column: u32,
    pub kind: WarningKind,
}

/// The blocks drawn for one compile: the page content, and the errors and
/// warnings for the editor, in block order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TimingDrawing {
    pub page: PageTimings,
    pub errors: Vec<TimingError>,
    pub warnings: Vec<TimingWarning>,
}

impl PageTimings {
    /// The files the package reads, as (path in the package root, bytes):
    /// `derived/timing/<n>.svg` per drawing (a label is not a safe path)
    /// and the manifest, which is always there.
    pub(crate) fn package_files(&self) -> Vec<(String, Vec<u8>)> {
        let mut files = Vec::new();
        let mut entries = serde_json::Map::new();
        for (index, (label, block)) in self.blocks.iter().enumerate() {
            let svg = block.svg.as_ref().map(|svg| {
                let path = format!("derived/timing/{}.svg", index + 1);
                files.push((path.clone(), svg.as_bytes().to_vec()));
                path
            });
            entries.insert(
                label.clone(),
                json!({
                    "kind": block.kind.token(),
                    "svg": svg,
                    "greyed": block.greyed,
                    "error": block.error,
                    "error_line": block.error_line,
                    "facts": block.facts,
                }),
            );
        }
        let manifest = json!({
            "print_source": self.print_source,
            "blocks": Value::Object(entries),
        });
        files.push((
            TIMINGS_MANIFEST.to_string(),
            manifest.to_string().into_bytes(),
        ));
        files
    }
}
