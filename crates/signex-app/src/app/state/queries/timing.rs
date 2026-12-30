//! `query_timing_diagrams document=<sheet>` (#3522 W6): every timing
//! diagram of the sheet with its name, kind, place, size, whether its
//! source reads, its warnings, and each lane with the net it stands for and
//! how (`signex_net::link_lanes`). Read from the sheet and the source, never
//! from a drawing, so a headless run answers the same. See
//! `docs/CLI.md`, "Timing diagrams".

use serde_json::{Value, json};
use signex_i18n_ids::{Translatable, ids};
use signex_net::{LaneLink, NetNames, link_lanes};
use signex_types::schematic::SchTimingDiagram;

use super::{CallContext, DocumentState, OperandValues, QueryAnswer, QueryData};
use crate::app::core::schematic::lane_bindings::source_lanes;

/// The links of `lanes` with `diagram`'s bindings in `nets`.
pub(crate) fn links_of(
    diagram: &SchTimingDiagram,
    lanes: &[(u32, String)],
    nets: &NetNames,
) -> Vec<LaneLink> {
    let lanes: Vec<(u32, &str)> = lanes.iter().map(|(i, n)| (*i, n.as_str())).collect();
    link_lanes(&lanes, &diagram.bindings, nets)
}

/// What the query and Properties say of a binding whose net no sheet read
/// names while `closed` sheets of the project are not read yet (#3575 S4,
/// #3626).
pub(crate) fn not_checked(closed: usize) -> Translatable {
    Translatable::new(ids::TIMING_LANES_NOT_CHECKED).arg("count", closed)
}

/// `query_timing_diagrams`: the diagrams of the loaded sheet `document`
/// names. A lane's `not_checked` says why its bound net was not checked
/// (#3575 S4).
pub(super) fn query_timing_diagrams(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let entry = docs.document_operand(call, operands)?;
    let path = entry.sheet("`query_timing_diagrams`")?;
    let engine =
        (docs.engines.get(path)).ok_or_else(|| format!("{} is not open", path.display()))?;
    let nets = docs.lane_net_names(path);
    let text_mm = docs.timing_text_mm(path);
    let mut diagrams = Vec::new();
    let mut texts = Vec::new();
    for (index, diagram) in engine.document().timing_diagrams().enumerate() {
        // The source's own lanes: none while it does not read.
        let lanes = source_lanes(&diagram.source).unwrap_or_default();
        let links = links_of(diagram, &lanes, &nets);
        for (lane, _) in links.iter().enumerate().filter(|(_, link)| link.unchecked) {
            let slot = format!("/diagrams/{index}/lanes/{lane}/not_checked");
            texts.push((slot, not_checked(nets.closed_sheets)));
        }
        diagrams.push(diagram_json(diagram, index, &links, text_mm));
    }
    let data = json!({
        "document": path.display().to_string(),
        "closed_project_sheets": nets.closed_sheets,
        "diagrams": diagrams,
    });
    Ok(QueryData { data, texts })
}

/// One lane; the router writes `not_checked`.
fn lane_json(link: &LaneLink) -> Value {
    json!({
        "index": link.lane,
        "name": link.name,
        "net": link.net,
        "how": link.how.key(),
        "candidates": link.candidates,
        "stale_as": link.stale_as,
        "not_checked": Value::Null,
    })
}

/// The kind word of a source that reads.
fn kind_word(kind: signex_wavedrom::DiagramKind) -> &'static str {
    match kind {
        signex_wavedrom::DiagramKind::Reg => "register",
        _ => "signal",
    }
}

/// `diagram`, the `index`-th of its sheet, with the `links` of its lanes,
/// its frame laid out with the text em `text_mm` (#3623).
fn diagram_json(
    diagram: &SchTimingDiagram,
    index: usize,
    links: &[LaneLink],
    text_mm: f64,
) -> Value {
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
        "lanes": links.iter().map(lane_json).collect::<Vec<_>>(),
        "bindings": diagram
            .bindings
            .iter()
            .map(|b| json!({ "lane": b.lane, "lane_name": b.lane_name, "net": b.net }))
            .collect::<Vec<_>>(),
    })
}
