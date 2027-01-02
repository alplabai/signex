//! `query_pins`: the pins of a part on one sheet, each with its tip in mm.
//!
//! The tips come from `signex_types::schematic::pin_tips`, which symbol
//! lowering, ERC and the full netlist build read too. The designator is the
//! one the netlist names a terminal with, `Symbol::designator_in`, at every
//! instance path of the sheet in its project (the root path for a sheet no
//! project walk reaches), compared exactly. A multi-unit part is named by its
//! bare designator and lists the pins of every unit placed on the sheet; a
//! unit that is not placed is not listed.

use serde_json::{Value, json};
use signex_types::net::Netlist;
use signex_types::schematic::{InstancePath, Pin, SchematicSheet, Symbol, pin_tips};

use super::elements::instance_paths_of;
use super::{CallContext, DocumentState, OperandValues, QueryAnswer, text};
use crate::app::document::DocumentKey;
use crate::app::document_ids::{DocumentEntry, DocumentKind};

/// The placed units of the one part `designator` names on `sheet` at any of
/// `paths`, by unit.
pub(crate) fn part_units<'a>(
    sheet: &'a SchematicSheet,
    designator: &str,
    paths: &[InstancePath],
) -> Result<Vec<&'a Symbol>, String> {
    if designator.is_empty() || designator.ends_with('?') {
        return Err(format!(
            "`{designator}` is not annotated, so it names no single part"
        ));
    }
    let mut units: Vec<&Symbol> = sheet
        .symbols
        .iter()
        .filter(|s| !s.is_power && paths.iter().any(|p| s.designator_in(p) == designator))
        .collect();
    let Some(first_lib) = units.first().map(|s| s.lib_id.as_str()) else {
        let is_power_port = sheet
            .symbols
            .iter()
            .any(|s| s.is_power && paths.iter().any(|p| s.designator_in(p) == designator));
        return Err(if is_power_port {
            format!("`{designator}` is a power port, not a part")
        } else {
            format!("no part `{designator}` on this sheet")
        });
    };
    let one_lib = units.iter().all(|s| s.lib_id == first_lib);
    units.sort_by_key(|s| s.unit);
    let one_part = one_lib && units.windows(2).all(|pair| pair[0].unit != pair[1].unit);
    if one_part {
        Ok(units)
    } else {
        Err(format!(
            "`{designator}` is ambiguous: two different parts, or one unit twice, share it"
        ))
    }
}

/// The `pins` array for the placed units of `designator` on `sheet`: one
/// entry per placed unit for each pin it shows, as the netlist emits a
/// terminal at every placed unit's tip. A pin shared by all units (unit 0)
/// is marked `shared`. Each pin's `net` is the sheet's netlist net it is a
/// terminal of, `null` when it is on none.
pub(crate) fn pins_of(
    sheet: &SchematicSheet,
    designator: &str,
    paths: &[InstancePath],
) -> Result<Vec<Value>, String> {
    let units = part_units(sheet, designator, paths)?;
    let netlist = signex_net::build_netlist(sheet);
    let mut pins = Vec::new();
    for sym in units {
        let lib = sheet
            .resolve_lib_symbol(sym)
            .ok_or_else(|| format!("the library symbol `{}` is not in this sheet", sym.lib_id))?;
        for (lp, tip) in pin_tips(&lib, sym) {
            pins.push(json!({
                "number": pin_id(&lp.pin),
                "name": lp.pin.name,
                "electrical_type": lp.pin.direction,
                "hidden": !lp.pin.visible,
                "unit": sym.unit,
                "shared": lp.unit == 0 && lib.unit_count() > 1,
                "position": [tip.x, tip.y],
                "net": net_of_pin(&netlist, sym.uuid, lp.pin.terminal_id()),
            }));
        }
    }
    Ok(pins)
}

/// The name of the net whose terminals hold pin `pin` of `symbol`.
fn net_of_pin(netlist: &Netlist, symbol: uuid::Uuid, pin: &str) -> Option<String> {
    (netlist.nets.iter())
        .find(|net| (net.terminals.iter()).any(|t| t.symbol == symbol && t.pin == pin))
        .map(|net| net.name.clone())
}

/// The pin id ERC and the netlist use: the number, else the name.
pub(crate) fn pin_id(pin: &Pin) -> &str {
    if pin.number.is_empty() {
        &pin.name
    } else {
        &pin.number
    }
}

/// The refusal for a board, naming the reads that give its pads.
const BOARD_HAS_PADS: &str = "`query_pins` reads a schematic sheet, and this is a board, \
     whose parts have pads, not pins: they are listed inside `kinds=footprint` \
     (`read_document kinds=footprint`: each footprint's `pads`, in the footprint's own \
     frame about its `position`), and `measure_board ids=<designator>.<pad number>` (`U1.3`) reads one \
     pad's place; a board command that takes a point takes that pad reference too";

/// The instance paths `entry`'s sheet is placed at, for naming its parts:
/// refused while the project's hierarchy is unread. A sheet no walk
/// reaches is named at the root, as its own netlist is.
pub(crate) fn pin_instance_paths(
    docs: &DocumentState,
    entry: &DocumentEntry,
) -> Result<Vec<InstancePath>, String> {
    let mut paths = instance_paths_of(docs, entry).ok_or_else(|| {
        "the project's sheet hierarchy is not read yet, so the designators of this sheet \
             are not known; ask again once the project has loaded"
            .to_string()
    })?;
    if paths.is_empty() {
        paths.push(InstancePath::root());
    }
    Ok(paths)
}

/// `query_pins document=<doc> designator=<ref>`.
pub(super) fn query_pins(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let entry = docs.document_operand(call, operands)?;
    let designator = text(operands, "designator").unwrap_or_default().trim();
    let sheet = match &entry.key {
        Some(DocumentKey::Schematic(path)) => docs
            .engines
            .get(path)
            .ok_or("the sheet is not loaded")?
            .document(),
        None if entry.kind == DocumentKind::Schematic => {
            return Err("the sheet is not loaded".into());
        }
        // #4107, bench B1: on a board, say where a board's pads are read.
        _ if entry.kind == DocumentKind::Pcb => return Err(BOARD_HAS_PADS.into()),
        _ => {
            return Err("`query_pins` reads a schematic sheet; this document is not one".into());
        }
    };
    let paths = pin_instance_paths(docs, &entry)?;
    let pins = pins_of(sheet, designator, &paths)?;
    Ok(json!({ "designator": designator, "count": pins.len(), "pins": pins }).into())
}
