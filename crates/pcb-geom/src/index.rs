//! An R-tree of a board's pads, tracks and vias (and, for selection, the
//! footprint bodies, the drawn areas and the board drawings), and the
//! hit-tests on it.
//!
//! Envelopes are `i128` so every area rstar computes while it builds the
//! tree fits, at any coordinate [`MAX_ABS_NM`](crate::MAX_ABS_NM) allows.

use std::collections::{BTreeMap, HashSet};

use rstar::{AABB, RTree, RTreeObject};
use signex_types::pcb::{PcbBoard, Point, Room, Segment, Via, Zone};
use signex_types::pcb_end_cap::EndCap;
use uuid::Uuid;

use crate::body::footprint_body;
use crate::end_cap::square_ended;
use crate::free::{arc_is_copper, arc_shapes, dimension_shapes, free_pad_shape, text_shape};
use crate::pick_filter::PickKind;
use crate::rect::RectNm;
use crate::region::Polygon;
use crate::shape::Shape;
use crate::text::{BoardTextField, footprint_texts};
use crate::transform::pad_shape;
use crate::units::{GeomError, MAX_ABS_NM, PointNm, mm_to_nm};
use crate::zone_fill::zone_area;

/// A model item the index holds, by identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ItemRef {
    Pad {
        footprint: Uuid,
        pad: Uuid,
    },
    Track(Uuid),
    Via(Uuid),
    /// A footprint as one placed part, hit on its body
    /// ([`footprint_body`](crate::footprint_body)). Only the selection index
    /// ([`BoardIndex::build_selectable`]) holds it.
    Footprint(Uuid),
    /// A keepout, solid region, fill (#2383) or polygon pour (#2216), as
    /// [`PickKind::of_zone`] names it. Only the selection index holds it:
    /// one zero-width capsule per outline edge, plus its area for a click
    /// or a box inside it.
    Zone {
        zone: Uuid,
        kind: PickKind,
    },
    /// A board string (#2373). Only the selection index holds it.
    Text(Uuid),
    /// A free arc (#2373): one capsule per chord. The copper index holds
    /// it on a copper layer; the selection index on any layer.
    Arc(Uuid),
    /// A pad with no footprint (#2373).
    FreePad(Uuid),
    /// A board dimension (#2373): its strokes and the box of its value.
    /// Only the selection index holds it.
    Dimension(Uuid),
    /// A board drawing (#2424): a line, arc, circle, rectangle or text
    /// frame, as [`PickKind::of_graphic`] names it. Only the selection index
    /// holds it: one capsule of its stroke per piece of its outline, and a
    /// text frame's box or a filled drawing's area (#4326) for a click
    /// inside it.
    Graphic {
        graphic: Uuid,
        kind: PickKind,
    },
    /// A footprint's designator or comment (#2368), on the box it fills.
    /// Only the selection index holds it, and only a click picks it: a box
    /// or Select All takes the footprint it belongs to.
    FootprintText {
        footprint: Uuid,
        field: BoardTextField,
    },
    /// A room (#2457). Only the selection index holds it: one zero-width
    /// capsule per outline edge and the box of its name, plus its area for
    /// a click inside it, which picks it only when nothing else is there.
    Room(Uuid),
    /// A footprint's drawing on copper by its place in `graphics` (#2912,
    /// `crate::footprint_copper`); in the copper index only.
    FootprintGraphic {
        footprint: Uuid,
        index: u32,
    },
}

impl ItemRef {
    /// Whether the index holds the item as several entries that share its
    /// identity: a drawn area's, drawing's or room's edges, an arc's chords,
    /// a dimension's strokes, the pieces of a footprint's copper drawing.
    pub fn is_multi_part(self) -> bool {
        matches!(
            self,
            Self::Zone { .. }
                | Self::Graphic { .. }
                | Self::Arc(_)
                | Self::Dimension(_)
                | Self::Room(_)
                | Self::FootprintGraphic { .. }
        )
    }
}

/// The height of a room's name on the board, mm; the canvas draws it this
/// size and the selection index holds its box.
pub const ROOM_LABEL_HEIGHT_MM: f64 = 1.0;
/// How far the name sits in from the room's top-left corner, mm.
pub const ROOM_LABEL_INSET_MM: f64 = 0.6;
/// The width of one character of a room's name, mm: a bold sans-serif's
/// mean advance at [`ROOM_LABEL_HEIGHT_MM`].
const ROOM_LABEL_ADVANCE_MM: f64 = 0.62;

/// The box of a room's name, least and greatest corner, mm: at the top-left
/// of the box round its outline.
pub fn room_label_box(room: &Room) -> Option<(Point, Point)> {
    let b = room.outline.bounds()?;
    let min = Point::new(b.x_mm + ROOM_LABEL_INSET_MM, b.y_mm + ROOM_LABEL_INSET_MM);
    let width = room.name.chars().count() as f64 * ROOM_LABEL_ADVANCE_MM;
    Some((min, Point::new(min.x + width, min.y + ROOM_LABEL_HEIGHT_MM)))
}

/// An item and its copper, as stored in the tree.
#[derive(Debug, Clone, PartialEq)]
pub struct IndexedItem {
    pub item: ItemRef,
    pub shape: Shape,
    envelope: AABB<[i128; 2]>,
}

impl IndexedItem {
    /// Refuses a shape beyond [`MAX_ABS_NM`], like the model boundary does.
    pub fn new(item: ItemRef, shape: Shape) -> Result<Self, GeomError> {
        shape.check_limits()?;
        let envelope = envelope_of(&shape.aabb());
        Ok(IndexedItem {
            item,
            shape,
            envelope,
        })
    }
}

impl RTreeObject for IndexedItem {
    type Envelope = AABB<[i128; 2]>;

    fn envelope(&self) -> Self::Envelope {
        self.envelope
    }
}

/// An item left out of the index because its geometry did not convert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rejected {
    pub item: ItemRef,
    pub error: GeomError,
}

/// How a marquee selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RectSelect {
    /// The item's copper lies wholly inside the rectangle.
    Inside,
    /// The item's copper shares a point with the rectangle.
    Touching,
}

/// The spatial index of one board.
#[derive(Debug, Default)]
pub struct BoardIndex {
    tree: RTree<IndexedItem>,
    rejected: Vec<Rejected>,
    /// The drawn areas, for the hits inside them.
    areas: Vec<Area>,
    /// How many entries each arc and dimension has: a box takes one only
    /// when it holds them all.
    parts: BTreeMap<ItemRef, usize>,
    /// Each placed part's own keepouts (#4357), as their part: a click
    /// inside one picks the part. Kept out of the tree, so a box select and
    /// an item's box still read the part's body only.
    owned_keepouts: Vec<IndexedItem>,
}

/// A drawn area's or board drawing's outline: its edges, a zone's hole
/// edges among them, are in the tree, one entry each.
#[derive(Debug, Clone)]
pub(crate) struct Area {
    pub(crate) item: ItemRef,
    /// The outline and, for a zone, its usable holes (#899).
    pub(crate) region: Polygon,
    pub(crate) bounds: RectNm,
    /// How many tree entries the item has: a box holds the item wholly
    /// when it holds every one.
    pub(crate) edges: usize,
    /// A click or box inside `region`, clear of its edges and outside its
    /// holes, takes the item: an area, a text frame's box. An outline
    /// drawing is taken on its stroke only.
    pub(crate) inside: bool,
    /// For a zone whose outline crosses itself or holds no area, the copper
    /// it holds (`region::drawn_or_normalised`, #4266), which "inside" is
    /// read from; `None` reads `region` itself.
    pub(crate) copper: Option<Vec<Polygon>>,
}

impl Area {
    /// Whether `p` is inside the area (in or on it, out of its holes).
    pub(crate) fn holds(&self, p: PointNm) -> bool {
        match &self.copper {
            Some(pieces) => pieces.iter().any(|piece| piece.contains_point(p)),
            None => self.region.contains_point(p),
        }
    }
}

impl BoardIndex {
    /// Index every pad, track and via of `board`. An item whose geometry
    /// cannot convert is listed in [`rejected`](Self::rejected), not dropped
    /// silently.
    pub fn build(board: &PcbBoard) -> Self {
        Self::build_with(board, false)
    }

    /// [`build`](Self::build) plus each footprint's body as an
    /// [`ItemRef::Footprint`] and each drawn area as an [`ItemRef::Zone`],
    /// for hover and selection. Connectivity reads
    /// [`build`](Self::build), which holds copper only.
    pub fn build_selectable(board: &PcbBoard) -> Self {
        Self::build_with(board, true)
    }

    fn build_with(board: &PcbBoard, bodies: bool) -> Self {
        let Entries {
            mut items,
            mut rejected,
            areas,
        } = entries(board, bodies, &|_| true);
        let mut seen = HashSet::new();
        items.retain(|indexed| {
            // An area's or drawing's edges, an arc's chords and a dimension's
            // strokes share its identity.
            if indexed.item.is_multi_part() {
                return true;
            }
            let first = seen.insert(indexed.item);
            if !first {
                rejected.push(Rejected {
                    item: indexed.item,
                    error: GeomError::DuplicateItem,
                });
            }
            first
        });
        BoardIndex {
            parts: count_parts(&items),
            tree: RTree::bulk_load(items),
            rejected,
            areas,
            owned_keepouts: if bodies {
                owned_keepouts(board)
            } else {
                Vec::new()
            },
        }
    }
}

/// Each placed part's own keepouts as entries of their part (#4357): the
/// placed outline as a polygon, so a point inside it is on the part. One
/// whose outline cannot convert is left out: the design rule check says so
/// for the keepout.
fn owned_keepouts(board: &PcbBoard) -> Vec<IndexedItem> {
    let mut out = Vec::new();
    for footprint in &board.footprints {
        for keepout in footprint.placed_keepouts() {
            let ring: Option<Vec<PointNm>> = (keepout.boundary.iter())
                .map(|p| PointNm::from_mm(*p, "keepout.boundary").ok())
                .collect();
            let Some(ring) = ring.filter(|r| r.len() >= 3) else {
                continue;
            };
            let shape = Shape::Polygon {
                ring: ring.into(),
                radius: 0,
            };
            if let Ok(entry) = IndexedItem::new(ItemRef::Footprint(footprint.uuid), shape) {
                out.push(entry);
            }
        }
    }
    out
}

/// The tree entries, refusals and areas of a board's items.
pub(crate) struct Entries {
    pub(crate) items: Vec<IndexedItem>,
    pub(crate) rejected: Vec<Rejected>,
    pub(crate) areas: Vec<Area>,
}

/// The entries of the items of `board` whose uuid `want` takes (a pad by its
/// own uuid, a footprint text by its footprint's), with the bodies, texts,
/// areas, drawings and rooms when `bodies`: what the index holds, and what
/// [`item_box`](crate::item_box) boxes, from one list.
pub(crate) fn entries(board: &PcbBoard, bodies: bool, want: &dyn Fn(Uuid) -> bool) -> Entries {
    let mut items = Vec::new();
    let mut rejected = Vec::new();
    let mut areas = Vec::new();
    let mut keep = |item: ItemRef, shape: Result<Shape, GeomError>| match shape {
        Ok(shape) => match IndexedItem::new(item, shape) {
            Ok(indexed) => items.push(indexed),
            Err(error) => rejected.push(Rejected { item, error }),
        },
        Err(error) => rejected.push(Rejected { item, error }),
    };
    for footprint in &board.footprints {
        for pad in footprint.pads.iter().filter(|pad| want(pad.uuid)) {
            let item = ItemRef::Pad {
                footprint: footprint.uuid,
                pad: pad.uuid,
            };
            keep(item, pad_shape(footprint, pad));
        }
    }
    for segment in board.segments.iter().filter(|s| want(s.uuid)) {
        keep(ItemRef::Track(segment.uuid), track_shape(segment));
    }
    for via in board.vias.iter().filter(|v| want(v.uuid)) {
        keep(ItemRef::Via(via.uuid), via_shape(via));
    }
    for pad in board.free.pads.iter().filter(|p| want(p.uuid)) {
        keep(ItemRef::FreePad(pad.uuid), free_pad_shape(pad));
    }
    let mut parts = |item: ItemRef, shapes: Result<Vec<Shape>, GeomError>| {
        for shape in shapes.unwrap_or_else(|error| {
            rejected.push(Rejected { item, error });
            Vec::new()
        }) {
            match IndexedItem::new(item, shape) {
                Ok(indexed) => items.push(indexed),
                Err(error) => rejected.push(Rejected { item, error }),
            }
        }
    };
    for arc in board.free.arcs.iter().filter(|a| want(a.uuid)) {
        if bodies || arc_is_copper(arc) {
            parts(ItemRef::Arc(arc.uuid), arc_shapes(arc));
        }
    }
    // A footprint's copper drawings (#2912): copper only, never picked.
    if !bodies {
        for drawn in crate::footprint_drawn_copper(board) {
            if drawn.item.owner_footprint().is_some_and(want) {
                parts(drawn.item, Ok(vec![drawn.shape]));
            }
        }
    }
    if bodies {
        for dimension in board.free.dimensions.iter().filter(|d| want(d.uuid)) {
            parts(
                ItemRef::Dimension(dimension.uuid),
                dimension_shapes(dimension),
            );
        }
        for text in board.texts.iter().filter(|t| want(t.uuid)) {
            let shape =
                text_shape(text).and_then(|s| IndexedItem::new(ItemRef::Text(text.uuid), s));
            match shape {
                Ok(indexed) => items.push(indexed),
                Err(error) => rejected.push(Rejected {
                    item: ItemRef::Text(text.uuid),
                    error,
                }),
            }
        }
        for footprint in board.footprints.iter().filter(|f| want(f.uuid)) {
            let item = ItemRef::Footprint(footprint.uuid);
            match footprint_body(footprint).and_then(|s| IndexedItem::new(item, s)) {
                Ok(indexed) => items.push(indexed),
                Err(error) => rejected.push(Rejected { item, error }),
            }
            for text in footprint_texts(footprint) {
                let item = ItemRef::FootprintText {
                    footprint: footprint.uuid,
                    field: text.field,
                };
                match text.box_shape().and_then(|s| IndexedItem::new(item, s)) {
                    Ok(indexed) => items.push(indexed),
                    Err(error) => rejected.push(Rejected { item, error }),
                }
            }
        }
        for zone in board.zones.iter().filter(|z| want(z.uuid)) {
            add_area(zone, &mut areas, &mut items, &mut rejected);
        }
        for graphic in board.graphics.iter().filter(|g| want(g.uuid)) {
            crate::graphic_index::add_graphic(graphic, &mut areas, &mut items, &mut rejected);
        }
        for room in board.rooms.iter().filter(|r| want(r.uuid)) {
            add_room(room, &mut areas, &mut items, &mut rejected);
        }
    }
    Entries {
        items,
        rejected,
        areas,
    }
}

impl BoardIndex {
    /// An index over items already in nm. Item identity is the caller's
    /// to keep unique: two items with one [`ItemRef`] answer as one hit.
    pub fn from_items(items: Vec<IndexedItem>) -> Self {
        BoardIndex {
            parts: count_parts(&items),
            tree: RTree::bulk_load(items),
            rejected: Vec::new(),
            areas: Vec::new(),
            owned_keepouts: Vec::new(),
        }
    }

    /// This index without the items `drop` names, its areas kept for the
    /// rest (the selection index on a view that hides layers, #2223).
    pub fn without(self, drop: impl Fn(ItemRef) -> bool) -> Self {
        let items: Vec<IndexedItem> = self
            .tree
            .iter()
            .filter(|i| !drop(i.item))
            .cloned()
            .collect();
        BoardIndex {
            parts: count_parts(&items),
            tree: RTree::bulk_load(items),
            rejected: self.rejected,
            areas: self.areas.into_iter().filter(|a| !drop(a.item)).collect(),
            owned_keepouts: (self.owned_keepouts.into_iter())
                .filter(|k| !drop(k.item))
                .collect(),
        }
    }

    pub fn len(&self) -> usize {
        self.tree.size()
    }

    pub fn is_empty(&self) -> bool {
        self.tree.size() == 0
    }

    pub fn rejected(&self) -> &[Rejected] {
        &self.rejected
    }

    pub fn items(&self) -> impl Iterator<Item = &IndexedItem> {
        self.tree.iter()
    }

    /// Every item whose copper lies within `tolerance` of `p`, sorted by
    /// [`ItemRef`] so the result is the same however the tree was built.
    ///
    /// `tolerance` is capped at [`MAX_ABS_NM`] and `p` at four times that,
    /// beyond which nothing on the board can be reached, so no input
    /// overflows.
    pub fn hit_point(&self, p: PointNm, tolerance: i64) -> Vec<ItemRef> {
        sorted(self.items_at(p, tolerance).into_iter().map(|e| e.item))
    }

    /// [`hit_point`](Self::hit_point) without the parts' own keepouts
    /// (#4357): a part is hit by its body only, as a dimension attaching to
    /// what lies under a point reads it.
    pub fn hit_point_bodies(&self, p: PointNm, tolerance: i64) -> Vec<ItemRef> {
        sorted(
            self.items_at_bodies(p, tolerance)
                .into_iter()
                .map(|e| e.item),
        )
    }

    /// [`hit_point_bodies`](Self::hit_point_bodies) for a model point and
    /// tolerance in mm.
    pub fn hit_point_bodies_mm(
        &self,
        p: Point,
        tolerance_mm: f64,
    ) -> Result<Vec<ItemRef>, GeomError> {
        let p = PointNm::from_mm(p, "hit point")?;
        Ok(self.hit_point_bodies(p, mm_to_nm(tolerance_mm, "hit tolerance")?))
    }

    /// The indexed items [`hit_point`](Self::hit_point) finds, with their
    /// copper, in no fixed order.
    pub fn items_at(&self, p: PointNm, tolerance: i64) -> Vec<&IndexedItem> {
        self.items_with(p, tolerance, true)
    }

    /// [`items_at`](Self::items_at) without the parts' own keepouts (#4357).
    pub fn items_at_bodies(&self, p: PointNm, tolerance: i64) -> Vec<&IndexedItem> {
        self.items_with(p, tolerance, false)
    }

    fn items_with(&self, p: PointNm, tolerance: i64, keepouts: bool) -> Vec<&IndexedItem> {
        let tolerance = tolerance.min(MAX_ABS_NM);
        let far = 4 * MAX_ABS_NM;
        let p = PointNm::new(p.x.clamp(-far, far), p.y.clamp(-far, far));
        let query = envelope_of(&RectNm::point(p).inflate(tolerance));
        let mut hits: Vec<&IndexedItem> = self
            .tree
            .locate_in_envelope_intersecting(&query)
            .filter(|entry| entry.shape.contains(p, tolerance))
            .collect();
        // Inside an area, off its edges and out of its holes: one of its
        // edges answers for it.
        for area in &self.areas {
            if !area.inside
                || hits.iter().any(|h| h.item == area.item)
                || !area.bounds.contains_point(p)
                || !area.holds(p)
            {
                continue;
            }
            let mut edges = self
                .tree
                .locate_in_envelope_intersecting(&envelope_of(&area.bounds));
            if let Some(edge) = edges.find(|e| e.item == area.item) {
                hits.push(edge);
            }
        }
        // Inside a part's own keepout: the part (#4357), unless its body is
        // already under the point.
        let owned = if keepouts {
            self.owned_keepouts.as_slice()
        } else {
            &[]
        };
        for keepout in owned {
            if !hits.iter().any(|h| h.item == keepout.item) && keepout.shape.contains(p, tolerance)
            {
                hits.push(keepout);
            }
        }
        hits
    }

    /// Whether `entry` is one of a part's own keepouts (#4357), not its
    /// body: the pick order ranks it as a drawn area.
    pub fn is_owned_keepout(&self, entry: &IndexedItem) -> bool {
        (self.owned_keepouts.iter()).any(|keepout| std::ptr::eq(keepout, entry))
    }

    /// [`hit_point`](Self::hit_point) for a model point and tolerance in mm.
    pub fn hit_point_mm(&self, p: Point, tolerance_mm: f64) -> Result<Vec<ItemRef>, GeomError> {
        let p = PointNm::from_mm(p, "hit point")?;
        Ok(self.hit_point(p, mm_to_nm(tolerance_mm, "hit tolerance")?))
    }

    /// The items whose bounding box meets `rect`, in no fixed order: the
    /// broad phase of a pair search, before any shape test.
    pub fn bounds_meeting(&self, rect: &RectNm) -> impl Iterator<Item = &IndexedItem> {
        self.tree
            .locate_in_envelope_intersecting(&envelope_of(rect))
    }

    /// Every item `rect` selects under `mode`, sorted by [`ItemRef`]. A
    /// footprint text is never among them.
    pub fn hit_rect(&self, rect: &RectNm, mode: RectSelect) -> Vec<ItemRef> {
        // Corners are capped at four times MAX_ABS_NM, like `hit_point`'s
        // point: nothing on the board lies beyond, and no input overflows.
        let far = 4 * MAX_ABS_NM;
        let clamp = |p: PointNm| PointNm::new(p.x.clamp(-far, far), p.y.clamp(-far, far));
        let rect = &RectNm::new(clamp(rect.min), clamp(rect.max));
        let candidates = self
            .tree
            .locate_in_envelope_intersecting(&envelope_of(rect));
        let hits = candidates
            .filter(|entry| match mode {
                // A convex outline is inside an axis-aligned rectangle
                // exactly when its bounding box is.
                RectSelect::Inside => rect.contains_rect(&entry.shape.aabb()),
                RectSelect::Touching => entry.shape.touches_rect(rect),
            })
            .map(|entry| entry.item);
        self.with_areas(hits, mode, rect.min)
    }

    /// The items a convex polygon `poly` selects: those wholly inside it, or
    /// those sharing a point with it (a marquee on a turned view, #2316).
    ///
    /// A corner beyond four times [`MAX_ABS_NM`] selects nothing: no drag
    /// reaches there, and clamping a turned box corner by corner, as
    /// [`Self::hit_rect`] does to its two corners, would bend it out of shape.
    pub fn hit_polygon(&self, poly: &[PointNm], mode: RectSelect) -> Vec<ItemRef> {
        let far = 4 * MAX_ABS_NM;
        if poly.iter().any(|p| p.x.abs() > far || p.y.abs() > far) {
            return Vec::new();
        }
        let Some(first) = poly.first() else {
            return Vec::new();
        };
        let bounds = poly.iter().fold(RectNm::new(*first, *first), |r, p| {
            RectNm::new(
                PointNm::new(r.min.x.min(p.x), r.min.y.min(p.y)),
                PointNm::new(r.max.x.max(p.x), r.max.y.max(p.y)),
            )
        });
        let candidates = self
            .tree
            .locate_in_envelope_intersecting(&envelope_of(&bounds));
        let hits = candidates
            .filter(|entry| match mode {
                RectSelect::Inside => entry.shape.is_inside_convex(poly),
                RectSelect::Touching => entry.shape.overlaps_polygon(poly),
            })
            .map(|entry| entry.item);
        self.with_areas(hits, mode, *first)
    }

    /// The items a box selects, from its hits on the tree: an area is inside
    /// only when every edge of it is, and touched too when the box (one of
    /// whose points is `probe`) lies inside it, clear of its edges.
    fn with_areas(
        &self,
        hits: impl Iterator<Item = ItemRef>,
        mode: RectSelect,
        probe: PointNm,
    ) -> Vec<ItemRef> {
        let mut edges: BTreeMap<ItemRef, usize> = BTreeMap::new();
        let mut items = Vec::new();
        for item in hits {
            if matches!(item, ItemRef::FootprintText { .. }) {
                // A box takes the footprint, not its texts on their own.
                continue;
            }
            if item.is_multi_part() {
                *edges.entry(item).or_default() += 1;
            } else {
                items.push(item);
            }
        }
        // An arc or dimension is inside when every part of it is.
        for (&item, &hit) in &edges {
            let Some(&all) = self.parts.get(&item) else {
                continue;
            };
            let selected = match mode {
                RectSelect::Inside => hit == all,
                RectSelect::Touching => hit > 0,
            };
            if selected {
                items.push(item);
            }
        }
        for area in &self.areas {
            let hit = edges.get(&area.item).copied().unwrap_or(0);
            let selected = match mode {
                RectSelect::Inside => hit == area.edges,
                RectSelect::Touching => hit > 0 || (area.inside && area.holds(probe)),
            };
            if selected {
                items.push(area.item);
            }
        }
        sorted(items.into_iter())
    }
}

/// Index `zone` as an area when it is a kind the board editor picks: one
/// zero-width capsule per edge of its outline and of each usable hole, and
/// the region they bound. A zone whose identity another
/// area already has, or whose outline cannot convert, is listed as refused.
fn add_area(
    zone: &Zone,
    areas: &mut Vec<Area>,
    items: &mut Vec<IndexedItem>,
    rejected: &mut Vec<Rejected>,
) {
    let Some(kind) = PickKind::of_zone(zone).filter(|k| k.is_pickable()) else {
        return;
    };
    if zone.outline.len() < 3 {
        return;
    }
    let item = ItemRef::Zone {
        zone: zone.uuid,
        kind,
    };
    if areas
        .iter()
        .any(|a: &Area| matches!(a.item, ItemRef::Zone { zone: id, .. } if id == zone.uuid))
    {
        rejected.push(Rejected {
            item,
            error: GeomError::DuplicateItem,
        });
        return;
    }
    let ring: Result<Vec<PointNm>, GeomError> = zone
        .outline
        .iter()
        .map(|p| PointNm::from_mm(*p, "zone.outline"))
        .collect();
    let edges = ring.and_then(|ring| {
        // The holes the fill and both render paths cut out (#899).
        let holes = zone_area(zone).map(|area| area.holes).unwrap_or_default();
        let region = Polygon::new(ring, holes);
        let edges = std::iter::once(&region.outer)
            .chain(&region.holes)
            .flat_map(|ring| {
                (0..ring.len()).map(|i| {
                    let shape = Shape::Capsule {
                        a: ring[i],
                        b: ring[(i + 1) % ring.len()],
                        radius: 0,
                    };
                    IndexedItem::new(item, shape)
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok((region, edges))
    });
    match edges {
        Ok((region, edges)) => {
            let Some(bounds) = region.bounds() else {
                return;
            };
            let count = edges.len();
            items.extend(edges);
            // #4266: inside a crossing outline is all it encloses.
            let copper = crate::region::changed_area(&region);
            areas.push(Area {
                item,
                region,
                bounds,
                edges: count,
                inside: true,
                copper,
            });
        }
        Err(error) => rejected.push(Rejected { item, error }),
    }
}

/// Index `room` (#2457): one zero-width capsule per edge of its outline and
/// the box of its name, and the region the edges bound. A room whose uuid
/// another room already has, or whose outline cannot convert, is listed as
/// refused.
fn add_room(
    room: &Room,
    areas: &mut Vec<Area>,
    items: &mut Vec<IndexedItem>,
    rejected: &mut Vec<Rejected>,
) {
    let item = ItemRef::Room(room.uuid);
    if areas.iter().any(|a| a.item == item) {
        rejected.push(Rejected {
            item,
            error: GeomError::DuplicateItem,
        });
        return;
    }
    let corners = room.outline.corners();
    if corners.len() < 3 {
        return;
    }
    let entries = corners
        .iter()
        .map(|p| PointNm::from_mm(*p, "room.outline"))
        .collect::<Result<Vec<_>, _>>()
        .and_then(|ring| {
            let mut entries = (0..ring.len())
                .map(|i| {
                    let shape = Shape::Capsule {
                        a: ring[i],
                        b: ring[(i + 1) % ring.len()],
                        radius: 0,
                    };
                    IndexedItem::new(item, shape)
                })
                .collect::<Result<Vec<_>, _>>()?;
            if let Some((lo, hi)) = room_label_box(room) {
                let lo = PointNm::from_mm(lo, "room.label")?;
                let hi = PointNm::from_mm(hi, "room.label")?;
                let label = Shape::Rect {
                    center: PointNm::new(lo.x / 2 + hi.x / 2, lo.y / 2 + hi.y / 2),
                    half_w: (hi.x - lo.x) / 2,
                    half_h: (hi.y - lo.y) / 2,
                    rotation_deg: 0.0,
                };
                entries.push(IndexedItem::new(item, label)?);
            }
            Ok((Polygon::new(ring, Vec::new()), entries))
        });
    match entries {
        Ok((region, entries)) => {
            let Some(bounds) = region.bounds() else {
                return;
            };
            let count = entries.len();
            items.extend(entries);
            areas.push(Area {
                item,
                region,
                bounds,
                edges: count,
                inside: true,
                copper: None,
            });
        }
        Err(error) => rejected.push(Rejected { item, error }),
    }
}

/// How many entries each multi-part item other than a drawn area has.
fn count_parts(items: &[IndexedItem]) -> BTreeMap<ItemRef, usize> {
    let mut parts = BTreeMap::new();
    for indexed in items {
        if indexed.item.is_multi_part()
            && !matches!(
                indexed.item,
                ItemRef::Zone { .. } | ItemRef::Graphic { .. } | ItemRef::Room(_)
            )
        {
            *parts.entry(indexed.item).or_default() += 1;
        }
    }
    parts
}

fn sorted(items: impl Iterator<Item = ItemRef>) -> Vec<ItemRef> {
    let mut items: Vec<ItemRef> = items.collect();
    items.sort_unstable();
    items.dedup();
    items
}

pub(crate) fn envelope_of(rect: &RectNm) -> AABB<[i128; 2]> {
    AABB::from_corners(
        [i128::from(rect.min.x), i128::from(rect.min.y)],
        [i128::from(rect.max.x), i128::from(rect.max.y)],
    )
}

/// The item of `board` whose uuid is `id`: a footprint, pad, track, via or
/// selectable drawn area. `None` when nothing has it, or for a pour.
pub fn item_by_uuid(board: &PcbBoard, id: Uuid) -> Option<ItemRef> {
    let footprint = board.footprints.iter().find_map(|fp| {
        if fp.uuid == id {
            return Some(ItemRef::Footprint(id));
        }
        fp.pads.iter().find(|p| p.uuid == id).map(|_| ItemRef::Pad {
            footprint: fp.uuid,
            pad: id,
        })
    });
    footprint
        .or_else(|| {
            board
                .segments
                .iter()
                .any(|s| s.uuid == id)
                .then_some(ItemRef::Track(id))
        })
        .or_else(|| {
            board
                .vias
                .iter()
                .any(|v| v.uuid == id)
                .then_some(ItemRef::Via(id))
        })
        .or_else(|| {
            let zone = board.zones.iter().find(|z| z.uuid == id)?;
            Some(ItemRef::Zone {
                zone: id,
                kind: PickKind::of_zone(zone)?,
            })
        })
}

/// A track's copper; a negative width counts as its magnitude. A round
/// track is a capsule, a Square or Flat one its rectangle (#2575).
pub fn track_shape(segment: &Segment) -> Result<Shape, GeomError> {
    let (a, b, radius) = track_line(segment)?;
    Ok(match segment.attributes.end_cap {
        EndCap::Round => Shape::Capsule { a, b, radius },
        EndCap::Square => square_ended(a, b, radius, radius),
        EndCap::Flat => square_ended(a, b, radius, 0),
    })
}

/// A track's centre line and half width in nm, whatever its cap; a negative
/// width counts as its magnitude.
pub fn track_line(segment: &Segment) -> Result<(PointNm, PointNm, i64), GeomError> {
    Ok((
        PointNm::from_mm(segment.start, "track.start")?,
        PointNm::from_mm(segment.end, "track.end")?,
        (mm_to_nm(segment.width, "track.width")? / 2).abs(),
    ))
}

/// A via's copper; a negative diameter counts as its magnitude.
pub fn via_shape(via: &Via) -> Result<Shape, GeomError> {
    Ok(Shape::Disc {
        center: PointNm::from_mm(via.position, "via.position")?,
        radius: (mm_to_nm(via.diameter, "via.diameter")? / 2).abs(),
    })
}

#[cfg(test)]
#[path = "index_tests.rs"]
mod tests;
