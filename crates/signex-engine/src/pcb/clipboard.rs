//! Copy board objects and paste them onto a board (#2361, #3508).
//!
//! Pure: [`BoardClipboard::copy`] reads a board, and
//! [`BoardClipboard::paste_command`] returns the one `AddItems` command a
//! paste runs as one undo step. Geometry is held relative to the copy's
//! origin; nets are held by name, so a paste finds them on any board. The
//! copy lives in memory only: it is never written to a file or to the
//! system clipboard.

use std::collections::{BTreeMap, HashMap};

use signex_types::pcb::{Footprint, PadNet, PcbBoard, Point, Segment, Via, Zone};
use signex_types::pcb_options::GridUse;
use signex_types::pcb_pad_rings::retain_on;
use signex_types::pcb_stack::board_copper_layers;
use uuid::Uuid;

use super::command::BoardCommand;
use super::dimension_refit::pad_hole_id;
use super::error::BoardCommandError;
use super::footprint_content::sync_text_properties;
use super::item_move::shift_item;
use super::items::{BoardItem, BoardItemId, append_unchecked, cloned};
use super::placement::snap_delta;

mod anchors;
mod layers;

use anchors::{item_anchors, lands_on_its_kind};
use layers::{first_missing, footprint_layers, item_layers};

/// Footprints (with their pads), tracks, vias and the other board items
/// copied from a board.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardClipboard {
    footprints: Vec<Footprint>,
    segments: Vec<Segment>,
    vias: Vec<Via>,
    /// Drawn areas, board strings, free arcs, pads and dimensions, and
    /// drawings (#3508), in the order they were named.
    others: Vec<BoardItem>,
    /// The name of each net number the tracks, vias, areas and arcs carry
    /// on the board they were copied from. A pad carries its net's name
    /// itself.
    net_names: BTreeMap<u32, String>,
    /// Where the copy sat on its board: the centre of its items, on the grid.
    origin: Point,
}

impl BoardClipboard {
    /// Copy `items` of `board`. The origin is the centre of the items'
    /// anchors (footprint origins, track ends, via centres, area corners,
    /// the points of the other items) put on the `grid_mm` grid, so items
    /// on the grid stay on it when pasted. A Net Blanket's pour is not
    /// carried. `None` when nothing in `items` is carried; an id not on the
    /// board refuses the copy.
    pub fn copy(
        board: &PcbBoard,
        items: &[BoardItemId],
        grid_mm: f64,
    ) -> Result<Option<Self>, BoardCommandError> {
        let mut copy = Self {
            footprints: Vec::new(),
            segments: Vec::new(),
            vias: Vec::new(),
            others: Vec::new(),
            net_names: BTreeMap::new(),
            origin: Point::new(0.0, 0.0),
        };
        for &id in items {
            match cloned(board, id).ok_or(BoardCommandError::ItemNotFound(id))? {
                BoardItem::Footprint(fp) => copy.footprints.push(fp),
                BoardItem::Segment(segment) => copy.segments.push(segment),
                BoardItem::Via(via) => copy.vias.push(via),
                // Update PCB keeps one pour per Net Blanket; a copy of it
                // would be a second following the same blanket (#2664),
                // also of a link only a later build reads (#3549).
                BoardItem::Zone(zone) if zone.may_follow_a_blanket() => {}
                // A stored source fill is copper at the copied place: the
                // pasted pour fills here instead (#4575).
                BoardItem::Zone(zone) => copy.others.push(BoardItem::Zone(Zone {
                    source_fill: None,
                    ..zone
                })),
                other => copy.others.push(other),
            }
        }
        let Some(centre) = copy.anchor_centre() else {
            return Ok(None);
        };
        let snapped = snap_delta(Point::new(0.0, 0.0), centre, grid_mm);
        copy.origin = if snapped.x.is_finite() && snapped.y.is_finite() {
            snapped
        } else {
            centre
        };
        copy.translate(Point::new(-copy.origin.x, -copy.origin.y));
        let other_nets = copy.others.iter().filter_map(|item| match item {
            BoardItem::Zone(zone) => Some(zone.net),
            BoardItem::Arc(arc) => Some(arc.net),
            _ => None,
        });
        let used: Vec<u32> = copy
            .segments
            .iter()
            .map(|s| s.net)
            .chain(copy.vias.iter().map(|v| v.net))
            .chain(other_nets)
            .filter(|net| *net != 0)
            .collect();
        copy.net_names = board
            .nets
            .iter()
            .filter(|net| used.contains(&net.number))
            .map(|net| (net.number, net.name.clone()))
            .collect();
        Ok(Some(copy))
    }

    /// The ones of `items` a copy carries: all but a pour that may follow a
    /// Net Blanket, so a Cut deletes exactly what it copies (#3549).
    pub fn carried(board: &PcbBoard, items: &[BoardItemId]) -> Vec<BoardItemId> {
        let left_out = |uuid: &Uuid| {
            (board.zones.iter()).any(|zone| zone.uuid == *uuid && zone.may_follow_a_blanket())
        };
        (items.iter())
            .filter(|id| !matches!(id, BoardItemId::Zone(uuid) if left_out(uuid)))
            .copied()
            .collect()
    }

    /// Where the copy sat on the board it was copied from.
    pub fn origin(&self) -> Point {
        self.origin
    }

    /// Whether pasting at `at` would land an item exactly on one of its kind
    /// already on `board`: a footprint or via at the same point, a track on
    /// the same two ends, any other item on the same points and layers (a
    /// string also with the same text).
    pub fn lands_on_a_copy(&self, board: &PcbBoard, at: Point) -> bool {
        let key = |p: &Point| signex_net::pt_key(p);
        let shifted = |p: &Point| key(&Point::new(p.x + at.x, p.y + at.y));
        let ends = |a: (i64, i64), b: (i64, i64)| (a.min(b), a.max(b));
        let footprint = (self.footprints.iter()).any(|fp| {
            let wanted = shifted(&fp.position);
            (board.footprints.iter()).any(|other| key(&other.position) == wanted)
        });
        let via = self.vias.iter().any(|via| {
            let wanted = shifted(&via.position);
            (board.vias.iter()).any(|other| key(&other.position) == wanted)
        });
        let track = self.segments.iter().any(|segment| {
            let wanted = ends(shifted(&segment.start), shifted(&segment.end));
            (board.segments.iter()).any(|other| ends(key(&other.start), key(&other.end)) == wanted)
        });
        let other = (self.others.iter()).any(|item| {
            let mut moved = item.clone();
            shift_item(&mut moved, at);
            lands_on_its_kind(board, &moved)
        });
        footprint || via || track || other
    }

    /// How many items the copy holds (a footprint counts once).
    pub fn len(&self) -> usize {
        self.footprints.len() + self.segments.len() + self.vias.len() + self.others.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Which grid a paste of the copy snaps to (#2374): the components
    /// grid when it holds a footprint.
    pub fn grid_use(&self) -> GridUse {
        if self.footprints.is_empty() {
            GridUse::NonComponents
        } else {
            GridUse::Components
        }
    }

    /// The copied items with the origin at (0, 0), on a board that is
    /// otherwise empty and has `like`'s layers and nets: what a preview of
    /// the paste draws.
    pub fn preview_board(&self, like: &PcbBoard) -> PcbBoard {
        let mut preview = PcbBoard {
            uuid: like.uuid,
            version: like.version,
            generator: like.generator.clone(),
            thickness: like.thickness,
            outline: Vec::new(),
            layers: like.layers.clone(),
            setup: like.setup.clone(),
            nets: like.nets.clone(),
            footprints: self.footprints.clone(),
            segments: self.segments.clone(),
            vias: self.vias.clone(),
            zones: Vec::new(),
            graphics: Vec::new(),
            texts: Vec::new(),
            free: Default::default(),
            sketch: None,
            stackup: None,
            rooms: Vec::new(),
            options: Default::default(),
            unknown: Default::default(),
        };
        for item in &self.others {
            append_unchecked(&mut preview, item.clone());
        }
        preview
    }

    /// The command that adds a copy to `target` with its origin at `at`,
    /// and the ids it adds. Every item and pad takes an id from `new_id`. A
    /// footprint takes the designator `rename` gives it, or keeps its own on
    /// `None`; it keeps its schematic link only when no footprint of
    /// `target` holds that link, so a cut part pasted back stays linked and a
    /// copy of a placed part does not claim its symbol. Copper (and a drawn
    /// area) keeps its net when `target` has a net of that name, and has
    /// none otherwise. A free pad keeps its number, as the Pad tool places
    /// pads of one number. A dimension measures the pasted copy of what it
    /// names (an arc or circle, a pad's rim or drill hole, an angular edge,
    /// a leader's object: any pasted item, part, track and via included)
    /// when that is pasted with it, and nothing otherwise.
    ///
    /// Refused whole when an item (a footprint by its own layer, a pad's or
    /// a drawing's) is on a copper layer `target` does not have, as the
    /// command refuses any other item it cannot add: saved there, the item
    /// would be on a layer nothing shows.
    pub fn paste_command(
        &self,
        target: &PcbBoard,
        at: Point,
        new_id: &mut impl FnMut() -> Uuid,
        rename: &mut impl FnMut(&str) -> Option<String>,
    ) -> Result<(BoardCommand, Vec<BoardItemId>), BoardCommandError> {
        if let Some(layer) = self.missing_layer(target) {
            return Err(BoardCommandError::LayerNotOnBoard(layer.to_owned()));
        }
        let nets = PasteNets::new(target, &self.net_names);
        // #3499: a removed-ring token of a layer the target lacks is dropped,
        // and a pad's outer token (stale: a pad keeps its outer rings).
        let copper = board_copper_layers(&target.layers);
        let inner: Vec<_> = (copper.iter().copied())
            .filter(|layer| matches!(layer, signex_types::pcb_layer::CopperLayer::Inner(_)))
            .collect();
        let shift = |p: Point| Point::new(p.x + at.x, p.y + at.y);
        let mut items = Vec::with_capacity(self.len());
        // Every pasted item's new id by its source's, for the dimensions
        // pasted with what they measure (`relink_dimensions`).
        let mut renewed: HashMap<Uuid, Uuid> = HashMap::with_capacity(self.len());
        for source in &self.footprints {
            let mut fp = source.clone();
            fp.uuid = new_id();
            renewed.insert(source.uuid, fp.uuid);
            fp.position = shift(fp.position);
            if let Some(designator) = rename(&fp.reference) {
                fp.reference = designator;
                sync_text_properties(&mut fp);
            }
            let linked_elsewhere = fp.schematic_link.as_ref().is_some_and(|link| {
                target
                    .footprints
                    .iter()
                    .any(|other| other.schematic_link.as_ref() == Some(link))
            });
            if linked_elsewhere {
                fp.schematic_link = None;
            }
            for cutout in &mut fp.cutouts {
                cutout.uuid = new_id();
            }
            for keepout in &mut fp.keepouts {
                keepout.uuid = new_id();
            }
            for pad in &mut fp.pads {
                let source = pad.uuid;
                pad.uuid = new_id();
                renew_pad(&mut renewed, source, pad.uuid);
                pad.net = nets.pad(pad.net.take());
                retain_on(&mut pad.removed_rings, &inner);
            }
            items.push(BoardItem::Footprint(fp));
        }
        for source in &self.segments {
            let mut segment = source.clone();
            segment.uuid = new_id();
            renewed.insert(source.uuid, segment.uuid);
            segment.start = shift(segment.start);
            segment.end = shift(segment.end);
            segment.net = nets.number(segment.net);
            items.push(BoardItem::Segment(segment));
        }
        for source in &self.vias {
            let mut via = source.clone();
            via.uuid = new_id();
            renewed.insert(source.uuid, via.uuid);
            via.position = shift(via.position);
            via.net = nets.number(via.net);
            retain_on(&mut via.removed_rings, &copper);
            items.push(BoardItem::Via(via));
        }
        let mut others = self.paste_others(at, &nets, new_id, &mut renewed);
        for item in &mut others {
            if let BoardItem::FreePad(pad) = item {
                retain_on(&mut pad.removed_rings, &inner);
            }
        }
        relink_dimensions(&mut others, &renewed);
        items.extend(others);
        let ids = items.iter().map(BoardItem::id).collect();
        Ok((BoardCommand::AddItems { items }, ids))
    }

    /// How many dimensions of the copy have a kind this build does not know
    /// (copied from a read-only board of a later build). A paste leaves
    /// them out: on this board they would make every save fail. The caller
    /// says so in Messages.
    pub fn unknown_kind_dimensions(&self) -> usize {
        self.others.iter().filter(|item| unknown_kind(item)).count()
    }

    /// The areas, strings, free arcs, pads and dimensions, and drawings of
    /// the copy moved by `at`, each with an id from `new_id`, noted in
    /// `renewed` by its source's, and its net found by name in `nets`; a
    /// dimension of an unknown kind is left out.
    fn paste_others(
        &self,
        at: Point,
        nets: &PasteNets<'_>,
        new_id: &mut impl FnMut() -> Uuid,
        renewed: &mut HashMap<Uuid, Uuid>,
    ) -> Vec<BoardItem> {
        let mut items = Vec::with_capacity(self.others.len());
        for source in self.others.iter().filter(|item| !unknown_kind(item)) {
            let mut item = source.clone();
            let id = new_id();
            renewed.insert(item.id().uuid(), id);
            shift_item(&mut item, at);
            match &mut item {
                BoardItem::Zone(zone) => {
                    let source_net = zone.net;
                    zone.uuid = id;
                    zone.net = nets.number(source_net);
                    zone.net_name = match zone.net {
                        0 => String::new(),
                        _ => nets.name(source_net).unwrap_or_default().to_owned(),
                    };
                }
                BoardItem::Text(text) => text.uuid = id,
                BoardItem::Arc(arc) => {
                    arc.uuid = id;
                    arc.net = nets.number(arc.net);
                }
                BoardItem::FreePad(pad) => {
                    renew_pad(renewed, pad.uuid, id);
                    pad.uuid = id;
                    pad.net = nets.pad(pad.net.take());
                }
                BoardItem::Dimension(dimension) => dimension.uuid = id,
                BoardItem::Graphic(graphic) => graphic.uuid = id,
                // Held in their own lists, never among the others.
                BoardItem::Footprint(_) | BoardItem::Segment(_) | BoardItem::Via(_) => {}
            }
            items.push(item);
        }
        items
    }

    /// The first copper layer an item of the copy is on that `target` does
    /// not have; for a footprint, its own layer, its pads' and its copper
    /// drawings' (#3549).
    fn missing_layer(&self, target: &PcbBoard) -> Option<&str> {
        let footprints = self.footprints.iter().flat_map(footprint_layers);
        let others = self.others.iter().flat_map(item_layers);
        let tracks = self.segments.iter().map(|segment| segment.layer.as_str());
        let vias = (self.vias.iter()).flat_map(|via| via.layers.iter().map(String::as_str));
        first_missing(target, footprints.chain(others).chain(tracks).chain(vias))
    }

    /// The centre of the bounds of the items' anchors; `None` with no items.
    fn anchor_centre(&self) -> Option<Point> {
        let anchors = self
            .footprints
            .iter()
            .map(|fp| fp.position)
            .chain(self.segments.iter().flat_map(|s| [s.start, s.end]))
            .chain(self.vias.iter().map(|v| v.position))
            .chain(self.others.iter().flat_map(item_anchors));
        let mut bounds: Option<(Point, Point)> = None;
        for p in anchors {
            let (lo, hi) = bounds.get_or_insert((p, p));
            *lo = Point::new(lo.x.min(p.x), lo.y.min(p.y));
            *hi = Point::new(hi.x.max(p.x), hi.y.max(p.y));
        }
        bounds.map(|(lo, hi)| Point::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0))
    }

    fn translate(&mut self, by: Point) {
        let shift = |p: &mut Point| *p = Point::new(p.x + by.x, p.y + by.y);
        self.footprints
            .iter_mut()
            .for_each(|fp| shift(&mut fp.position));
        for segment in &mut self.segments {
            shift(&mut segment.start);
            shift(&mut segment.end);
        }
        self.vias
            .iter_mut()
            .for_each(|via| shift(&mut via.position));
        self.others.iter_mut().for_each(|item| shift_item(item, by));
    }
}

/// Whether `item` is a dimension of a kind this build does not know.
fn unknown_kind(item: &BoardItem) -> bool {
    matches!(item, BoardItem::Dimension(d) if d.unknown_kind.is_some())
}

/// The copy's nets, held by name, as numbers of the board a paste lands on.
struct PasteNets<'a> {
    target: HashMap<&'a str, u32>,
    source: &'a BTreeMap<u32, String>,
}

impl<'a> PasteNets<'a> {
    fn new(target: &'a PcbBoard, source: &'a BTreeMap<u32, String>) -> Self {
        let target = (target.nets.iter())
            .map(|net| (net.name.as_str(), net.number))
            .collect();
        Self { target, source }
    }

    /// The name of the copy's net `number`.
    fn name(&self, number: u32) -> Option<&'a str> {
        self.source.get(&number).map(String::as_str)
    }

    /// The target's number for the copy's net `number`; 0 when the target
    /// has no net of that name.
    fn number(&self, number: u32) -> u32 {
        self.name(number)
            .and_then(|name| self.target.get(name))
            .copied()
            .unwrap_or(0)
    }

    /// A pad's net on the target, found by its name; `None` when the
    /// target has no net of that name.
    fn pad(&self, net: Option<PadNet>) -> Option<PadNet> {
        net.and_then(|net| {
            self.target.get(net.name.as_str()).map(|&number| PadNet {
                number,
                name: net.name,
            })
        })
    }
}

/// Each pasted dimension names the pasted copy of what it measures, found
/// in `renewed` (every pasted item's new id by its source's), or nothing
/// when that was not pasted with it: naming the source's would pull the
/// pasted one back onto it (a radial or angular refit, #2507, #2906) or
/// move it with the source (a leader, baseline or datum on an object).
/// Note a pasted pad's new id by its source's, and its drill hole's id
/// (`pad_hole_id`) too, so a dimension on the rim or the hole pasted with
/// it measures the pasted pad (#3611).
fn renew_pad(renewed: &mut HashMap<Uuid, Uuid>, source: Uuid, new: Uuid) {
    renewed.insert(source, new);
    renewed.insert(pad_hole_id(source), pad_hole_id(new));
}

fn relink_dimensions(items: &mut [BoardItem], renewed: &HashMap<Uuid, Uuid>) {
    let relinked = |id: Option<Uuid>| id.and_then(|old| renewed.get(&old).copied());
    for item in items {
        if let BoardItem::Dimension(dimension) = item {
            dimension.measures = relinked(dimension.measures);
            dimension.measures_2 = relinked(dimension.measures_2);
        }
    }
}

#[cfg(test)]
#[path = "clipboard_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "clipboard_kinds_tests.rs"]
mod kinds_tests;

#[cfg(test)]
#[path = "clipboard_dimension_tests.rs"]
mod dimension_tests;

#[cfg(test)]
#[path = "clipboard_footprint_layer_tests.rs"]
mod footprint_layer_tests;
