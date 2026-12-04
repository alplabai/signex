//! A read diagram: everything that can fail is done here, so drawing it
//! with any theme cannot fail.

use crate::error::{Error, Span, Warning};
use crate::json5;
use crate::resolve::{self, Resolved};
use crate::source::{self, SignalSource};
use crate::wave::{self, LaneBricks};

/// What kind of diagram a source holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DiagramKind {
    /// Signals: `{signal: [...]}`.
    Signal,
}

/// A lane's name and where it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaneName {
    /// The lane's position, top to bottom, spacers included.
    pub index: usize,
    /// The name as plain text; empty for a spacer or an unnamed lane.
    pub name: String,
    /// The names of the groups around it, outermost first.
    pub group_path: Vec<String>,
    /// The lane object in the source.
    pub span: Span,
}

/// A WaveJSON source that was read without error.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub(crate) source: SignalSource,
    pub(crate) resolved: Resolved,
    pub(crate) lanes: Vec<LaneBricks>,
    pub(crate) warnings: Vec<Warning>,
}

impl Document {
    pub fn kind(&self) -> DiagramKind {
        DiagramKind::Signal
    }

    pub fn lane_names(&self) -> Vec<LaneName> {
        self.source
            .lanes
            .iter()
            .enumerate()
            .map(|(index, lane)| LaneName {
                index,
                name: lane.name.clone().unwrap_or_default(),
                group_path: lane.group_path.clone(),
                span: lane.span,
            })
            .collect()
    }

    /// Things drawn differently from what was probably meant.
    pub fn warnings(&self) -> &[Warning] {
        &self.warnings
    }
}

/// Reads `text`: JSON5 syntax, then the WaveJSON meaning, then the edges
/// and the bricks.
pub fn parse(text: &str) -> Result<Document, Error> {
    let mut warnings = Vec::new();
    let root = json5::parse(text, &mut warnings)?;
    let source = source::read(&root, &mut warnings)?;
    let resolved = resolve::resolve(&source, &mut warnings)?;
    let lanes = wave::lanes(&source.lanes, &source.config, &mut warnings)?;
    Ok(Document {
        source,
        resolved,
        lanes,
        warnings,
    })
}
