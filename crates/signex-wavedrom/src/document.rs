//! A read diagram: everything that can fail is done here, so drawing it
//! with any theme cannot fail.

use crate::error::{Error, Span, Warning};
use crate::json5;
use crate::resolve::{self, Resolved};
use crate::source::reg::RegSource;
use crate::source::{self, SignalSource};
use crate::wave::{self, LaneBricks};

/// What kind of diagram a source holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DiagramKind {
    /// Signals: `{signal: [...]}`.
    Signal,
    /// A bit-field register: `{reg: [...]}`.
    Reg,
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
    /// A register diagram; the signal parts above are then empty.
    pub(crate) reg: Option<RegSource>,
}

impl Document {
    pub fn kind(&self) -> DiagramKind {
        if self.reg.is_some() {
            DiagramKind::Reg
        } else {
            DiagramKind::Signal
        }
    }

    pub fn lane_names(&self) -> Vec<LaneName> {
        self.source
            .lanes
            .iter()
            .enumerate()
            .map(|(index, lane)| LaneName {
                index,
                name: lane
                    .name
                    .as_ref()
                    .map_or_else(String::new, |name| name.plain().to_string()),
                group_path: lane.group_path.clone(),
                span: lane.span,
            })
            .collect()
    }

    /// The `head` text without style, when it has some: what a sheet calls
    /// an unnamed diagram (`SchTimingDiagram::display_name`).
    pub fn head_text(&self) -> Option<&str> {
        let head = self.source.head.text.as_ref()?.plain().trim();
        (!head.is_empty()).then_some(head)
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
    if let Some(reg) = source::reg::read(&root, &mut warnings)? {
        return Ok(Document {
            source: SignalSource::default(),
            resolved: Resolved::default(),
            lanes: Vec::new(),
            warnings,
            reg: Some(reg),
        });
    }
    let source = source::read(&root, &mut warnings)?;
    let resolved = resolve::resolve(&source, &mut warnings)?;
    let lanes = wave::lanes(&source.lanes, &source.config, &mut warnings)?;
    Ok(Document {
        source,
        resolved,
        lanes,
        warnings,
        reg: None,
    })
}
