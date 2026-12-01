//! [`take_commands`]: the chosen take rows of one sheet file as engine
//! commands. Deletions go first, as one selection, so a wire two pin moves
//! share is deleted once; then the labels, then the added parts, each part
//! with its library entry and its fields placed.

use std::collections::{HashMap, HashSet};

use signex_types::format::{UnknownColumns, UnknownFields};
use signex_types::object_id::IdSource;
use signex_types::schematic::{
    BodyStyle, HAlign, Label, Point, SchematicSheet, SelectedItem, SelectedKind, Symbol,
};
use uuid::Uuid;

use super::part_symbol::{board_part_symbol, body_height};
use super::{PinMove, TakeChange, TakeRow};
use crate::Command;

/// Gap between parts stacked off the page, and from the page's edge, mm.
const OFF_PAGE_GAP: f64 = 12.7;
const GRID: f64 = 2.54;

/// The commands that make `rows` (open rows only; a blocked one is skipped)
/// on `sheet`, the file they all write to. Items `sheet` no longer holds are
/// skipped, as [`super::super::sheet_commands`] skips a unit. New labels and
/// parts take their ids from `ids` (ADR-0006).
pub fn take_commands(
    sheet: &SchematicSheet,
    rows: &[TakeRow],
    ids: &mut dyn IdSource,
) -> Vec<Command> {
    let open: Vec<&TakeRow> = rows.iter().filter(|r| r.blocked.is_none()).collect();
    let mut deleted: Vec<SelectedItem> = Vec::new();
    let mut seen: HashSet<Uuid> = HashSet::new();
    let mut delete = |item: SelectedItem| {
        if seen.insert(item.uuid) {
            deleted.push(item);
        }
    };
    for row in &open {
        match &row.change {
            TakeChange::RemovePart { units, .. } => {
                for unit in units
                    .iter()
                    .filter(|u| sheet.symbols.iter().any(|s| s.uuid == **u))
                {
                    delete(SelectedItem::new(*unit, SelectedKind::Symbol));
                }
            }
            TakeChange::PadNet(pin) => {
                let d = &pin.detach;
                let wires = d
                    .wires
                    .iter()
                    .filter(|id| sheet.wires.iter().any(|w| w.uuid == **id));
                for id in wires {
                    delete(SelectedItem::new(*id, SelectedKind::Wire));
                }
                let labels = d
                    .labels
                    .iter()
                    .filter(|id| sheet.labels.iter().any(|l| l.uuid == **id));
                for id in labels {
                    delete(SelectedItem::new(*id, SelectedKind::Label));
                }
                let marks = d
                    .no_connects
                    .iter()
                    .filter(|id| sheet.no_connects.iter().any(|n| n.uuid == **id));
                for id in marks {
                    delete(SelectedItem::new(*id, SelectedKind::NoConnect));
                }
            }
            TakeChange::AddPart { .. } => {}
        }
    }
    let mut commands = Vec::new();
    if !deleted.is_empty() {
        commands.push(Command::DeleteSelection { items: deleted });
    }
    for row in &open {
        if let TakeChange::PadNet(pin) = &row.change
            && sheet.symbols.iter().any(|s| s.uuid == pin.unit)
            && let Some(label) = pin_label(pin, ids.next_id())
        {
            commands.push(Command::PlaceLabel { label });
        }
    }
    let mut y = off_page_top(sheet);
    for row in &open {
        if let TakeChange::AddPart {
            unit,
            reference,
            value,
            footprint_name,
            pads,
            ..
        } = &row.change
        {
            // A unit the sheet already holds (added since the read) gets a
            // new uuid rather than a clash.
            let id = unit
                .filter(|u| !sheet.symbols.iter().any(|s| s.uuid == *u))
                .unwrap_or_else(|| ids.next_id());
            let (x, _) = sheet.paper_mm();
            let at = Point::new(snap(x + 2.0 * OFF_PAGE_GAP), snap(y + GRID));
            y = at.y + body_height(pads.len()) + OFF_PAGE_GAP;
            let part = NewPart {
                id,
                reference,
                value,
                footprint_name,
                pads,
            };
            commands.extend(add_part(&part, at));
        }
    }
    commands
}

fn snap(v: f64) -> f64 {
    (v / GRID).ceil() * GRID
}

/// Where the next part goes off the page: below every symbol already right
/// of the page, else a gap below the page's top.
fn off_page_top(sheet: &SchematicSheet) -> f64 {
    let (width, _) = sheet.paper_mm();
    sheet
        .symbols
        .iter()
        .filter(|s| s.position.x > width)
        .filter_map(|s| {
            let lib = sheet.resolve_lib_symbol(s)?;
            let bounds = signex_types::schematic::body_bounds(&lib, s)?;
            Some(bounds.max_y)
        })
        .fold(OFF_PAGE_GAP, |top, bottom| top.max(bottom + OFF_PAGE_GAP))
}

/// The label `id` that puts the pin on the board's net, reading outward
/// from its tip; `None` when the board has the pad on no net.
fn pin_label(pin: &PinMove, id: Uuid) -> Option<Label> {
    let (kind, text) = pin.label.clone()?;
    let (ox, oy) = pin.outward;
    let (rotation, justify) = if ox.abs() >= oy.abs() {
        (
            0.0,
            if ox >= 0.0 {
                HAlign::Left
            } else {
                HAlign::Right
            },
        )
    } else {
        // Sheet space is Y down: a pin pointing up reads bottom to top.
        (
            90.0,
            if oy <= 0.0 {
                HAlign::Left
            } else {
                HAlign::Right
            },
        )
    };
    Some(Label {
        uuid: id,
        rotation,
        justify,
        ..Label::new(text, pin.tip, kind)
    })
}

/// A board-only part about to be placed.
struct NewPart<'a> {
    id: Uuid,
    reference: &'a str,
    value: &'a str,
    footprint_name: &'a str,
    pads: &'a [String],
}

/// Register the part's library entry, place it at `at` and place its
/// designator and value fields. It binds no footprint: Assign Footprints
/// gives it one (#2653).
fn add_part(part: &NewPart<'_>, at: Point) -> Vec<Command> {
    let lib = board_part_symbol(part.reference, part.value, part.footprint_name, part.pads);
    let symbol = Symbol {
        uuid: part.id,
        lib_id: lib.id.clone(),
        body_ref: lib.body_ref(),
        reference: part.reference.to_string(),
        value: part.value.to_string(),
        footprint: String::new(),
        datasheet: String::new(),
        position: at,
        rotation: 0.0,
        mirror_x: false,
        mirror_y: false,
        unit: 1,
        body_style: BodyStyle::Normal,
        is_power: false,
        ref_text: None,
        val_text: None,
        fields_autoplaced: false,
        fields_user_placed: false,
        dnp: false,
        in_bom: true,
        on_board: true,
        exclude_from_sim: false,
        locked: false,
        net_tie: false,
        fields: HashMap::new(),
        custom_properties: Vec::new(),
        pin_uuids: HashMap::new(),
        instances: Vec::new(),
        library_id: None,
        row_id: None,
        library_version: String::new(),
        library_stamp: None,
        unknown: UnknownFields::default(),
        unknown_columns: UnknownColumns::default(),
    };
    let id = symbol.uuid;
    vec![
        Command::RegisterLibSymbol { lib_symbol: lib },
        Command::PlaceSymbol { symbol },
        Command::AutoplaceFields {
            symbol_ids: vec![id],
        },
    ]
}
