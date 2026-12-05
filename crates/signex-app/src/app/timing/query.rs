//! `query_timing_diagrams document=<sheet>` (#3522 W6): every timing
//! diagram of the sheet with its name, kind, place, size, whether its
//! source reads, its warnings, and each lane with the net it stands for and
//! how (`signex_net::link_lanes`). Read from the sheet and the source, never
//! from a drawing, so a headless run answers the same. See
//! `docs/CLI.md`, "Timing diagrams".

use std::path::Path;

use serde_json::{Value, json};
use signex_net::LaneLink;
use signex_types::schematic::SchTimingDiagram;

use super::lanes::{lanes_of, links_of};
use crate::app::Signex;

fn lane_json(link: &LaneLink) -> Value {
    json!({
        "index": link.lane,
        "name": link.name,
        "net": link.net,
        "how": link.how.key(),
        "candidates": link.candidates,
        "stale_as": link.stale_as,
    })
}

/// The kind word of a source that reads.
fn kind_word(kind: signex_wavedrom::DiagramKind) -> &'static str {
    match kind {
        signex_wavedrom::DiagramKind::Reg => "register",
        _ => "signal",
    }
}

impl Signex {
    /// The answer for the open sheet at `path`.
    pub(crate) fn query_timing_diagrams(&self, path: &Path) -> Result<Value, String> {
        let engine = self
            .document_state
            .engines
            .get(path)
            .ok_or_else(|| format!("{} is not open", path.display()))?;
        let nets = self.lane_net_names(path);
        let diagrams: Vec<Value> = engine
            .document()
            .timing_diagrams()
            .enumerate()
            .map(|(index, diagram)| diagram_json(diagram, index, &nets))
            .collect();
        Ok(json!({ "document": path.display().to_string(), "diagrams": diagrams }))
    }
}

fn diagram_json(diagram: &SchTimingDiagram, index: usize, nets: &signex_net::NetNames) -> Value {
    let parsed = signex_wavedrom::parse(&diagram.source);
    let (kind, head, error, warnings) = match &parsed {
        Ok(document) => (
            Some(kind_word(document.kind())),
            document.head_text().map(str::to_string),
            None,
            document
                .warnings()
                .iter()
                .map(|w| w.kind.to_string())
                .collect(),
        ),
        Err(error) => (None, None, Some(error.to_string()), Vec::new()),
    };
    let lanes = lanes_of(diagram, None);
    let links = links_of(diagram, &lanes, nets);
    json!({
        "id": diagram.uuid.to_string(),
        "name": diagram.display_name(index, head.as_deref()),
        "kind": kind,
        "position": [diagram.position.x, diagram.position.y],
        "rotation": u16::from(diagram.rotation % 4) * 90,
        "scale_percent": diagram.scale_percent,
        "size_mm": diagram.size_mm,
        "locked": diagram.locked,
        "error": error,
        "warnings": warnings,
        "lanes": links.iter().map(lane_json).collect::<Vec<_>>(),
        "bindings": diagram
            .bindings
            .iter()
            .map(|b| json!({ "lane": b.lane, "lane_name": b.lane_name, "net": b.net }))
            .collect::<Vec<_>>(),
    })
}
