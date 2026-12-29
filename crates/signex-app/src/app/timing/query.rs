//! `query_timing_diagrams document=<sheet>` (#3522 W6): every timing
//! diagram of the sheet with its name, kind, place, size, whether its
//! source reads, its warnings, and each lane with the net it stands for and
//! how (`signex_net::link_lanes`). Read from the sheet and the source, never
//! from a drawing, so a headless run answers the same. See
//! `docs/CLI.md`, "Timing diagrams".

use std::path::Path;

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable as _;
use signex_net::{LaneLink, NetNames};
use signex_types::schematic::SchTimingDiagram;

use super::lanes::{lanes_of, links_of, not_checked};
use crate::app::Signex;

/// One lane; `not_checked` says why a bound net was not checked (#3575 S4).
fn lane_json(link: &LaneLink, nets: &NetNames) -> Value {
    let unchecked = link.unchecked.then(|| not_checked(nets.closed_sheets));
    json!({
        "index": link.lane,
        "name": link.name,
        "net": link.net,
        "how": link.how.key(),
        "candidates": link.candidates,
        "stale_as": link.stale_as,
        "not_checked": unchecked.map(|line| line.render_en_us()),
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
        query_timing_diagrams(self, path)
    }
}

fn query_timing_diagrams(app: &Signex, path: &Path) -> Result<Value, String> {
    let engine = app
        .document_state
        .engines
        .get(path)
        .ok_or_else(|| format!("{} is not open", path.display()))?;
    let nets = app.document_state.lane_net_names(path);
    let text_mm = app.document_state.timing_text_mm(path);
    let diagrams: Vec<Value> = engine
        .document()
        .timing_diagrams()
        .enumerate()
        .map(|(index, diagram)| diagram_json(diagram, index, &nets, text_mm))
        .collect();
    Ok(json!({
        "document": path.display().to_string(),
        "closed_project_sheets": nets.closed_sheets,
        "diagrams": diagrams,
    }))
}

/// `diagram`, the `index`-th of its sheet, its frame laid out with the text
/// em `text_mm` (#3623).
fn diagram_json(diagram: &SchTimingDiagram, index: usize, nets: &NetNames, text_mm: f64) -> Value {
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
        "size_mm": signex_output::timing::timing_frame_mm(diagram, text_mm),
        "locked": diagram.locked,
        "error": error,
        "warnings": warnings,
        "lanes": links.iter().map(|link| lane_json(link, nets)).collect::<Vec<_>>(),
        "bindings": diagram
            .bindings
            .iter()
            .map(|b| json!({ "lane": b.lane, "lane_name": b.lane_name, "net": b.net }))
            .collect::<Vec<_>>(),
    })
}
