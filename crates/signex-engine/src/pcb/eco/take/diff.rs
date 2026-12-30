//! [`diff_takes`]: what taking each board-only part, each schematic-only part
//! and each pad on another board net into the schematic would do. A part
//! matches its footprint by the stored link only, as in Back Annotate.

use std::collections::{HashMap, HashSet};

use signex_net::pin_detach;
use signex_types::designator::compare_references;
use signex_types::part::FootprintSourceRef;
use signex_types::pcb::{Footprint, Pad};
use signex_types::schematic::{
    InstancePath, LabelType, LibPin, Point, SchematicSheet, Symbol, SymbolTransform, instance_pins,
    pin_outward, same_net_name,
};
use uuid::Uuid;

use super::{PinMove, TakeBlock, TakeChange, TakeKey, TakeList, TakeRow, free_board_part_unit};
use crate::id_collision::holds_id;
use crate::pcb::eco::BackPart;

/// One placed sheet, as the takes read it.
#[derive(Debug, Clone)]
pub struct TakeSheet<'a> {
    pub placement: InstancePath,
    pub sheet: &'a SchematicSheet,
    /// The sheet's file is placed more than once in the project.
    pub shared: bool,
    /// The schematic net each label of this placement is on, by label uuid.
    pub label_nets: HashMap<Uuid, String>,
}

/// What [`diff_takes`] reads.
#[derive(Debug, Clone, Copy)]
pub struct TakeInput<'a> {
    pub board: &'a signex_types::pcb::PcbBoard,
    pub parts: &'a [BackPart],
    /// Every placed sheet, the project's root sheet first.
    pub sheets: &'a [TakeSheet<'a>],
    /// The name of every schematic net.
    pub net_names: &'a HashSet<String>,
    /// The schematic net of each connected pin, by placement, unit and pin
    /// (its number, else its name).
    pub pin_nets: &'a HashMap<(InstancePath, Uuid, String), String>,
}

/// Every row that takes a board difference into the schematic.
pub fn diff_takes(input: &TakeInput) -> TakeList {
    let mut rows: Vec<TakeRow> = input
        .parts
        .iter()
        .map(|part| remove_part_row(input, part))
        .collect();
    let designators: HashSet<&str> = input
        .parts
        .iter()
        .filter(|p| !p.eco.part.needs_annotation)
        .map(|p| p.eco.part.designator.as_str())
        .collect();
    for fp in &input.board.footprints {
        let part = fp.schematic_link.as_ref().and_then(|link| {
            input
                .parts
                .iter()
                .find(|p| link.names_part(&p.eco.part.sheet, &p.eco.part.units))
        });
        match part {
            Some(part) => pad_rows(input, fp, part, &mut rows),
            None => rows.push(add_part_row(input, fp, &designators)),
        }
    }
    TakeList { rows }
}

/// The placed symbol `unit` at `placement`, with its sheet.
fn unit_at<'a>(
    input: &TakeInput<'a>,
    placement: &InstancePath,
    unit: Uuid,
) -> Option<(&'a TakeSheet<'a>, &'a Symbol)> {
    input
        .sheets
        .iter()
        .filter(|s| &s.placement == placement)
        .find_map(|s| Some((s, s.sheet.symbols.iter().find(|sym| sym.uuid == unit)?)))
}

fn remove_part_row(input: &TakeInput, part: &BackPart) -> TakeRow {
    let design = &part.eco.part;
    let anchor = design.units.iter().min().copied().unwrap_or_default();
    let units: Vec<Option<&Symbol>> = design
        .units
        .iter()
        .map(|u| unit_at(input, &design.sheet, *u).map(|(_, sym)| sym))
        .collect();
    let blocked = if !part.eco.read || units.iter().any(Option::is_none) {
        Some(TakeBlock::PartNotRead)
    } else if part.shared_sheet {
        Some(TakeBlock::SharedSheet)
    } else if units.iter().flatten().any(|sym| sym.locked) {
        Some(TakeBlock::Locked)
    } else {
        None
    };
    TakeRow {
        key: TakeKey::RemovePart {
            sheet: design.sheet.clone(),
            part: anchor,
        },
        change: TakeChange::RemovePart {
            sheet: design.sheet.clone(),
            units: design.units.clone(),
            designator: design.designator.clone(),
        },
        blocked,
    }
}

fn add_part_row(input: &TakeInput, fp: &Footprint, designators: &HashSet<&str>) -> TakeRow {
    let reference = fp.reference.trim();
    let mut pads: Vec<String> = Vec::new();
    for pad in &fp.pads {
        let number = pad.number.trim();
        if !number.is_empty() && !pads.iter().any(|p| p == number) {
            pads.push(number.to_string());
        }
    }
    pads.sort_by(|a, b| compare_references(a, b));
    let blocked = if reference.is_empty() || reference.contains('?') {
        Some(TakeBlock::BoardNotAnnotated)
    } else if designators.contains(reference) {
        Some(TakeBlock::DuplicateDesignator(reference.to_string()))
    } else if input.sheets.is_empty() {
        Some(TakeBlock::NoRootSheet)
    } else {
        None
    };
    let (sheet, unit, relink) = add_part_place(input, fp);
    TakeRow {
        key: TakeKey::AddPart(fp.uuid),
        change: TakeChange::AddPart {
            footprint: fp.uuid,
            sheet,
            unit,
            relink,
            reference: reference.to_string(),
            value: fp.value.clone(),
            binding: fp
                .library_ref
                .as_ref()
                .map_or_else(|| fp.footprint_id.clone(), FootprintSourceRef::binding_key),
            footprint_id: fp.footprint_id.clone(),
            footprint_name: fp
                .library_ref
                .as_ref()
                .map_or_else(|| fp.footprint_id.clone(), ToString::to_string),
            pads,
        },
        blocked,
    }
}

/// Where a board-only part goes (Caner, 2026-12-03, #3509): always the
/// project's root sheet. It takes the link's first unit uuid when the link
/// names the root sheet, which is placed once and holds that id on none of
/// its pages, so the link holds again; else [`free_board_part_unit`], and
/// the footprint is linked to it on Apply (`relink`). Free means no object
/// of a root page carries the id, the engine's own id check.
fn add_part_place(input: &TakeInput, fp: &Footprint) -> (InstancePath, Uuid, bool) {
    let root = input
        .sheets
        .first()
        .map_or_else(InstancePath::root, |s| s.placement.clone());
    let pages: Vec<&TakeSheet> = input
        .sheets
        .iter()
        .filter(|s| s.placement == root)
        .collect();
    let held = |unit: Uuid| pages.iter().any(|s| holds_id(s.sheet, unit));
    let linked = fp.schematic_link.as_ref().and_then(|link| {
        let unit = *link.units.first()?;
        let free = link.sheet == root && pages.iter().all(|s| !s.shared) && !held(unit);
        free.then_some(unit)
    });
    match linked {
        Some(unit) => (root, unit, false),
        None => (root, free_board_part_unit(fp.uuid, held), true),
    }
}

/// One pin of a part that lands on a pad.
struct PadPin<'a> {
    sheet: &'a TakeSheet<'a>,
    symbol: &'a Symbol,
    pin: &'a LibPin,
    key: String,
}

/// A row for each pad of `fp` whose board net differs from its pin's
/// schematic net. A part whose pin map is unknown is left out, as Update
/// PCB leaves its pads out of net sync.
fn pad_rows(input: &TakeInput, fp: &Footprint, part: &BackPart, rows: &mut Vec<TakeRow>) {
    if !part.eco.pin_map_known(Some(fp)) {
        return;
    }
    let map = part.eco.footprint.as_ref().ok().map(|r| &r.pin_map);
    let design = &part.eco.part;
    let mut pins: Vec<PadPin> = Vec::new();
    for unit in &design.units {
        let Some((sheet, symbol)) = unit_at(input, &design.sheet, *unit) else {
            continue;
        };
        let Some(lib) = sheet.sheet.body_of(symbol) else {
            continue;
        };
        for pin in instance_pins(lib, symbol) {
            // One entry per listed pad of a pin like `1,10` (#4424).
            for key in pin.pin.terminal_ids() {
                pins.push(PadPin {
                    sheet,
                    symbol,
                    pin,
                    key: key.to_string(),
                });
            }
        }
    }
    let pad_of = |p: &PadPin| {
        map.map_or(p.key.as_str(), |m| m.pad_for(&p.key))
            .trim()
            .to_string()
    };
    let board_net = |p: &PadPin| {
        let number = pad_of(p);
        (fp.pads.iter())
            .find(|pad| pad.number.trim() == number)
            .and_then(|pad| pad.net.as_ref().map(|n| n.name.as_str()))
    };
    // A pin listing several pads moves as one: when the board puts its pads
    // on different nets, no one pad's row may move it (#4424).
    let split = |first: &PadPin| {
        let mut pads = (pins.iter())
            .filter(|p| p.symbol.uuid == first.symbol.uuid && std::ptr::eq(p.pin, first.pin));
        let one = pads.next().map(board_net);
        pads.any(|p| !same_pad_net(board_net(p), one.flatten()))
    };
    for pad in &fp.pads {
        let number = pad.number.trim();
        if number.is_empty() {
            continue;
        }
        let on_pad: Vec<&PadPin> = pins.iter().filter(|p| pad_of(p) == number).collect();
        let pads_split = on_pad.first().is_some_and(|first| split(first));
        if let Some(row) = pad_row(input, fp, pad, &on_pad, pads_split) {
            rows.push(row);
        }
    }
}

fn pad_row(
    input: &TakeInput,
    fp: &Footprint,
    pad: &Pad,
    on_pad: &[&PadPin],
    pads_split: bool,
) -> Option<TakeRow> {
    let board = pad.net.as_ref().map(|n| n.name.as_str());
    let schematic = |p: &PadPin| {
        let key = (p.sheet.placement.clone(), p.symbol.uuid, p.key.clone());
        input.pin_nets.get(&key).map(String::as_str)
    };
    let same = match on_pad {
        [] => board.is_none(),
        pins => pins.iter().all(|p| same_pad_net(schematic(p), board)),
    };
    if same {
        return None;
    }
    let key = TakeKey::PadNet(pad.uuid);
    let Some(first) = on_pad.first() else {
        let mv = blank_move(fp, InstancePath::root());
        return Some(blocked_row(key, mv, TakeBlock::PinNotFound));
    };
    let (tip, outward) = pin_ends(first.symbol, first.pin);
    let mut mv = PinMove {
        footprint: fp.uuid,
        sheet: first.sheet.placement.clone(),
        unit: first.symbol.uuid,
        pin: first.key.clone(),
        tip,
        outward,
        detach: signex_net::PinDetach::default(),
        label: None,
    };
    let block = |mv: PinMove, why| Some(blocked_row(key.clone(), mv, why));
    if on_pad.len() > 1 {
        return block(mv, TakeBlock::SeveralPins);
    }
    if pads_split {
        return block(mv, TakeBlock::PadsOnSeveralNets);
    }
    if !first.pin.pin.visible {
        return block(mv, TakeBlock::PinHidden);
    }
    if first.sheet.shared {
        return block(mv, TakeBlock::SharedSheet);
    }
    let sheet = first.sheet.sheet;
    let Some(detach) = pin_detach(sheet, first.symbol.uuid, tip) else {
        return block(mv, TakeBlock::PinWired);
    };
    mv.detach = detach;
    if detach_locked(sheet, &mv.detach) {
        return block(mv, TakeBlock::Locked);
    }
    if let Some(net) = board {
        match board_label(input, first.sheet, net) {
            Ok(label) => mv.label = Some(label),
            Err(why) => return block(mv, why),
        }
    }
    Some(TakeRow {
        key,
        change: TakeChange::PadNet(Box::new(mv)),
        blocked: None,
    })
}

/// Whether a pin's schematic net and its pad's board net are one net. Names
/// compare by join key (#3682): a pin on the net shown as `" VCC "` is on
/// the board's `VCC`.
fn same_pad_net(schematic: Option<&str>, board: Option<&str>) -> bool {
    match (schematic, board) {
        (Some(a), Some(b)) => same_net_name(a, b),
        (a, b) => a == b,
    }
}

fn blank_move(fp: &Footprint, sheet: InstancePath) -> PinMove {
    PinMove {
        footprint: fp.uuid,
        sheet,
        unit: Uuid::nil(),
        pin: String::new(),
        tip: Point::ZERO,
        outward: (0.0, 0.0),
        detach: signex_net::PinDetach::default(),
        label: None,
    }
}

fn blocked_row(key: TakeKey, mv: PinMove, why: TakeBlock) -> TakeRow {
    TakeRow {
        key,
        change: TakeChange::PadNet(Box::new(mv)),
        blocked: Some(why),
    }
}

/// The pin's tip in sheet space and the unit vector from its body end to
/// the tip.
fn pin_ends(symbol: &Symbol, pin: &LibPin) -> (Point, (f64, f64)) {
    let tip = SymbolTransform::from_symbol(symbol).apply(pin.pin.position);
    (tip, pin_outward(pin, symbol))
}

/// Whether any wire or label the detach takes off is locked.
fn detach_locked(sheet: &SchematicSheet, detach: &signex_net::PinDetach) -> bool {
    let wires = sheet
        .wires
        .iter()
        .any(|w| w.locked && detach.wires.contains(&w.uuid));
    let labels = sheet
        .labels
        .iter()
        .any(|l| l.locked && detach.labels.contains(&l.uuid));
    wires || labels
}

/// The label that puts a pin of `sheet` on the board's net `net`: a copy of
/// a label of that net on the same sheet; a new one when the schematic has
/// no net of that name (a net label on the root sheet, a global one below
/// it); refused when the net is in the schematic but has no label there.
fn board_label(
    input: &TakeInput,
    sheet: &TakeSheet,
    net: &str,
) -> Result<(LabelType, String), TakeBlock> {
    let found = sheet
        .sheet
        .labels
        .iter()
        .filter(|l| (sheet.label_nets.get(&l.uuid)).is_some_and(|n| same_net_name(n, net)))
        .min_by(|a, b| a.text.cmp(&b.text));
    if let Some(label) = found {
        return Ok((label.label_type, label.text.clone()));
    }
    if input.net_names.iter().any(|n| same_net_name(n, net)) {
        return Err(TakeBlock::NetNotOnSheet(net.to_string()));
    }
    let kind = if sheet.placement.is_root() {
        LabelType::Net
    } else {
        LabelType::Global
    };
    Ok((kind, net.to_string()))
}
