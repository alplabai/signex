//! Footprints on their way to a new place (#2240): a drag in progress, an
//! armed Edit ▸ Move waiting for its clicks, a paste on the cursor (#2361),
//! or a library part on the cursor (#2364). Pure state; the board is
//! untouched until a click or drop commits one batch.

use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use pcb_geom::{ArcEnds, BoardTextField, TrackEnds};
use signex_engine::pcb::footprint_text_edit::{FootprintTextEdit, footprint_text_command};
use signex_engine::pcb::part_place::PartToPlace;
use signex_engine::pcb::placement::grid_for;
use signex_engine::pcb::snap::{
    GuideHit, ShownLayers, SnapQuery, axis_snap_in, guide_snap, object_snap_point_in,
};
use signex_engine::pcb::{BoardClipboard, BoardCommand};
use signex_types::corner::CornerRule;
use signex_types::object_id::IdSource;
use signex_types::pcb::{PcbBoard, Point, Segment};
use signex_types::pcb_arc::TrackArc;
use signex_types::pcb_options::{GridUse, GuideKind};
use uuid::Uuid;

use super::{PcbSnapOptions, SnapView};

/// What a paste on the cursor places, and the shapes its preview draws
/// with the copy's origin at (0, 0).
#[derive(Debug, PartialEq)]
pub struct PasteLoad {
    pub copy: BoardClipboard,
    pub ghost: Vec<pcb_geom::Shape>,
}

/// How the carry started, which decides what a click does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarryKind {
    /// A press on a selected footprint, moved past the drag threshold.
    Drag,
    /// Edit ▸ Move: the first click is the reference point (and, with
    /// nothing selected, picks the footprint), the second the drop.
    Move,
    /// Paste: the copy follows the pointer, on the grid, until a click
    /// places it.
    Paste,
    /// A library part on the cursor: each click places a copy, until Esc or
    /// a right-click.
    Place,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PcbCarry {
    pub kind: CarryKind,
    /// The board the carry belongs to; another tab drops it.
    pub path: PathBuf,
    /// The undocked window it started in (`None`: the main window). Another
    /// window showing the same board does not see it.
    pub window: Option<iced::window::Id>,
    /// Empty while a Move waits to pick a footprint.
    pub footprints: BTreeSet<Uuid>,
    /// The reference point, board mm; `None` until a Move's first click.
    pub anchor: Option<Point>,
    /// The snapped offset the preview shows. For a paste, where the copy's
    /// origin lands.
    pub delta: Point,
    /// What a paste places; `None` for a drag, Move or Place.
    pub paste: Option<Arc<PasteLoad>>,
    /// The part a Place carries; its origin is at `anchor` once the pointer
    /// has been over the board.
    pub part: Option<Box<PartToPlace>>,
    /// A footprint's designator or comment a drag moves on its own (#2368);
    /// `footprints` is then empty.
    pub text: Option<(Uuid, BoardTextField)>,
    /// The vias a drag moves; `footprints` is then empty.
    pub vias: BTreeSet<Uuid>,
    /// The other items a drag moves (#2870): tracks, free arcs and pads,
    /// areas, strings, dimensions, drawings; `footprints` and `vias` are
    /// then empty.
    pub items: BTreeSet<Uuid>,
    /// The rooms a drag moves with the parts in them (#2870).
    pub rooms: BTreeSet<Uuid>,
    /// Tracks or copper arcs end on the carried `vias`, read when the drag
    /// starts.
    pub via_tracks: bool,
    /// Ctrl has been down during this drag: the footprints or vias move
    /// alone and their tracks stay. One-way until the carry ends, so
    /// releasing Ctrl never reattaches them (Caner, 2026-11-21).
    pub leaves_tracks: bool,
    /// The corner a track following the carry by one end bends at
    /// (`pcb_geom::stretch_rule`), read off the router's rule when the carry
    /// starts (#2513). The Command Log keeps it with a board drop.
    pub stretch_corner: CornerRule,
}

impl PcbCarry {
    /// A Place of `part` on the board at `path` in `window`.
    pub fn place(path: PathBuf, window: Option<iced::window::Id>, part: PartToPlace) -> Self {
        Self {
            part: Some(Box::new(part)),
            ..Self::new(CarryKind::Place, path, window, BTreeSet::new())
        }
    }

    pub fn new(
        kind: CarryKind,
        path: PathBuf,
        window: Option<iced::window::Id>,
        footprints: BTreeSet<Uuid>,
    ) -> Self {
        Self {
            kind,
            path,
            window,
            footprints,
            anchor: None,
            delta: Point::new(0.0, 0.0),
            paste: None,
            part: None,
            text: None,
            vias: BTreeSet::new(),
            items: BTreeSet::new(),
            rooms: BTreeSet::new(),
            via_tracks: false,
            leaves_tracks: false,
            stretch_corner: pcb_geom::stretch_rule(CornerRule::default()),
        }
    }

    /// The footprints, vias and other items the carry takes.
    pub fn carried(&self) -> BTreeSet<Uuid> {
        (self.footprints.iter())
            .chain(&self.vias)
            .chain(&self.items)
            .copied()
            .collect()
    }

    /// Whether this carry moves objects already on the board, which then
    /// move themselves in their real look. A paste or a part on the cursor
    /// does not exist yet and keeps its ghost.
    pub fn previews_on_board(&self) -> bool {
        !self.footprints.is_empty()
            || !self.vias.is_empty()
            || !self.items.is_empty()
            || self.text.is_some()
    }

    /// The ids of what moves with this carry on `board`: the footprints or
    /// vias and the tracks and arcs following them. Their selection marks do
    /// not stay behind.
    pub fn moving_ids(&self, board: &PcbBoard) -> BTreeSet<Uuid> {
        let mut ids = self.carried();
        ids.extend(self.following(board).iter().map(|ends| ends.track));
        ids.extend(self.following_arcs(board).iter().map(|ends| ends.arc));
        ids
    }

    /// The track ends on what is carried (pads, vias and the ends of carried
    /// tracks), which move with it; none with Ctrl held.
    /// A track carried whole (#2870) is not one that follows by an end.
    pub fn following(&self, board: &PcbBoard) -> Vec<TrackEnds> {
        if self.leaves_tracks {
            return Vec::new();
        }
        let mut found = Vec::new();
        if !self.footprints.is_empty() {
            found.push(pcb_geom::tracks_on_pads(board, &self.footprints));
        }
        if !self.vias.is_empty() {
            found.push(pcb_geom::tracks_on_vias(board, &self.vias));
        }
        if !self.items.is_empty() {
            // A dragged track stretches the tracks joined to its ends (#2513).
            let carried = self.carried();
            found.push(pcb_geom::tracks_on_tracks(board, &self.items, &carried));
        }
        let mut ends = merged_ends(found);
        ends.retain(|e| !self.items.contains(&e.track));
        ends
    }

    /// The copper arc ends on the carried vias and pads (#2725), which move
    /// with them; none with Ctrl held, nor for an arc carried whole.
    pub fn following_arcs(&self, board: &PcbBoard) -> Vec<ArcEnds> {
        if self.leaves_tracks {
            return Vec::new();
        }
        let mut ends = pcb_geom::arcs_on_moved(board, &self.footprints, &self.vias);
        ends.retain(|e| !self.items.contains(&e.arc));
        ends
    }

    /// Whether the carry holds more than one of footprints, vias and other
    /// objects: a drag of a mixed selection (#2870).
    pub fn is_mixed(&self) -> bool {
        let kinds = [
            !self.footprints.is_empty(),
            !self.vias.is_empty(),
            !self.items.is_empty() || !self.rooms.is_empty(),
        ];
        kinds.into_iter().filter(|held| *held).count() > 1
    }

    /// What a carry's snap leaves out: the carried footprints or vias and
    /// the tracks and arcs following them. With Ctrl they stay put, so they
    /// still count.
    pub fn snap_skip(&self, board: &PcbBoard) -> BTreeSet<Uuid> {
        let mut skip = self.carried();
        skip.extend(self.following(board).iter().map(|ends| ends.track));
        skip.extend(self.following_arcs(board).iter().map(|ends| ends.arc));
        skip
    }

    /// A Move, a paste or a part on the cursor waits for clicks: nothing is
    /// grabbed and every press is a click (#2240, #2364, #2396).
    pub fn waits_for_clicks(&self) -> bool {
        self.kind != CarryKind::Drag
    }

    /// A paste of `load` on the cursor, its origin at `at`.
    pub fn paste(
        path: PathBuf,
        window: Option<iced::window::Id>,
        load: PasteLoad,
        at: Point,
    ) -> Self {
        Self {
            anchor: Some(Point::new(0.0, 0.0)),
            delta: at,
            paste: Some(Arc::new(load)),
            ..Self::new(CarryKind::Paste, path, window, BTreeSet::new())
        }
    }

    /// Whether the carry belongs to the board at `path` shown in `window`.
    pub fn is_for(&self, path: Option<&std::path::Path>, window: Option<iced::window::Id>) -> bool {
        path == Some(self.path.as_path()) && window == self.window
    }
}

#[cfg(test)]
thread_local! {
    /// Test probe: how many lookups this thread's track-end merges made.
    pub(crate) static MERGE_LOOKUPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Test probe: how many preview segments this thread's stretches visited.
    pub(crate) static SEGMENTS_VISITED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The track ends of `lists` merged by track, in the order first found. A
/// track from a moved pad to a moved via follows by both ends, so it moves
/// whole by the offset. One map lookup per end, not a search of the merged
/// list (#3744).
fn merged_ends(lists: Vec<Vec<TrackEnds>>) -> Vec<TrackEnds> {
    let mut ends: Vec<TrackEnds> = Vec::new();
    let mut at: HashMap<Uuid, usize> = HashMap::new();
    for e in lists.into_iter().flatten() {
        #[cfg(test)]
        MERGE_LOOKUPS.with(|n| n.set(n.get() + 1));
        match at.entry(e.track) {
            Entry::Occupied(slot) => {
                let old = &mut ends[*slot.get()];
                old.start |= e.start;
                old.end |= e.end;
            }
            Entry::Vacant(slot) => {
                slot.insert(ends.len());
                ends.push(e);
            }
        }
    }
    ends
}

/// The offset that takes the carried footprints from `from` towards `to`.
/// An object point within the snap distance of `to` takes `from` exactly
/// onto it (#2353). Otherwise, with grid snapping on, the origin of the
/// footprint nearest `from` lands on the components grid
/// (`placement::grid_for`); then a guide in reach fixes the axes it runs
/// across, and axis snapping lines the free axes up with object points
/// (#2374). An object or guide pulls the carried pad centre or origin
/// nearest the press, so it lands exactly on the point. `skip` is what the
/// snap leaves out ([`PcbCarry::snap_skip`]).
pub fn carry_delta(
    board: &PcbBoard,
    footprints: &BTreeSet<Uuid>,
    skip: &BTreeSet<Uuid>,
    from: Point,
    to: Point,
    view: SnapView,
) -> Point {
    let on_grid = grid_delta(board, footprints, from, to, view.options);
    let anchor = grabbed_point(board, footprints, from).unwrap_or(from);
    let target = Point::new(anchor.x + to.x - from.x, anchor.y + to.y - from.y);
    snapped_delta(board, skip, anchor, target, on_grid, view)
}

/// The origin or pad centre of the carried `footprints` nearest the press.
fn grabbed_point(board: &PcbBoard, footprints: &BTreeSet<Uuid>, from: Point) -> Option<Point> {
    let distance = |p: &Point| (p.x - from.x).powi(2) + (p.y - from.y).powi(2);
    board
        .footprints
        .iter()
        .filter(|fp| footprints.contains(&fp.uuid))
        .flat_map(|fp| {
            let pads = fp
                .pads
                .iter()
                .filter_map(|pad| pcb_geom::pad_world_center(fp, pad).ok())
                .map(pcb_geom::PointNm::to_mm);
            std::iter::once(fp.position).chain(pads)
        })
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
}

/// The offset that takes the carried `vias` from `from` towards `to`, snapped
/// as [`carry_delta`] snaps but for the centre of the via nearest `from`, so
/// it lands exactly on the snap point wherever the via was pressed. A via is
/// not a component: it takes the Non-Components grid.
pub fn via_carry_delta(
    board: &PcbBoard,
    vias: &BTreeSet<Uuid>,
    skip: &BTreeSet<Uuid>,
    from: Point,
    to: Point,
    view: SnapView,
) -> Point {
    let raw = Point::new(to.x - from.x, to.y - from.y);
    let distance = |p: Point| (p.x - from.x).powi(2) + (p.y - from.y).powi(2);
    let Some(centre) = board
        .vias
        .iter()
        .filter(|via| vias.contains(&via.uuid))
        .map(|via| via.position)
        .min_by(|a, b| distance(*a).total_cmp(&distance(*b)))
    else {
        return raw;
    };
    let on_grid = if view.options.to_grids {
        grid_for(board, GridUse::NonComponents).snap_delta(centre, raw)
    } else {
        raw
    };
    let target = Point::new(centre.x + raw.x, centre.y + raw.y);
    snapped_delta(board, skip, centre, target, on_grid, view)
}

/// The offset that takes carried objects (#2870) from `from` towards `to`,
/// snapped as [`via_carry_delta`] snaps but for the one of their `points`
/// (`carry_items::item_points`, a room's corners) nearest `from`, on the
/// Non-Components grid.
pub fn item_carry_delta(
    board: &PcbBoard,
    points: &[Point],
    skip: &BTreeSet<Uuid>,
    from: Point,
    to: Point,
    view: SnapView,
) -> Point {
    let raw = Point::new(to.x - from.x, to.y - from.y);
    let distance = |p: &Point| (p.x - from.x).powi(2) + (p.y - from.y).powi(2);
    let Some(anchor) = (points.iter().copied()).min_by(|a, b| distance(a).total_cmp(&distance(b)))
    else {
        return raw;
    };
    let on_grid = if view.options.to_grids {
        grid_for(board, GridUse::NonComponents).snap_delta(anchor, raw)
    } else {
        raw
    };
    let target = Point::new(anchor.x + raw.x, anchor.y + raw.y);
    snapped_delta(board, skip, anchor, target, on_grid, view)
}

/// `on_grid` refined by the object, guide and axis snaps at `to`, leaving
/// the carried `skip` items out of them. The reach is the Snap Distance,
/// whatever the grid (#2879). With the status bar's Snap off, nothing pulls.
fn snapped_delta(
    board: &PcbBoard,
    skip: &BTreeSet<Uuid>,
    from: Point,
    to: Point,
    on_grid: Point,
    view: SnapView,
) -> Point {
    if !view.snap_on {
        return Point::new(to.x - from.x, to.y - from.y);
    }
    let snap = view.options;
    let radius_mm = snap.catch_radius_mm(view.px_per_mm);
    let no_objects = BTreeSet::new();
    let objects = if view.objects_on {
        &snap.objects
    } else {
        &no_objects
    };
    let shown = ShownLayers {
        copper: view.shown_copper,
        hidden: &view.hidden,
        through_hidden: view.through_hidden,
        hidden_kinds: &view.hidden_kinds,
    };
    let query = snap.snap_layers(view.active).map(|layers| SnapQuery {
        objects,
        layers,
        skip,
        radius_mm,
        shown,
        net: view.net,
    });
    if let Some(query) = &query
        && let Some(target) = object_snap_point_in(board, view.placed, to, query)
    {
        return Point::new(target.x - from.x, target.y - from.y);
    }
    let mut delta = on_grid;
    let (mut free_x, mut free_y) = (true, true);
    if snap.to_guides
        && let Some(hit) = guide_snap(&board.options.guides, to, radius_mm)
    {
        let onto = |p: Point| Point::new(p.x - from.x, p.y - from.y);
        match hit {
            GuideHit::Line {
                kind: GuideKind::Vertical,
                point,
            } => {
                delta.x = point.x - from.x;
                free_x = false;
            }
            GuideHit::Line {
                kind: GuideKind::Horizontal,
                point,
            } => {
                delta.y = point.y - from.y;
                free_y = false;
            }
            GuideHit::Line { point, .. } | GuideHit::Crossing(point) => return onto(point),
        }
    }
    if snap.to_axes
        && let Some(query) = &query
    {
        let (x, y) = axis_snap_in(board, view.placed, to, query, snap.axis_range_mm);
        if let Some(x) = x.filter(|_| free_x) {
            delta.x = x - from.x;
        }
        if let Some(y) = y.filter(|_| free_y) {
            delta.y = y - from.y;
        }
    }
    delta
}

/// The carry's offset on the components grid, or as dragged with grid
/// snapping off.
fn grid_delta(
    board: &PcbBoard,
    footprints: &BTreeSet<Uuid>,
    from: Point,
    to: Point,
    snap: &PcbSnapOptions,
) -> Point {
    let raw = Point::new(to.x - from.x, to.y - from.y);
    if !snap.to_grids {
        return raw;
    }
    let distance = |p: Point| (p.x - from.x).powi(2) + (p.y - from.y).powi(2);
    let anchor = board
        .footprints
        .iter()
        .filter(|fp| footprints.contains(&fp.uuid))
        .map(|fp| fp.position)
        .min_by(|a, b| distance(*a).total_cmp(&distance(*b)));
    match anchor {
        Some(anchor) => grid_for(board, GridUse::Components).snap_delta(anchor, raw),
        None => raw,
    }
}

/// Where a placement tool's point at `to` lands (#2373). Tool points are
/// not components: the Non-Components grid (#2374).
pub fn snap_point(board: &PcbBoard, to: Point, view: SnapView) -> Point {
    snap_point_on(board, to, GridUse::NonComponents, view)
}

/// Where a point at `to` lands by every Snap Option, on the grid for `what`:
/// an object point in reach, else the grid (when on) refined by guides and
/// axes, else `to`. A paste and a part on the cursor land the same way,
/// with a view [`SnapView::without_objects`].
pub fn snap_point_on(board: &PcbBoard, to: Point, what: GridUse, view: SnapView) -> Point {
    let zero = Point::new(0.0, 0.0);
    let on_grid = if view.options.to_grids {
        grid_for(board, what).snap_delta(zero, to)
    } else {
        to
    };
    snapped_delta(board, &BTreeSet::new(), zero, to, on_grid, view)
}

/// `board` without the `carried` footprints and vias and the `following`
/// tracks, the ones with an end on them: what a drag preview leaves in place.
pub fn board_without(
    board: &PcbBoard,
    carried: &BTreeSet<Uuid>,
    following: &[TrackEnds],
) -> PcbBoard {
    let following: BTreeSet<Uuid> = following.iter().map(|ends| ends.track).collect();
    let mut rest = PcbBoard {
        footprints: Vec::new(),
        segments: Vec::new(),
        vias: Vec::new(),
        ..board.clone()
    };
    rest.footprints = board
        .footprints
        .iter()
        .filter(|fp| !carried.contains(&fp.uuid))
        .cloned()
        .collect();
    rest.vias = board
        .vias
        .iter()
        .filter(|via| !carried.contains(&via.uuid))
        .cloned()
        .collect();
    rest.segments = board
        .segments
        .iter()
        .filter(|segment| !following.contains(&segment.uuid) && !carried.contains(&segment.uuid))
        .cloned()
        .collect();
    // The other objects a drag carries (#2870) leave their place too.
    rest.zones.retain(|z| !carried.contains(&z.uuid));
    rest.texts.retain(|t| !carried.contains(&t.uuid));
    rest.graphics.retain(|g| !carried.contains(&g.uuid));
    rest.free.arcs.retain(|a| !carried.contains(&a.uuid));
    rest.free.pads.retain(|p| !carried.contains(&p.uuid));
    rest.free.dimensions.retain(|d| !carried.contains(&d.uuid));
    rest
}

/// `board` without the footprint text `text`: what a drag of it leaves in
/// place.
pub fn board_without_text(board: &PcbBoard, text: (Uuid, BoardTextField)) -> PcbBoard {
    let mut rest = board.clone();
    let (id, field) = text;
    if let Some(footprint) = rest.footprints.iter_mut().find(|fp| fp.uuid == id)
        && let Some(index) = pcb_geom::property_index(footprint, field)
    {
        footprint.properties[index].hidden = true;
    }
    rest
}

/// Only the footprint text `text` of `board`, moved by `delta`, as the drop's
/// command (`footprint_text_command`) moves it: what its drag preview draws.
pub fn carried_text_board(
    board: &PcbBoard,
    text: (Uuid, BoardTextField),
    delta: Point,
) -> PcbBoard {
    let (id, field) = text;
    let zero = Point::new(0.0, 0.0);
    let mut only = carried_board(board, &BTreeSet::from([id]), &[], zero);
    let moved = footprint_text_command(board, id, field, FootprintTextEdit::MoveBy(delta));
    let Some(footprint) = only.footprints.first_mut() else {
        return only;
    };
    footprint.pads.clear();
    footprint.graphics.clear();
    if let Ok(Some(BoardCommand::SetFootprintProperty {
        index, property, ..
    })) = moved
    {
        footprint.properties[index] = property;
    }
    let shown = pcb_geom::property_index(footprint, field);
    for (index, property) in footprint.properties.iter_mut().enumerate() {
        property.hidden |= Some(index) != shown;
    }
    only
}

/// The arcs of `ends` on `board` as the move by `delta` leaves them; an arc
/// no longer where `ends` found it is left out.
pub fn followed_arcs(board: &PcbBoard, ends: &[ArcEnds], delta: Point) -> Vec<TrackArc> {
    ends.iter()
        .filter_map(|ends| {
            let arc = board.free.arcs.get(ends.index)?;
            (arc.uuid == ends.arc).then(|| ends.follow(arc, delta))
        })
        .collect()
}

/// `board` with each of `arcs` put over the arc with its uuid.
pub fn with_arcs_replaced(mut board: PcbBoard, arcs: &[TrackArc]) -> PcbBoard {
    for arc in arcs {
        if let Some(slot) = board.free.arcs.iter_mut().find(|a| a.uuid == arc.uuid) {
            *slot = arc.clone();
        }
    }
    board
}

/// The track of `ends` on `board` with its ends on the moved pads shifted
/// by `delta`; `None` when `board` no longer holds that track where `ends`
/// found it (`following` is read once per carry; the board may change).
fn followed(board: &PcbBoard, ends: &TrackEnds, delta: Point) -> Option<Segment> {
    let segment = board
        .segments
        .get(ends.index)
        .filter(|segment| segment.uuid == ends.track)?;
    Some(ends.follow(segment, delta))
}

/// The `following` tracks of `carry` on `board` as a move by `delta` leaves
/// them (#2513): each follows its ends and bends at the carry's corner
/// (`TrackEnds::stretch`, as `placement::stretch_commands` bends it on the
/// drop), the leg to its moved end a new track with an id from `new_id`.
/// The followed tracks, then the new legs. A track `board` no longer holds
/// where `following` found it is left out.
pub fn followed_tracks(
    board: &PcbBoard,
    carry: &PcbCarry,
    following: &[TrackEnds],
    delta: Point,
    mut new_id: impl FnMut() -> Uuid,
) -> (Vec<Segment>, Vec<Segment>) {
    let (mut tracks, mut legs) = (Vec::new(), Vec::new());
    for ends in following {
        let Some(segment) = (board.segments.get(ends.index)).filter(|s| s.uuid == ends.track)
        else {
            continue;
        };
        let (kept, leg) = ends.stretch(segment, delta, carry.stretch_corner, new_id());
        tracks.push(kept);
        legs.extend(leg);
    }
    (tracks, legs)
}

/// `preview`, a board drawn or read as the drop of `carry` leaves it, with
/// the `following` tracks bent at their corner as the drop bends them
/// ([`followed_tracks`]); the new legs take fresh ids.
pub fn with_stretched_tracks(
    mut preview: PcbBoard,
    board: &PcbBoard,
    carry: &PcbCarry,
    following: &[TrackEnds],
    ids: &mut impl IdSource,
) -> PcbBoard {
    if following.is_empty() {
        return preview;
    }
    let (tracks, legs) = followed_tracks(board, carry, following, carry.delta, || ids.next_id());
    // `preview` may hold only the followed tracks (`carried_board`), so
    // `ends.index` does not locate them there: one pass finds them all.
    let slots = segment_slots(&preview.segments);
    for track in tracks {
        if let Some(&at) = slots.get(&track.uuid) {
            preview.segments[at] = track;
        }
    }
    preview.segments.extend(legs);
    preview
}

/// Where each of `segments` sits, by uuid; the first of a repeated uuid.
fn segment_slots(segments: &[Segment]) -> HashMap<Uuid, usize> {
    let mut slots = HashMap::with_capacity(segments.len());
    for (at, segment) in segments.iter().enumerate() {
        #[cfg(test)]
        SEGMENTS_VISITED.with(|n| n.set(n.get() + 1));
        slots.entry(segment.uuid).or_insert(at);
    }
    slots
}

/// `board` as a move of the `carried` footprints and vias by `delta` leaves
/// it: they and the `following` track ends on them moved (#2379), as the
/// drop's commands (`placement::move_commands`, `move_vias`) move them. The
/// drag preview's ratsnest is read off it.
pub fn board_after_move(
    board: &PcbBoard,
    carried: &BTreeSet<Uuid>,
    following: &[TrackEnds],
    delta: Point,
) -> PcbBoard {
    let mut moved = board.clone();
    for fp in moved
        .footprints
        .iter_mut()
        .filter(|fp| carried.contains(&fp.uuid))
    {
        fp.position = Point::new(fp.position.x + delta.x, fp.position.y + delta.y);
    }
    for via in moved
        .vias
        .iter_mut()
        .filter(|via| carried.contains(&via.uuid))
    {
        via.position = Point::new(via.position.x + delta.x, via.position.y + delta.y);
    }
    for ends in following {
        if let Some(segment) = followed(board, ends, delta) {
            moved.segments[ends.index] = segment;
        }
    }
    super::carry_items::move_carried_items(board, carried, delta, &mut moved);
    moved
}

/// Only the `carried` footprints and vias of `board`, moved by `delta`, on
/// its layers, with the `following` tracks on them (#2379): what a drag
/// preview draws where they are going. No other copper of the board's own.
pub fn carried_board(
    board: &PcbBoard,
    carried: &BTreeSet<Uuid>,
    following: &[TrackEnds],
    delta: Point,
) -> PcbBoard {
    let moved = board
        .footprints
        .iter()
        .filter(|fp| carried.contains(&fp.uuid))
        .map(|fp| {
            let mut fp = fp.clone();
            fp.position = Point::new(fp.position.x + delta.x, fp.position.y + delta.y);
            fp
        })
        .collect();
    let vias = board
        .vias
        .iter()
        .filter(|via| carried.contains(&via.uuid))
        .map(|via| {
            let mut via = via.clone();
            via.position = Point::new(via.position.x + delta.x, via.position.y + delta.y);
            via
        })
        .collect();
    let segments = following
        .iter()
        .filter_map(|ends| followed(board, ends, delta))
        .collect();
    let mut preview = PcbBoard {
        uuid: board.uuid,
        version: board.version,
        generator: String::new(),
        thickness: board.thickness,
        outline: Vec::new(),
        layers: board.layers.clone(),
        setup: board.setup.clone(),
        nets: board.nets.clone(),
        footprints: moved,
        segments,
        vias,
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
    // A dragged track, area, string, dimension or drawing (#2870).
    super::carry_items::add_carried_items(board, carried, delta, &mut preview);
    preview
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::pcb_layer::{CopperLayer, PcbLayer};

    /// Zoomed in far enough that the Distance setting decides the reach.
    fn view(options: &PcbSnapOptions) -> SnapView<'_> {
        SnapView::new(options, PcbLayer::Copper(CopperLayer::Top), 1000.0)
    }

    /// Caner, 2026-11-24 (#2879): Snap Distance is a length, 1 mm by
    /// default, never under 8 px; it replaces the multiple of the grid
    /// (2026-11-21), so this test now pins the length.
    #[test]
    fn the_catch_radius_is_the_larger_of_the_distance_and_the_screen_reach() {
        let snap = PcbSnapOptions::default();
        assert_eq!(snap.distance_mm, 1.0);
        // 1 mm is 48 px at 48 px/mm: the distance wins.
        assert!((snap.catch_radius_mm(48.0) - 1.0).abs() < 1e-12);
        // Zoomed out, 8 px is more of the board.
        assert!((snap.catch_radius_mm(2.0) - 4.0).abs() < 1e-12);
        let fine = PcbSnapOptions {
            distance_mm: 0.05,
            ..PcbSnapOptions::default()
        };
        // 0.05 mm is 2.4 px at 48 px/mm: the 8 px floor wins.
        assert!((fine.catch_radius_mm(48.0) - 8.0 / 48.0).abs() < 1e-12);
    }

    #[test]
    fn the_nearest_origin_lands_on_the_grid() {
        let board: PcbBoard = serde_json::from_value(serde_json::json!({
            "uuid": Uuid::nil(),
            "setup": {"grid_size": 0.5},
            "footprints": [
                {"uuid": Uuid::from_u128(1), "position": {"x": 1.1, "y": 1.0}},
                {"uuid": Uuid::from_u128(2), "position": {"x": 9.0, "y": 9.0}}
            ]
        }))
        .unwrap();
        let both: BTreeSet<Uuid> = [Uuid::from_u128(1), Uuid::from_u128(2)].into();
        let delta = carry_delta(
            &board,
            &both,
            &both,
            Point::new(1.0, 1.0),
            Point::new(2.0, 1.3),
            view(&PcbSnapOptions::default()),
        );
        // U1 at 1.1 + 1.0 = 2.1 snaps to 2.0; y 1.0 + 0.3 snaps to 1.5.
        assert!(
            (delta.x - 0.9).abs() < 1e-9 && (delta.y - 0.5).abs() < 1e-9,
            "{delta:?}"
        );
    }

    /// U1 at (1, 1) on a 0.5 mm board grid, with a vertical guide at x = 5
    /// and one extra 0.2 mm components grid from (0.1, 0.1).
    fn guided_board() -> PcbBoard {
        serde_json::from_value(serde_json::json!({
            "uuid": Uuid::nil(),
            "setup": {"grid_size": 0.5},
            "footprints": [{"uuid": Uuid::from_u128(1), "position": {"x": 1.0, "y": 1.0}}],
            "options": {
                "guides": [{"uuid": Uuid::from_u128(7), "kind": "vertical",
                            "at": {"x": 5.0, "y": 0.0}, "enabled": true,
                            "color": {"r": 0, "g": 0, "b": 0, "a": 255}}],
                "grids": [{"uuid": Uuid::from_u128(8), "name": "Fine", "step_mm": 0.2,
                           "origin": {"x": 0.1, "y": 0.1},
                           "color": {"r": 0, "g": 0, "b": 0, "a": 255},
                           "components": true, "non_components": false}]
            }
        }))
        .unwrap()
    }

    fn carry(snap: &PcbSnapOptions, to: Point) -> Point {
        carry_delta(
            &guided_board(),
            &[Uuid::from_u128(1)].into(),
            &[Uuid::from_u128(1)].into(),
            Point::new(1.0, 1.0),
            to,
            view(snap),
        )
    }

    #[test]
    fn a_guide_fixes_x_and_the_components_grid_rounds_y() {
        let delta = carry(&PcbSnapOptions::default(), Point::new(5.1, 2.33));
        // x onto the guide; y: 1.0 + 1.33 on the 0.2 grid from 0.1 is 2.3.
        assert!(
            (delta.x - 4.0).abs() < 1e-9 && (delta.y - 1.3).abs() < 1e-9,
            "{delta:?}"
        );
        let off = PcbSnapOptions {
            to_guides: false,
            ..PcbSnapOptions::default()
        };
        let delta = carry(&off, Point::new(5.1, 2.33));
        assert!((delta.x - 4.1).abs() < 1e-9, "{delta:?}");
    }

    fn ends(track: u128, index: usize, start: bool, end: bool) -> TrackEnds {
        let track = Uuid::from_u128(track);
        TrackEnds {
            track,
            index,
            start,
            end,
        }
    }

    /// Ends found from the pads and again from the vias merge by track with
    /// one lookup each, not a search of every end merged before (#3744).
    #[test]
    fn track_ends_merge_with_one_lookup_each() {
        let on_pads: Vec<TrackEnds> = (0..2000)
            .map(|n| ends(n, n as usize, true, false))
            .collect();
        let on_vias = vec![ends(1999, 1999, false, true), ends(5000, 5000, true, false)];
        let before = MERGE_LOOKUPS.with(std::cell::Cell::get);
        let merged = merged_ends(vec![on_pads, on_vias]);
        let lookups = MERGE_LOOKUPS.with(std::cell::Cell::get) - before;

        assert_eq!(lookups, 2002, "one lookup per end found");
        assert_eq!(merged.len(), 2001);
        assert_eq!(merged[0], ends(0, 0, true, false));
        // A track from a moved pad to a moved via follows by both ends.
        assert_eq!(merged[1999], ends(1999, 1999, true, true));
        assert_eq!(merged[2000], ends(5000, 5000, true, false));
    }

    fn track(n: u128) -> Segment {
        Segment {
            uuid: Uuid::from_u128(n),
            start: Point::new(0.0, n as f64),
            end: Point::new(5.0, n as f64),
            width: 0.25,
            layer: "TopCopper".to_owned(),
            net: 1,
            locked: false,
            attributes: Default::default(),
            unknown_columns: Default::default(),
        }
    }

    /// The followed tracks are put in the preview in one pass over it, on a
    /// whole board and on a preview of the followed tracks only (#3744).
    #[test]
    fn stretched_tracks_are_put_in_the_preview_in_one_pass() {
        let mut board: PcbBoard = serde_json::from_value(serde_json::json!({"uuid": Uuid::nil()}))
            .expect("an empty board");
        board.segments = (0..200).map(track).collect();
        let following: Vec<TrackEnds> = (150..200)
            .map(|n| ends(n, n as usize, true, true))
            .collect();
        let mut carry = PcbCarry::new(
            CarryKind::Drag,
            PathBuf::from("a.snxpcb"),
            None,
            BTreeSet::new(),
        );
        carry.delta = Point::new(1.0, 0.0);
        let mut ids = signex_types::object_id::SequentialIds::default();

        let before = SEGMENTS_VISITED.with(std::cell::Cell::get);
        let whole = with_stretched_tracks(board.clone(), &board, &carry, &following, &mut ids);
        assert_eq!(SEGMENTS_VISITED.with(std::cell::Cell::get) - before, 200);
        assert_eq!(whole.segments.len(), 200);
        assert_eq!(whole.segments[149].start.x, 0.0);
        assert_eq!(whole.segments[150].start.x, 1.0);
        assert_eq!(whole.segments[199].end.x, 6.0);

        let only = PcbBoard {
            segments: board.segments[150..].to_vec(),
            ..board.clone()
        };
        let before = SEGMENTS_VISITED.with(std::cell::Cell::get);
        let only = with_stretched_tracks(only, &board, &carry, &following, &mut ids);
        assert_eq!(SEGMENTS_VISITED.with(std::cell::Cell::get) - before, 50);
        assert!(
            only.segments.iter().all(|s| s.start.x == 1.0),
            "every followed track moved"
        );
    }
}
