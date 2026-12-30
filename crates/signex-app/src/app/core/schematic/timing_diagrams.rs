//! A timing diagram on a sheet (#3522): what a new one holds, what an edit of
//! one makes of it, and what a command answers. Every edit stores the size of
//! the source it ends with, so the hit test and the selection box are the
//! drawing's box; a source that does not read keeps the size of its last good
//! drawing.

use serde_json::{Value, json};
use signex_output::timing::{timing_frame_mm, timing_size_mm};
use signex_types::schematic::{
    Point, SchTimingDiagram, SchematicSheet, TIMING_SCALE_MAX_PERCENT, TIMING_SCALE_MIN_PERCENT,
};
use signex_wavedrom::{Template, templates};
use uuid::Uuid;

/// What a diagram placed on a sheet starts with: the notebook's skeleton,
/// one lane `clk`, pretty-printed over four lines (Caner, 2026-12-05).
pub(crate) const SHEET_TIMING_SKELETON: &str = r#"{ "signal": [
  { "name": "clk",
    "wave": "p......." }
] }"#;

/// The template `id` of `signex_wavedrom::templates()`.
#[must_use]
pub(crate) fn template_named(id: &str) -> Option<&'static Template> {
    templates().iter().find(|template| template.id == id)
}

/// Why `id` names no template, with the ids that do.
#[must_use]
pub(crate) fn unknown_template(id: &str) -> String {
    let known: Vec<&str> = templates().iter().map(|template| template.id).collect();
    format!(
        "no timing template `{id}`; the templates are {}",
        known.join(", ")
    )
}

/// The diagram `id` on `sheet`.
pub(crate) fn timing_diagram_in(sheet: &SchematicSheet, id: Uuid) -> Option<&SchTimingDiagram> {
    sheet.timing_diagrams().find(|diagram| diagram.uuid == id)
}

/// A new upright diagram at 100 % holding `source`, its top-left corner at
/// `at`, sized as it draws with the text em `text_mm`. A source that does not
/// read has no drawing yet: it takes the skeleton's size, so it has a box to
/// pick and select.
pub(crate) fn new_diagram(id: Uuid, at: Point, source: String, text_mm: f64) -> SchTimingDiagram {
    let size = timing_size_mm(&source, text_mm)
        .or_else(|_| timing_size_mm(SHEET_TIMING_SKELETON, text_mm))
        .unwrap_or([0.0, 0.0]);
    SchTimingDiagram::new(id, at, source, size)
}

/// What one edit sets; `None` leaves a field as it is.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct TimingEdit {
    pub(crate) source: Option<String>,
    pub(crate) scale_percent: Option<u16>,
    /// Quarter turns clockwise, 0 to 3; the top-left corner stays put.
    pub(crate) rotation: Option<u8>,
    /// Empty is unnamed.
    pub(crate) name: Option<String>,
    pub(crate) position: Option<Point>,
}

impl TimingEdit {
    /// Whether it sets nothing.
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// `diagram` with `edit` applied, its size that of the source it ends with
/// drawn with the text em `text_mm`.
#[must_use]
pub(crate) fn edited(
    diagram: &SchTimingDiagram,
    edit: &TimingEdit,
    text_mm: f64,
) -> SchTimingDiagram {
    let mut next = diagram.clone();
    if let Some(source) = &edit.source {
        next.source.clone_from(source);
    }
    if let Some(scale) = edit.scale_percent {
        next.scale_percent = scale.clamp(TIMING_SCALE_MIN_PERCENT, TIMING_SCALE_MAX_PERCENT);
    }
    if let Some(rotation) = edit.rotation {
        next.rotation = rotation % 4;
    }
    if let Some(name) = &edit.name {
        next.name = name.trim().to_string();
    }
    if let Some(position) = edit.position {
        next.position = position;
    }
    next.size_mm = timing_frame_mm(&next, text_mm);
    next
}

/// What an edit or a placement answers: the diagram as it stands, with the
/// `error` of a source that does not read.
#[must_use]
pub(crate) fn timing_answer(diagram: &SchTimingDiagram, changed: bool) -> Value {
    let read = signex_wavedrom::parse(&diagram.source);
    let mut answer = json!({
        "id": diagram.uuid.to_string(),
        "changed": changed,
        "name": diagram.name,
        "position": [diagram.position.x, diagram.position.y],
        "rotation": u16::from(diagram.rotation % 4) * 90,
        "scale": diagram.scale_percent,
        "size": diagram.size_mm,
        "lanes": read.as_ref().map_or(0, |document| document.lane_names().len()),
    });
    if let Err(error) = read {
        answer["error"] = json!(error.to_string());
    }
    answer
}
