//! Remove Unused Pad Shapes and Restore Pad Shapes from their operands
//! (#3499): the scope by `ids`, `nets` and `kinds`, as one undo step on the
//! board `document` names, answered with the report's per-layer counts.

use std::collections::BTreeSet;

use signex_engine::pcb::board_tools::{
    PadShapeKinds, PadShapeScope, remove_unused_pad_shapes, restore_pad_shapes,
};
use signex_i18n::RenderTranslatable;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::CopperLayer;
use uuid::Uuid;

use super::operands::{Ran, run};
use crate::app::Signex;
use crate::app::command::board_layers::board_copper_layer;
use crate::app::command::{CommandArgs, OperandValue};

/// `remove_unused_pad_shapes document=.. ids=? nets=? kinds=? include_outer=?`.
pub(crate) fn remove_unused_pad_shapes_by_operands(app: &mut Signex, args: &CommandArgs) -> Ran {
    run(app, args, false, |board, _| {
        let scope = scope(board, args)?;
        let include_outer = matches!(
            args.operand("include_outer"),
            Some(OperandValue::Bool(true))
        );
        remove_unused_pad_shapes(board, &scope, include_outer).map_err(|r| r.to_string())
    })
}

/// `restore_pad_shapes document=.. ids=? nets=? kinds=? layers=?`.
pub(crate) fn restore_pad_shapes_by_operands(app: &mut Signex, args: &CommandArgs) -> Ran {
    run(app, args, false, |board, _| {
        let scope = scope(board, args)?;
        let layers = layers(board, args)?;
        restore_pad_shapes(board, &scope, layers.as_deref()).map_err(|r| r.to_string())
    })
}

fn text<'a>(args: &'a CommandArgs, name: &str) -> Option<&'a str> {
    match args.operand(name) {
        Some(OperandValue::Text(text)) => Some(text.as_str()),
        _ => None,
    }
}

/// The comma-separated parts of `text`, trimmed, empty ones skipped.
fn parts(text: &str) -> impl Iterator<Item = &str> {
    text.split(',').map(str::trim).filter(|p| !p.is_empty())
}

fn scope(board: &PcbBoard, args: &CommandArgs) -> Result<PadShapeScope, String> {
    let ids = args
        .targets("ids")
        .map(|ids| ids.iter().copied().collect::<BTreeSet<Uuid>>());
    if let Some(unknown) = ids
        .iter()
        .flatten()
        .find(|id| !names_ring_item(board, **id))
    {
        return Err(format!(
            "{unknown} is not a via, a pad or a footprint of the board"
        ));
    }
    let nets = match text(args, "nets") {
        None => None,
        Some(names) => {
            let mut numbers = BTreeSet::new();
            for name in parts(names) {
                let net = board.nets.iter().find(|n| n.name == name);
                let net = net.ok_or_else(|| format!("the net {name} is not on the board"))?;
                numbers.insert(net.number);
            }
            Some(numbers)
        }
    };
    let kinds = match text(args, "kinds").map(str::trim) {
        None | Some("" | "both") => PadShapeKinds::Both,
        Some("vias") => PadShapeKinds::Vias,
        Some("pads") => PadShapeKinds::Pads,
        Some(other) => return Err(format!("`kinds` is vias, pads or both, not {other}")),
    };
    Ok(PadShapeScope { ids, nets, kinds })
}

fn names_ring_item(board: &PcbBoard, id: Uuid) -> bool {
    board.vias.iter().any(|v| v.uuid == id)
        || board.free.pads.iter().any(|p| p.uuid == id)
        || board
            .footprints
            .iter()
            .any(|f| f.uuid == id || f.pads.iter().any(|p| p.uuid == id))
}

/// The copper layers of `board` that `layers` names, by token; `None` when
/// left out. A name the board has no copper layer of is refused with the
/// ones it has (#4120).
fn layers(board: &PcbBoard, args: &CommandArgs) -> Result<Option<Vec<CopperLayer>>, String> {
    let Some(tokens) = text(args, "layers") else {
        return Ok(None);
    };
    parts(tokens)
        .map(|token| board_copper_layer(board, token).map_err(|why| why.render_en_us()))
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}
