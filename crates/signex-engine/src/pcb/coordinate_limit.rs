//! The board coordinate limit (#4227): how far from the board file's zero
//! point, on each axis, a stored point may lie. An edit that leaves a point
//! outside is refused (`BoardEngine::execute_batch`); a board read from a
//! file is never refused, and what lies outside it is reported. Which
//! points count: `docs/PCB_TOOLS.md`, "Board coordinate limit".

use std::collections::BTreeMap;
use std::ops::ControlFlow;

use signex_types::pcb::{Footprint, PcbBoard, Point};
use signex_types::sketch::entity::EntityKind;
use uuid::Uuid;

use super::items::BoardItemId;

/// What a stored point belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LimitedPart {
    Item(BoardItemId),
    Room(Uuid),
    /// The board outline.
    Outline,
    /// The board origin.
    Origin,
    /// A point of the board sketch, by its entity id.
    SketchPoint(Uuid),
    /// A keepout, cutout, hole or V-score the board sketch baked.
    Keepout(Uuid),
    Cutout(Uuid),
    Hole(Uuid),
    VScore(Uuid),
}

impl LimitedPart {
    /// The part's own id; none for the outline and the origin, which are
    /// one per board.
    pub fn id(self) -> Option<Uuid> {
        match self {
            Self::Item(item) => Some(item.uuid()),
            Self::Room(id)
            | Self::SketchPoint(id)
            | Self::Keepout(id)
            | Self::Cutout(id)
            | Self::Hole(id)
            | Self::VScore(id) => Some(id),
            Self::Outline | Self::Origin => None,
        }
    }
}

/// What kind of part a [`PartLabel`] names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartNoun {
    Footprint,
    Track,
    Via,
    Zone,
    Text,
    Arc,
    FreePad,
    Dimension,
    Drawing,
    Room,
    Outline,
    Origin,
    SketchPoint,
    Keepout,
    Cutout,
    Hole,
    VScore,
}

impl PartNoun {
    /// The English noun, for the engine's refusal text.
    pub fn english(self) -> &'static str {
        match self {
            Self::Footprint => "footprint",
            Self::Track => "track",
            Self::Via => "via",
            Self::Zone => "zone",
            Self::Text => "string",
            Self::Arc => "arc",
            Self::FreePad => "free pad",
            Self::Dimension => "dimension",
            Self::Drawing => "drawing",
            Self::Room => "room",
            Self::Outline => "the board outline",
            Self::Origin => "the board origin",
            Self::SketchPoint => "sketch point",
            Self::Keepout => "keepout",
            Self::Cutout => "cutout",
            Self::Hole => "hole",
            Self::VScore => "V-score",
        }
    }
}

/// How a part is named to a person: a footprint by its designator, a room
/// by its name, a zone by its net, anything else by a short id; the outline
/// and the origin by their noun alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartLabel {
    pub noun: PartNoun,
    pub name: Option<String>,
}

impl std::fmt::Display for PartLabel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.name {
            Some(name) => write!(f, "{} {name}", self.noun.english()),
            None => f.write_str(self.noun.english()),
        }
    }
}

/// The parts with a stored point outside it, each with all its points.
pub type Outside = BTreeMap<LimitedPart, Vec<Point>>;

/// Whether `point` is at most `limit_mm` from the file's zero point on
/// each axis.
pub fn is_inside(point: Point, limit_mm: f64) -> bool {
    point.x.abs() <= limit_mm && point.y.abs() <= limit_mm
}

/// Every part of `board` with a stored point outside `limit_mm`, with its
/// stored points, in a fixed order. Only those parts are kept.
pub fn outside_limit(board: &PcbBoard, limit_mm: f64) -> Outside {
    let mut outside = Outside::new();
    let mut points = Vec::new();
    let walked = visit_parts(board, &mut |part, stored| {
        points.clear();
        points.extend(stored);
        if points.iter().any(|point| !is_inside(*point, limit_mm)) {
            outside.insert(part, points.clone());
        }
        ControlFlow::Continue(())
    });
    match walked {
        ControlFlow::Continue(()) | ControlFlow::Break(()) => outside,
    }
}

/// The first part of `board` with a point outside `limit_mm` that the part
/// did not have in `before`: a part put or moved outside, or one outside
/// whose outside point moved to another place outside. A part outside may
/// keep its outside points while others move, so an item too large can be
/// brought back inside one point at a time. The walk stops there, and only
/// parts outside are compared with `before`.
pub fn first_newly_outside(
    before: &Outside,
    board: &PcbBoard,
    limit_mm: f64,
) -> Option<LimitedPart> {
    let mut found = None;
    let walked = visit_parts(board, &mut |part, stored| {
        let known = before.get(&part).map_or(&[][..], Vec::as_slice);
        let mut stored = stored;
        let adds = Iterator::any(&mut stored, |point| {
            !is_inside(point, limit_mm) && !known.contains(&point)
        });
        if !adds {
            return ControlFlow::Continue(());
        }
        found = Some(part);
        ControlFlow::Break(())
    });
    match walked {
        ControlFlow::Continue(()) | ControlFlow::Break(()) => found,
    }
}

/// How `part` of `board` is named; one no longer on the board is named by
/// its short id.
pub fn part_label(board: &PcbBoard, part: LimitedPart) -> PartLabel {
    let named = |noun, name: Option<&str>, id: Uuid| PartLabel {
        noun,
        name: Some(name.map_or_else(|| short_id(id), str::to_string)),
    };
    let short = |noun, id: Uuid| named(noun, None, id);
    fn given(name: &str) -> Option<&str> {
        Some(name.trim()).filter(|name| !name.is_empty())
    }
    match part {
        LimitedPart::Item(item) => match item {
            BoardItemId::Footprint(id) => {
                let footprint = board.footprints.iter().find(|f| f.uuid == id);
                named(
                    PartNoun::Footprint,
                    footprint.and_then(|f| given(&f.reference)),
                    id,
                )
            }
            BoardItemId::Segment(id) => short(PartNoun::Track, id),
            BoardItemId::Via(id) => short(PartNoun::Via, id),
            BoardItemId::Zone(id) => {
                let zone = board.zones.iter().find(|z| z.uuid == id);
                named(PartNoun::Zone, zone.and_then(|z| given(&z.net_name)), id)
            }
            BoardItemId::Text(id) => short(PartNoun::Text, id),
            BoardItemId::Arc(id) => short(PartNoun::Arc, id),
            BoardItemId::FreePad(id) => short(PartNoun::FreePad, id),
            BoardItemId::Dimension(id) => short(PartNoun::Dimension, id),
            BoardItemId::Graphic(id) => short(PartNoun::Drawing, id),
        },
        LimitedPart::Room(id) => {
            let room = board.rooms.iter().find(|r| r.uuid == id);
            named(PartNoun::Room, room.and_then(|r| given(&r.name)), id)
        }
        LimitedPart::Outline => PartLabel {
            noun: PartNoun::Outline,
            name: None,
        },
        LimitedPart::Origin => PartLabel {
            noun: PartNoun::Origin,
            name: None,
        },
        LimitedPart::SketchPoint(id) => short(PartNoun::SketchPoint, id),
        LimitedPart::Keepout(id) => short(PartNoun::Keepout, id),
        LimitedPart::Cutout(id) => short(PartNoun::Cutout, id),
        LimitedPart::Hole(id) => short(PartNoun::Hole, id),
        LimitedPart::VScore(id) => short(PartNoun::VScore, id),
    }
}

/// The first eight hex digits of `id`.
fn short_id(id: Uuid) -> String {
    let mut digits = id.simple().to_string();
    digits.truncate(8);
    digits
}

/// The visitor [`visit_parts`] calls with each part and its stored points.
type Visit<'a> = dyn FnMut(LimitedPart, &mut dyn Iterator<Item = Point>) -> ControlFlow<()> + 'a;

/// Call `visit` with every part of `board` that holds stored points, in a
/// fixed order, until it breaks. No part's points are collected here.
fn visit_parts(board: &PcbBoard, visit: &mut Visit<'_>) -> ControlFlow<()> {
    let item = LimitedPart::Item;
    let one = std::iter::once;
    for footprint in &board.footprints {
        let part = item(BoardItemId::Footprint(footprint.uuid));
        visit(part, &mut footprint_points(footprint))?;
    }
    for s in &board.segments {
        let points = &mut [s.start, s.end].into_iter();
        visit(item(BoardItemId::Segment(s.uuid)), points)?;
    }
    for via in &board.vias {
        visit(item(BoardItemId::Via(via.uuid)), &mut one(via.position))?;
    }
    for zone in &board.zones {
        let holes = zone.holes.iter().flatten();
        let points = &mut zone.outline.iter().chain(holes).copied();
        visit(item(BoardItemId::Zone(zone.uuid)), points)?;
    }
    for text in &board.texts {
        visit(item(BoardItemId::Text(text.uuid)), &mut one(text.position))?;
    }
    for arc in &board.free.arcs {
        let points = &mut [arc.start, arc.mid, arc.end].into_iter();
        visit(item(BoardItemId::Arc(arc.uuid)), points)?;
    }
    for pad in &board.free.pads {
        visit(item(BoardItemId::FreePad(pad.uuid)), &mut one(pad.position))?;
    }
    for d in &board.free.dimensions {
        let points = &mut [d.start, d.end, d.text_at].into_iter();
        visit(item(BoardItemId::Dimension(d.uuid)), points)?;
    }
    for graphic in &board.graphics {
        let ends = [graphic.start, graphic.end, graphic.center];
        let points = &mut (ends.into_iter().flatten()).chain(graphic.points.iter().copied());
        visit(item(BoardItemId::Graphic(graphic.uuid)), points)?;
    }
    for room in &board.rooms {
        let points = &mut room.outline.corners().into_iter();
        visit(LimitedPart::Room(room.uuid), points)?;
    }
    visit(LimitedPart::Outline, &mut board.outline.iter().copied())?;
    visit(LimitedPart::Origin, &mut one(board.options.origin.at))?;
    visit_sketch(board, visit)
}

/// The board sketch's points and what it baked: keepouts, cutouts, holes
/// and V-scores.
fn visit_sketch(board: &PcbBoard, visit: &mut Visit<'_>) -> ControlFlow<()> {
    let Some(sketch) = &board.sketch else {
        return ControlFlow::Continue(());
    };
    for entity in &sketch.sketch.entities {
        if let EntityKind::Point { x, y } = &entity.kind {
            let point = Point { x: *x, y: *y };
            visit(
                LimitedPart::SketchPoint(entity.id.0),
                &mut std::iter::once(point),
            )?;
        }
    }
    for keepout in &sketch.keepouts {
        let points = &mut keepout.boundary.iter().copied();
        visit(LimitedPart::Keepout(keepout.uuid), points)?;
    }
    for cutout in &sketch.cutouts {
        let points = &mut cutout.boundary.iter().copied();
        visit(LimitedPart::Cutout(cutout.uuid), points)?;
    }
    for hole in &sketch.holes {
        visit(
            LimitedPart::Hole(hole.uuid),
            &mut std::iter::once(hole.position),
        )?;
    }
    for v_score in &sketch.v_scores {
        let points = &mut [v_score.from, v_score.to].into_iter();
        visit(LimitedPart::VScore(v_score.uuid), points)?;
    }
    ControlFlow::Continue(())
}

/// A footprint's stored points on the board: its position, and the points
/// of its pads, drawings, cutouts and property texts placed by its
/// transform (mirrored for a part on the bottom).
fn footprint_points(footprint: &Footprint) -> impl Iterator<Item = Point> + '_ {
    let pads = footprint.pads.iter().map(|pad| pad.position);
    let drawings = footprint.graphics.iter().flat_map(|graphic| {
        let ends = [
            graphic.start,
            graphic.end,
            graphic.center,
            graphic.mid,
            graphic.position,
        ];
        ends.into_iter()
            .flatten()
            .chain(graphic.points.iter().copied())
    });
    let cutouts = (footprint.cutouts.iter()).flat_map(|cutout| cutout.boundary.iter().copied());
    let properties = footprint.properties.iter().filter_map(|p| p.position);
    let placed = (pads.chain(drawings).chain(cutouts).chain(properties))
        .map(|local| footprint.local_to_board(local));
    std::iter::once(footprint.position).chain(placed)
}
