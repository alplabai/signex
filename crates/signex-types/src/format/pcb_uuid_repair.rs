//! Repair of repeated object uuids on a freshly parsed board (#1886).
//!
//! The same rule as a sheet (see `uuid_repair`): every uuid-carrying object
//! of a board shares ONE id space, the board's own uuid included. A later
//! object that repeats an identical earlier one of its kind is dropped;
//! otherwise it keeps its content and gets a deterministic new uuid.
//!
//! Two footprints sharing a uuid are refused at parse (their pads are keyed
//! by it), so only a footprint carrying the board's own id is re-minted. A
//! pad copied onto another footprint with the same id is never dropped (the
//! other footprint is a different owner), only re-minted; footprint graphics
//! carry no id. Board drawings carry one since #2424.

use std::collections::{BTreeMap, HashMap};

use uuid::Uuid;

use super::extras::PadExtras;
use super::load_repair::{KeptPad, SheetLoadRepair, kind};
use super::uuid_repair::{IdSpace, by_field, no_name};
use crate::pcb::PcbBoard;

/// Make every object uuid on `board` unique, returning what was repaired
/// (empty when nothing repeated). `pad_rows` is the file's `[extras.pads]`.
pub(super) fn repair_duplicate_uuids(
    board: &mut PcbBoard,
    pad_rows: &BTreeMap<String, PadExtras>,
) -> Vec<SheetLoadRepair> {
    let made = repair_ids(board);
    with_shared_pad_rows(board, pad_rows, made)
}

/// A pad re-minted off an id another pad also held took the one pad row
/// saved under it, which may be the other pad's (#3779). Each such note
/// follows its pad's re-mint, so a cut-short list still shows them.
fn with_shared_pad_rows(
    board: &PcbBoard,
    pad_rows: &BTreeMap<String, PadExtras>,
    made: Vec<SheetLoadRepair>,
) -> Vec<SheetLoadRepair> {
    let pad_remint = |repair: &SheetLoadRepair| match repair {
        SheetLoadRepair::UuidReminted {
            object, old, owner, ..
        } if object.kind == kind::PAD => Some((object.clone(), *old, owner.clone())),
        _ => None,
    };
    // How many pads held each re-minted id in the file: the re-minted ones
    // and the one that kept it, which read the same row (#3800).
    let mut holders: HashMap<Uuid, usize> = HashMap::new();
    let mut kept: HashMap<Uuid, KeptPad> = HashMap::new();
    for (_, old, _) in made.iter().filter_map(pad_remint) {
        *holders.entry(old).or_default() += 1;
    }
    for footprint in &board.footprints {
        for pad in &footprint.pads {
            if let Some(count) = holders.get_mut(&pad.uuid) {
                *count += 1;
                kept.entry(pad.uuid).or_insert_with(|| KeptPad {
                    footprint: footprint.reference.clone(),
                    number: pad.number.clone(),
                });
            }
        }
    }
    let mut out = Vec::with_capacity(made.len());
    for repair in made {
        let note = pad_remint(&repair)
            .filter(|(_, old, _)| holders[old] > 1 && pad_rows.contains_key(&old.to_string()))
            .map(|(object, uuid, owner)| SheetLoadRepair::PadRowShared {
                object,
                uuid,
                owner,
                kept_by: kept.get(&uuid).cloned(),
            });
        out.push(repair);
        out.extend(note);
    }
    out
}

fn repair_ids(board: &mut PcbBoard) -> Vec<SheetLoadRepair> {
    let mut ids = IdSpace::new(board.uuid);
    // A footprint's pads are attached to it and `footprint_ref` is written
    // from its uuid on save, so a re-minted id stays consistent.
    ids.check(
        &mut board.footprints,
        kind::FOOTPRINT,
        None,
        by_field!(|f| f.reference.clone()),
    );
    for footprint in &mut board.footprints {
        let owner = footprint.reference.clone();
        ids.check(
            &mut footprint.pads,
            kind::PAD,
            Some(&owner),
            by_field!(|p| p.number.clone()),
        );
    }
    ids.check(&mut board.segments, kind::TRACK, None, by_field!(no_name));
    ids.check(&mut board.vias, kind::VIA, None, by_field!(no_name));
    ids.check(
        &mut board.zones,
        kind::ZONE,
        None,
        by_field!(|z| z.net_name.clone()),
    );
    ids.check(
        &mut board.texts,
        kind::BOARD_TEXT,
        None,
        by_field!(|t| t.text.clone()),
    );
    ids.check(&mut board.free.arcs, kind::ARC, None, by_field!(no_name));
    ids.check(
        &mut board.free.pads,
        kind::FREE_PAD,
        None,
        by_field!(|p| p.number.clone()),
    );
    ids.check(
        &mut board.free.dimensions,
        kind::DIMENSION,
        None,
        by_field!(no_name),
    );
    // A drawing written before #2424 has no id (nil). It gets a derived one
    // without a repair note: an id it never had is no repeat, and two equal
    // old drawings must both stay.
    for (index, graphic) in board.graphics.iter_mut().enumerate() {
        if graphic.uuid.is_nil() {
            graphic.uuid = ids.mint(kind::BOARD_GRAPHIC, index + 1);
        }
    }
    ids.check(
        &mut board.graphics,
        kind::BOARD_GRAPHIC,
        None,
        by_field!(|g| g.graphic_type.clone()),
    );
    ids.into_repairs()
}
