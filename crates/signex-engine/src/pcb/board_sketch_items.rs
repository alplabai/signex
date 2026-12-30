//! The board sketch with the board items it owns, as one board command
//! (decision 2, Caner 2026-11-20): `SetBoardSketchBake` and its inverse
//! `RestoreBoardSketchBake`. See `docs/PCB_SKETCH.md`, "Targets".

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use signex_types::numeric::first_non_finite_path;
use signex_types::pcb::{BoardGraphic, PcbBoard, Point, Zone};
use signex_types::pcb_sketch::{BakedBoard, BoardSketch};
use signex_types::sketch::SketchData;
use signex_types::sketch::board_attr::{BOARD_ITEM_KINDS, SketchBoardItems};
use signex_types::sketch::pattern_instance::{instance_owner_key, owner_key_of};
use uuid::Uuid;

use super::refuse_non_finite;
use crate::pcb::{
    Applied, BoardCommand, BoardCommandError, BoardItemId, BoardPatch, BoardPatchKind,
};

/// What a [`BoardCommand::SetBoardSketchBake`] replaced, to put back bit for
/// bit: the stored sketch, the outline when the bake wrote one, the whole
/// zone and drawing lists, and the position of each footprint it moved.
#[derive(Debug, Clone, PartialEq)]
pub struct SketchBakeSnapshot {
    sketch: Option<Box<BoardSketch>>,
    outline: Option<Vec<Point>>,
    zones: Vec<Zone>,
    graphics: Vec<BoardGraphic>,
    positions: Vec<(Uuid, Point)>,
}

impl BoardCommand {
    /// [`BoardCommand::set_board_sketch`] with the pours, mechanical
    /// drawings and component anchors the sketch baked to
    /// (`signex_bake::bake_board_with_items`). Records in the sketch which
    /// of those it baked, so it keeps owning them once their entities go.
    pub fn set_board_sketch_with_items(
        mut sketch: SketchData,
        baked: BakedBoard,
        items: SketchBoardItems,
    ) -> Self {
        for kind in BOARD_ITEM_KINDS {
            let count = items.count(kind).unwrap_or(0);
            sketch.record_baked(kind, count > 0);
        }
        let (stored, outline) = BoardSketch::from_bake(sketch, baked);
        BoardCommand::SetBoardSketchBake {
            sketch: Some(Box::new(stored)),
            outline,
            items: Box::new(items),
        }
    }
}

pub(in crate::pcb) fn set(
    board: &mut PcbBoard,
    sketch: Option<Box<BoardSketch>>,
    outline: Option<Vec<Point>>,
    items: SketchBoardItems,
) -> Result<Applied, BoardCommandError> {
    if let Some(stored) = sketch.as_deref() {
        refuse_non_finite(stored)?;
    }
    if outline.iter().flatten().any(|p| !finite(*p)) {
        return Err(BoardCommandError::NonFinite { field: "outline" });
    }
    refuse_non_finite_items(&items)?;
    if let Some(anchor) = items
        .anchors
        .iter()
        .find(|a| !board.footprints.iter().any(|fp| fp.uuid == a.footprint))
    {
        return Err(BoardCommandError::FootprintNotFound(anchor.footprint));
    }

    let owned = OwnedItems::of(board.sketch.as_ref(), sketch.as_deref());
    let edits: HashMap<Uuid, PourEdits> = (board.zones.iter())
        .filter(|zone| owned.holds(zone.uuid))
        .map(|zone| (zone.uuid, PourEdits::of(zone)))
        .collect();
    let zones = board
        .zones
        .iter()
        .filter(|zone| !owned.holds(zone.uuid))
        .cloned()
        .chain(items.zones.into_iter().map(|zone| keep_edits(zone, &edits)))
        .collect();
    let drawn: HashMap<Uuid, &BoardGraphic> = (board.graphics.iter())
        .filter(|graphic| owned.holds(graphic.uuid))
        .map(|graphic| (graphic.uuid, graphic))
        .collect();
    let graphics = board
        .graphics
        .iter()
        .filter(|graphic| !owned.holds(graphic.uuid))
        .cloned()
        .chain(items.graphics.into_iter().map(|g| keep_drawn(g, &drawn)))
        .collect();
    // One entry per footprint, its position before the command: a footprint
    // two anchors name ends at the last and comes back to where it began.
    let mut positions: Vec<(Uuid, Point)> = Vec::new();
    for anchor in &items.anchors {
        let Some(fp) = board
            .footprints
            .iter_mut()
            .find(|fp| fp.uuid == anchor.footprint && !fp.locked)
        else {
            continue;
        };
        let before = std::mem::replace(&mut fp.position, anchor.position);
        if !positions.iter().any(|(id, _)| *id == fp.uuid) {
            positions.push((fp.uuid, before));
        }
    }
    let snapshot = SketchBakeSnapshot {
        zones: std::mem::replace(&mut board.zones, zones),
        graphics: std::mem::replace(&mut board.graphics, graphics),
        sketch: std::mem::replace(&mut board.sketch, sketch.map(|stored| *stored)).map(Box::new),
        outline: outline.map(|points| std::mem::replace(&mut board.outline, points)),
        positions,
    };
    Ok(applied(snapshot))
}

/// Put back what a [`BoardCommand::SetBoardSketchBake`] replaced. Only the
/// footprints are checked: the values were on the board before.
pub(in crate::pcb) fn restore(
    board: &mut PcbBoard,
    snapshot: SketchBakeSnapshot,
) -> Result<Applied, BoardCommandError> {
    if let Some((gone, _)) = snapshot
        .positions
        .iter()
        .find(|(id, _)| !board.footprints.iter().any(|fp| fp.uuid == *id))
    {
        return Err(BoardCommandError::FootprintNotFound(*gone));
    }
    let mut positions = Vec::with_capacity(snapshot.positions.len());
    for (id, at) in snapshot.positions {
        if let Some(fp) = board.footprints.iter_mut().find(|fp| fp.uuid == id) {
            positions.push((id, std::mem::replace(&mut fp.position, at)));
        }
    }
    let undone = SketchBakeSnapshot {
        zones: std::mem::replace(&mut board.zones, snapshot.zones),
        graphics: std::mem::replace(&mut board.graphics, snapshot.graphics),
        sketch: std::mem::replace(&mut board.sketch, snapshot.sketch.map(|s| *s)).map(Box::new),
        outline: snapshot
            .outline
            .map(|points| std::mem::replace(&mut board.outline, points)),
        positions,
    };
    Ok(applied(undone))
}

fn applied(inverse: SketchBakeSnapshot) -> Applied {
    Applied {
        inverse: BoardCommand::RestoreBoardSketchBake(Box::new(inverse)),
        patch: BoardPatch {
            kind: BoardPatchKind::BoardSketchReplaced,
            items: Vec::new(),
        },
    }
}

/// What a board sketch owns on the board: the items of every entity of the
/// sketch it replaces and of the one it stores, pattern instances included.
struct OwnedItems {
    entities: HashSet<Uuid>,
    instance_owners: HashSet<u128>,
}

impl OwnedItems {
    fn of(before: Option<&BoardSketch>, after: Option<&BoardSketch>) -> Self {
        let entities: HashSet<Uuid> = [before, after]
            .into_iter()
            .flatten()
            .flat_map(|stored| stored.sketch.entities.iter().map(|e| e.id.0))
            .collect();
        let instance_owners = entities.iter().copied().map(instance_owner_key).collect();
        Self {
            entities,
            instance_owners,
        }
    }

    fn holds(&self, item: Uuid) -> bool {
        self.entities.contains(&item)
            || owner_key_of(item).is_some_and(|key| self.instance_owners.contains(&key))
    }
}

/// The zones and drawings on `board` a bake storing `next` replaces.
pub(in crate::pcb) fn owned_item_ids(
    board: &PcbBoard,
    next: Option<&BoardSketch>,
) -> Vec<BoardItemId> {
    let owned = OwnedItems::of(board.sketch.as_ref(), next);
    let zones = (board.zones.iter())
        .filter(|zone| owned.holds(zone.uuid))
        .map(|zone| BoardItemId::Zone(zone.uuid));
    let graphics = (board.graphics.iter())
        .filter(|graphic| owned.holds(graphic.uuid))
        .map(|graphic| BoardItemId::Graphic(graphic.uuid));
    zones.chain(graphics).collect()
}

/// The board edits of a pour a re-bake keeps (#2706, decision 8), and its
/// lock (#2582), and its own board-edge clearance (#4380).
#[derive(Clone, Copy)]
struct PourEdits {
    shelved: bool,
    unfilled: bool,
    locked: bool,
    edge_clearance: Option<f64>,
}

impl PourEdits {
    fn of(zone: &Zone) -> Self {
        Self {
            shelved: zone.shelved,
            unfilled: zone.unfilled,
            locked: zone.locked,
            edge_clearance: zone.edge_clearance,
        }
    }
}

/// A pour the sketch re-bakes under the same uuid keeps whether it was
/// shelved, unfilled and locked on the board, and its own edge clearance
/// (the bake never writes one); a new pour keeps what the bake wrote.
fn keep_edits(mut zone: Zone, edits: &HashMap<Uuid, PourEdits>) -> Zone {
    if let Some(kept) = edits.get(&zone.uuid) {
        zone.shelved |= kept.shelved;
        zone.unfilled |= kept.unfilled;
        zone.locked |= kept.locked;
        zone.edge_clearance = zone.edge_clearance.or(kept.edge_clearance);
    }
    zone
}

/// A drawing the sketch re-bakes under the same uuid keeps its lock
/// (#2582), its end cap (#2575) and whether it is filled (#4324); the
/// sketch still owns its shape, so a locked drawing takes the new geometry
/// (Caner, 2026-11-29).
fn keep_drawn(mut graphic: BoardGraphic, drawn: &HashMap<Uuid, &BoardGraphic>) -> BoardGraphic {
    if let Some(was) = drawn.get(&graphic.uuid) {
        graphic.locked |= was.locked;
        graphic.end_cap = was.end_cap;
        graphic.filled = was.filled;
    }
    graphic
}

fn finite(p: Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

/// A NaN or infinity in a baked item would make the board unsaveable.
fn refuse_non_finite_items(items: &SketchBoardItems) -> Result<(), BoardCommandError> {
    #[derive(Serialize)]
    struct Rows<'a> {
        zones: &'a [Zone],
        graphics: &'a [BoardGraphic],
    }
    if items.anchors.iter().any(|a| !finite(a.position)) {
        return Err(BoardCommandError::NonFinite { field: "position" });
    }
    let rows = Rows {
        zones: &items.zones,
        graphics: &items.graphics,
    };
    match first_non_finite_path(&rows) {
        Ok(None) => Ok(()),
        Ok(Some(path)) => Err(BoardCommandError::NonFiniteSketch(path)),
        Err(error) => Err(BoardCommandError::NonFiniteSketch(error.to_string())),
    }
}

#[cfg(test)]
#[path = "board_sketch_items_tests.rs"]
mod tests;
