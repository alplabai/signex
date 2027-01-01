//! The pour rows of the change list (#2664): a Net Blanket that asks for a
//! board pour gets one pour of its net over the board outline on each of its
//! layers. A pour Update PCB made names its blanket (`Zone::blanket`), so a
//! later run changes its net and priority when the blanket's do, and removes
//! it once the blanket no longer asks for it. Design note:
//! `docs/SCHEMATIC_DIRECTIVES.md`, "Board pours".

use std::collections::HashSet;

use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{PcbBoard, Zone};
use signex_types::pcb_layer::CopperLayer;
use signex_types::schematic::{InstancePath, SchematicSheet, same_net_name};
use signex_types::zone_blanket::BlanketPourLink;

use super::change::{EcoBlock, EcoChange, EcoChangeList, EcoGroup, EcoKey, EcoRow};
use super::{EcoInput, is_under, stable_uuid};

/// One board pour a Net Blanket asks for: on one layer, of one net.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlanketPourWant {
    pub link: BlanketPourLink,
    pub net: String,
    /// The copper layer token (`TopCopper`).
    pub layer: String,
    pub priority: u32,
}

/// The board pours the Net Blankets of `sheets` ask for, in sheet then
/// directive then layer order. A blank net or a layer that is not copper
/// asks for nothing, and only the first blanket asking for a net on a layer
/// gets a pour there: a second would lie on the first.
pub fn blanket_pour_wants(sheets: &[(InstancePath, &SchematicSheet)]) -> Vec<BlanketPourWant> {
    let mut out: Vec<BlanketPourWant> = Vec::new();
    for (path, sheet) in sheets {
        for directive in &sheet.directives {
            let Some(pour) = directive.board_pour() else {
                continue;
            };
            let Some(net) = pour.net_name() else {
                continue;
            };
            for layer in pour.layers.iter().map(|l| l.trim()) {
                let taken = out.iter().any(|w| w.net == net && w.layer == layer);
                if taken || copper(layer).is_none() {
                    continue;
                }
                out.push(BlanketPourWant {
                    link: BlanketPourLink::new(path.clone(), directive.uuid()),
                    net: net.to_string(),
                    layer: layer.to_string(),
                    priority: pour.priority,
                });
            }
        }
    }
    out
}

fn copper(layer: &str) -> Option<CopperLayer> {
    parse_pcb_layer(layer).and_then(|l| l.copper())
}

/// Replace the pour rows of `list` with those `input` asks for against the
/// board and the list's net rows now. A row still there with the same change
/// keeps its tick from `previous`.
pub(super) fn refresh_pours(list: &mut EcoChangeList, input: &EcoInput, previous: &EcoChangeList) {
    list.rows.retain(|r| r.group != EcoGroup::Pours);
    for row in pour_rows(list, input) {
        let on = match previous.row(&row.key) {
            Some(old) if row.blocked.is_none() && old.change.same_choice(&row.change) => old.on,
            _ => row.on,
        };
        list.rows.push(EcoRow { on, ..row });
    }
}

fn pour_rows(list: &EcoChangeList, input: &EcoInput) -> Vec<EcoRow> {
    let board = input.board;
    let mut rows = Vec::new();
    let mut wanted: HashSet<(&BlanketPourLink, &str)> = HashSet::new();
    for want in input.pours {
        wanted.insert((&want.link, want.layer.as_str()));
        let needs = net_needs(list, board, &want.net);
        let held: Vec<&Zone> = board
            .zones
            .iter()
            .filter(|z| z.blanket.as_ref() == Some(&want.link) && z.layer == want.layer)
            .collect();
        if held.is_empty() {
            rows.push(add_row(board, want, needs));
            continue;
        }
        for zone in held {
            // One net by join key (#3682): the pour keeps its saved name.
            if same_net_name(&zone.net_name, &want.net) && zone.priority == want.priority {
                continue;
            }
            let change = EcoChange::ChangePour {
                zone: zone.uuid,
                layer: zone.layer.clone(),
                from_net: zone.net_name.clone(),
                to_net: want.net.clone(),
                from_priority: zone.priority,
                to_priority: want.priority,
            };
            let row = EcoRow::new(EcoKey::ChangePour(zone.uuid), EcoGroup::Pours, change, true);
            rows.push(unless_locked(zone, with_needs(row, needs.clone())));
        }
    }
    for zone in &board.zones {
        let Some(link) = zone.blanket.as_ref() else {
            continue;
        };
        // Nothing made from a blanket on a sheet that could not be read is
        // removed: the blanket may still ask for it.
        let unread = input.unreadable.iter().any(|u| is_under(&link.sheet, u));
        if unread || wanted.contains(&(link, zone.layer.as_str())) {
            continue;
        }
        let change = EcoChange::RemovePour {
            zone: zone.uuid,
            net: zone.net_name.clone(),
            layer: zone.layer.clone(),
        };
        let row = EcoRow::new(EcoKey::RemovePour(zone.uuid), EcoGroup::Pours, change, true);
        rows.push(unless_locked(zone, row));
    }
    rows
}

/// `row` blocked when it acts on a locked pour (#2582): a lock guards the
/// pour from Update PCB too, and a blocked row is never ticked or applied,
/// so the rest of the list still runs.
fn unless_locked(zone: &Zone, row: EcoRow) -> EcoRow {
    if zone.locked {
        row.blocked(EcoBlock::PourLocked)
    } else {
        row
    }
}

/// The rows a pour of `net` needs: none for a net the board has and keeps,
/// the row that adds or renames a net to `net`, else why it cannot be made.
fn net_needs(list: &EcoChangeList, board: &PcbBoard, net: &str) -> Result<Vec<EcoKey>, EcoBlock> {
    let mut leaves = false;
    for row in list.rows.iter().filter(|r| r.group == EcoGroup::Nets) {
        match &row.change {
            EcoChange::AddNet { name, .. } if same_net_name(name, net) => {
                return Ok(vec![row.key.clone()]);
            }
            EcoChange::RenameNet { to, .. } if same_net_name(to, net) => {
                return Ok(vec![row.key.clone()]);
            }
            EcoChange::RenameNet { from, .. } if same_net_name(from, net) => leaves = true,
            EcoChange::RemoveNet { name, .. } if same_net_name(name, net) => leaves = true,
            _ => {}
        }
    }
    if !leaves && board.nets.iter().any(|n| same_net_name(&n.name, net)) {
        Ok(Vec::new())
    } else {
        Err(EcoBlock::PourNetMissing(net.to_string()))
    }
}

fn with_needs(row: EcoRow, needs: Result<Vec<EcoKey>, EcoBlock>) -> EcoRow {
    match needs {
        Ok(keys) => row.needing(keys),
        Err(why) => row.blocked(why),
    }
}

/// The row that places `want`'s pour over the board outline, with the
/// settings a drawn pour gets (`draw::new_pour`); its uuid depends only on
/// the blanket and the layer, so a recomputed list keeps the key.
fn add_row(
    board: &PcbBoard,
    want: &BlanketPourWant,
    needs: Result<Vec<EcoKey>, EcoBlock>,
) -> EcoRow {
    let link = want.link.to_string();
    let id = stable_uuid(&[
        b"blanket_pour".as_slice(),
        link.as_bytes(),
        want.layer.as_bytes(),
    ]);
    let key = EcoKey::AddPour {
        link: want.link.clone(),
        layer: want.layer.clone(),
    };
    let drawn = copper(&want.layer)
        .and_then(|layer| crate::pcb::draw::new_pour(board, id, board.outline.clone(), layer));
    let outlined = drawn.is_some();
    let mut zone = drawn.unwrap_or_else(|| empty_pour(id, &want.layer));
    zone.net = 0;
    zone.net_name = want.net.clone();
    zone.priority = want.priority;
    zone.blanket = Some(want.link.clone());
    let row = EcoRow::new(
        key,
        EcoGroup::Pours,
        EcoChange::AddPour {
            zone: Box::new(zone),
        },
        true,
    );
    if outlined {
        with_needs(row, needs)
    } else {
        row.blocked(EcoBlock::NoBoardOutline)
    }
}

/// The pour a board without an outline would get: listed, blocked.
fn empty_pour(id: uuid::Uuid, layer: &str) -> Zone {
    Zone {
        uuid: id,
        net: 0,
        net_name: String::new(),
        layer: layer.to_string(),
        outline: Vec::new(),
        holes: Vec::new(),
        priority: 0,
        fill_type: signex_types::zone_pour::POUR_FILL.into(),
        thermal_relief: false,
        thermal_gap: 0.0,
        thermal_width: 0.0,
        clearance: 0.0,
        min_thickness: 0.0,
        min_island_area: 0.0,
        neck_width: 0.0,
        remove_dead_islands: false,
        edge_clearance: None,
        shelved: false,
        unfilled: false,
        corners: Default::default(),
        corner_size: 0.0,
        fill_mode: Default::default(),
        hatch_width: 0.0,
        hatch_gap: 0.0,
        blanket: None,
        keepout_forbids: None,
        source_fill: None,
        locked: false,
        unknown: Default::default(),
    }
}
