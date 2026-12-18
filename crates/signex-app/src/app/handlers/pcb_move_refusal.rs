//! What Messages says when a board move is refused because a copper arc
//! ending on the moved vias or pads cannot follow (#2725): the arc is named
//! by its net, its layer's name and its start, from the catalog.

use signex_engine::pcb::placement::{ArcLabel, ArcNet, PlacementRefusal};
use signex_i18n::{Arg, I18n, ids};
use signex_types::format::parse_pcb_layer;
use signex_types::pcb::PcbBoard;

use crate::pcb_canvas::layer_style::layer_name;

/// The catalog line for `refusal` of the edit `what` on `board`; `None` for
/// a refusal that names no arc.
pub(super) fn arc_refusal_line(
    i18n: &I18n,
    board: &PcbBoard,
    what: &str,
    refusal: &PlacementRefusal,
) -> Option<String> {
    let (id, label, times) = match refusal {
        PlacementRefusal::ArcCollapses(label) => (ids::PCB_MOVE_ARC_COLLAPSES, label, None),
        PlacementRefusal::ArcFlattens(label) => (ids::PCB_MOVE_ARC_FLATTENS, label, None),
        PlacementRefusal::ArcGrows(label, times) => (ids::PCB_MOVE_ARC_GROWS, label, Some(*times)),
        PlacementRefusal::ArcOutOfRange(label) => (ids::PCB_MOVE_ARC_OUT_OF_RANGE, label, None),
        _ => return None,
    };
    let mut args = vec![
        ("command", Arg::from(what)),
        ("arc", Arg::from(arc_text(i18n, board, label))),
    ];
    if let Some(times) = times {
        args.push(("times", Arg::from(format!("{times}"))));
    }
    Some(i18n.message_plain(id, &args))
}

/// `label` worded from the catalog: the layer by the name the Layers panel
/// gives it (its file token when this build does not know it), the start in
/// mm to the micrometre.
fn arc_text(i18n: &I18n, board: &PcbBoard, label: &ArcLabel) -> String {
    let layer = parse_pcb_layer(&label.layer).map_or_else(
        || label.layer.clone(),
        |layer| layer_name(i18n, &board.copper_order(), layer).into_string(),
    );
    let mut args = vec![
        ("layer", Arg::from(layer)),
        ("x", Arg::from(format!("{:.3}", label.start.x))),
        ("y", Arg::from(format!("{:.3}", label.start.y))),
    ];
    let id = match &label.net {
        ArcNet::Named(name) => {
            args.push(("net", Arg::from(name.as_str())));
            ids::PCB_MOVE_ARC_ON_NET
        }
        ArcNet::Numbered(number) => {
            args.push(("net", Arg::from(number.to_string())));
            ids::PCB_MOVE_ARC_ON_NET
        }
        ArcNet::Unconnected => ids::PCB_MOVE_ARC_NO_NET,
    };
    i18n.message_plain(id, &args)
}
