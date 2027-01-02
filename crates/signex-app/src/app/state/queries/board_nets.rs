//! The board queries (#2403) that answer from the core: `query_board_nets`
//! and the board half of `find_similar_items`. Each reads the one board it
//! names, through the same domain functions as the Net Inspector and the
//! Find Similar dialog. Shapes: `docs/CLI.md`, "Board queries".

use std::path::PathBuf;

use pcb_geom::{ItemRef, NetReport};
use serde_json::{Value, json};
use signex_engine::criteria_for_fields;
use signex_engine::pcb::similar;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::similar_items::criteria_json;
use super::{CallContext, DocumentState, OperandValue, OperandValues, QueryAnswer, text};
use crate::app::document::DocumentKey;

/// The item of `board` whose uuid is `text`: a footprint, pad, track, via
/// or drawn area.
fn item_by_id(board: &PcbBoard, text: &str) -> Result<ItemRef, String> {
    let id = Uuid::parse_str(text.trim())
        .map_err(|_| format!("`{}` is not an id (a hyphenated uuid)", text.trim()))?;
    item_by_uuid(board, id)
}

pub(crate) fn item_by_uuid(board: &PcbBoard, id: Uuid) -> Result<ItemRef, String> {
    pcb_geom::item_by_uuid(board, id).ok_or_else(|| format!("nothing on the board has the id {id}"))
}

/// The uuid an agent acts on for `item`: a pad's own, not its footprint's.
pub(crate) fn item_id(item: ItemRef) -> String {
    match item {
        ItemRef::Pad { pad: id, .. }
        | ItemRef::Footprint(id)
        | ItemRef::Track(id)
        | ItemRef::Via(id)
        | ItemRef::Zone { zone: id, .. }
        | ItemRef::Text(id)
        | ItemRef::Arc(id)
        | ItemRef::FreePad(id)
        | ItemRef::Dimension(id)
        | ItemRef::Graphic { graphic: id, .. }
        | ItemRef::Room(id) => id.to_string(),
        ItemRef::FootprintText { footprint, field } => format!("{footprint}/{}", field.id()),
        // A footprint's copper drawing (#2912), named as a DRC finding names it.
        ItemRef::FootprintGraphic { .. } | ItemRef::FreeText { .. } => {
            signex_drc::findings::item_id(&item)
        }
    }
}

/// One `query_board_nets` row.
fn net_json(report: &NetReport) -> Value {
    json!({
        "net": report.net,
        "name": report.name,
        "routed_length_mm": report.routed_length_mm,
        "tracks": report.tracks,
        "vias": report.vias,
        "pads": report.pads,
        "unrouted": report.unrouted,
        "routed": report.is_routed(),
    })
}

/// The loaded board the operand `document` names, its path and its name.
pub(crate) fn named_board<'docs>(
    docs: &'docs DocumentState,
    call: &CallContext<()>,
    document: Option<&OperandValue>,
) -> Result<(&'docs PcbBoard, PathBuf, String), String> {
    let Some(OperandValue::Document(target)) = document else {
        return Err("a board query needs the operand `document`".into());
    };
    let entry = docs.resolve_document_target(call, target)?;
    let Some(DocumentKey::Pcb(path)) = &entry.key else {
        return Err(format!("{} is not an open board", entry.name));
    };
    let board = docs
        .pcb_board(path)
        .ok_or_else(|| format!("{} is not loaded", entry.name))?;
    Ok((board, path.clone(), entry.name.clone()))
}

/// The number of the net of `board` (named `name`) the operand `net` names;
/// `None` when it was not given.
pub(super) fn named_net(
    board: &PcbBoard,
    name: &str,
    operands: &OperandValues,
) -> Result<Option<u32>, String> {
    let Some(net) = text(operands, "net").map(str::trim) else {
        return Ok(None);
    };
    pcb_geom::net_named(board, net)
        .map(Some)
        .ok_or_else(|| format!("{name} has no net named {net}"))
}

/// `query_board_nets document= [net=]`: every net of the board, or the
/// one named, with its routed length, members and routed state.
pub(super) fn query_board_nets(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let (board, path, name) = named_board(docs, call, operands.get("document"))?;
    let wanted = named_net(board, &name, operands)?;
    // The pours keep the edge gaps the canvas and the check keep (#4389).
    let gaps = docs.board_pour_edge_gaps(&path, board);
    let nets: Vec<Value> = pcb_geom::net_reports_keeping_edges(board, &gaps)
        .iter()
        .filter(|r| wanted.is_none_or(|w| r.net == w))
        .map(net_json)
        .collect();
    Ok(json!({ "document": name, "count": nets.len(), "nets": nets }).into())
}

/// The board half of `find_similar_items document= id= [fields=]`: the
/// objects of the board that agree with the item `id` on each property
/// `fields` lists (`kind` when left out), as Find Similar Objects
/// selects them.
pub(super) fn find_similar_on_board(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let (board, _, name) = named_board(docs, call, operands.get("document"))?;
    let seed = item_by_id(board, text(operands, "id").unwrap_or_default())?;
    let values = similar::properties_of(board, seed);
    let criteria = criteria_for_fields(&values, text(operands, "fields"))?;
    let items = similar::find_similar(board, &criteria);
    Ok(json!({
        "document": name,
        "kind": "pcb",
        "seed": similar::describe(board, seed),
        "criteria": criteria_json(&criteria),
        "count": items.len(),
        "ids": items.into_iter().map(item_id).collect::<Vec<_>>(),
    })
    .into())
}
