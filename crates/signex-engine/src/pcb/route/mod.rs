//! Interactive routing (#2389): each click routes a leg from the run's end
//! to the point on the active copper layer, walking around other nets'
//! copper at the rule clearance or pushing their tracks aside
//! ([`RouteMode`]). Legs gather in a [`RouteDraft`] that reaches the board
//! as ONE undo step when the route ends ([`RouteDraft::commands`]), after
//! [`draft_fits`] checked it against the board as it is then. The
//! geometry is `pcb_geom::route`; this module turns it into board items.
//! Differential pairs and buses route side by side (`bus`, `pair`).

mod bus;
mod cover;
mod ends;
pub mod gloss;
mod loops;
mod pair;
mod pair_tracks;
mod stop;
mod tune;

use pcb_geom::route::{
    ClearanceRule, NewCopper, NewKind, Pushed, RouteWorld, Walk, rule_legs, shove, walkaround,
};
use pcb_geom::{ItemRef, PointNm, layer_bit, mm_to_nm, via_layers, via_shape};
use signex_types::corner::CornerRule;
use signex_types::format::pcb_layer_token;
use signex_types::pcb::{PcbBoard, Point, Segment, Via};
use signex_types::pcb_layer::PcbLayer;
use uuid::Uuid;

use super::command::BoardCommand;
use super::draw::TrackStyle;
use super::items::{BoardItem, BoardItemId};

pub use bus::{
    BusMember, BusStyle, bus_draft, bus_leg_candidates, bus_start, bus_tracks, nearest_net_point,
    route_bus_leg,
};
pub use ends::{
    PadAt, PadEnd, copper_under, end_via, has_netted_copper, join_pads, lands_on_pad_of, pad_end,
    pads_touched, reaches_pad_of, start_on_copper, via_fits, via_pad_end,
};
pub use gloss::{
    GlossAsk, GlossEffort, GlossSkip, RouteGloss, checked_gloss, checked_gloss_keeping_edges,
    gloss_limits, gloss_skip,
};
pub use loops::{
    LoopRemoval, LoopWork, loop_removal, loop_removal_counted, loop_removal_counted_keeping_edges,
    loop_removal_keeping_edges,
};
pub use pair::{
    PairIndex, PairNets, PairTuned, diff_pair_of, pair_name, pair_width_gap, tune_pair,
};
pub use pair_tracks::{coupled_partner, shared_gap_mm, with_partners};
pub use tune::{Meander, NetsTuned, TuneRefusal, tune_length, tune_net, tune_nets};

/// Lattice points one clicked leg's search may expand.
pub const SEARCH_BUDGET: usize = 12_000;

/// Lattice points the search for the leg on the pointer may expand: the
/// preview runs while the pointer moves, so it gives up sooner.
pub const PREVIEW_BUDGET: usize = 1_500;

/// Most lattice steps across a leg: a longer leg searches a coarser
/// multiple of the grid.
const MAX_STEPS: i64 = 160;

/// How a leg treats other nets' copper in its way (#2389, #3497).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RouteMode {
    /// Lay the corner rule's legs through it; the design rule check flags
    /// what they cross (#3497).
    IgnoreObstacles,
    /// Go around it at the clearance the rules ask.
    #[default]
    Walkaround,
    /// Push other nets' tracks aside where they can move and stay legal,
    /// and go around what cannot move.
    Shove,
    /// Lay the corner rule's legs and stop short of the first conflict
    /// (#3497).
    StopAtObstacle,
}

impl RouteMode {
    /// The mode after this one, in the order of [`Self::ALL`], wrapping.
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::IgnoreObstacles => Self::Walkaround,
            Self::Walkaround => Self::Shove,
            Self::Shove => Self::StopAtObstacle,
            Self::StopAtObstacle => Self::IgnoreObstacles,
        }
    }

    /// Every mode, in [`Self::next`] order: the order Properties lists them.
    pub const ALL: [Self; 4] = [
        Self::IgnoreObstacles,
        Self::Walkaround,
        Self::Shove,
        Self::StopAtObstacle,
    ];

    /// The mode's name for an agent or the CLI (`route_options`, #2719).
    pub const fn token(self) -> &'static str {
        match self {
            Self::IgnoreObstacles => "ignore_obstacles",
            Self::Walkaround => "walkaround",
            Self::Shove => "push_and_shove",
            Self::StopAtObstacle => "stop_at_obstacle",
        }
    }

    /// The mode named `token` ([`Self::token`]), any case.
    pub fn from_token(token: &str) -> Option<Self> {
        let token = token.trim();
        Self::ALL
            .into_iter()
            .find(|m| m.token().eq_ignore_ascii_case(token))
    }
}

/// What a leg is routed by.
pub struct RouteRules<'a> {
    /// The clearance between two copper items, as the design rule check
    /// asks it.
    pub clearance: &'a ClearanceRule<'a>,
    /// The widest clearance the rules can ask of any pair, in nm: how far
    /// round new copper the check looks.
    pub reach: i64,
    pub corner: CornerRule,
    pub mode: RouteMode,
    /// The board's snap grid: the search's lattice step.
    pub grid_mm: f64,
    /// Lattice points the search may expand ([`SEARCH_BUDGET`],
    /// [`PREVIEW_BUDGET`]).
    pub budget: usize,
}

/// Why a leg was not routed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RouteRefusal {
    #[error("no way there keeps the clearance the rules ask")]
    Blocked,
    #[error("the via does not keep the clearance the rules ask")]
    ViaBlocked,
    #[error("a point or the width is not a length the board geometry can hold")]
    Unrepresentable,
    #[error("a track the route pushed or runs along was changed or removed since")]
    BoardChanged,
    #[error("a corner turns too sharply for the tracks to follow it side by side")]
    TooSharp,
}

/// One routed leg: its tracks, the via that took it to another layer, and
/// the other nets' tracks it pushed (as they will be, and as they were).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RoutedLeg {
    pub tracks: Vec<Segment>,
    pub via: Option<Via>,
    pub shoved: Vec<Segment>,
    /// The pushed tracks as the board held them before the route.
    pub shoved_from: Vec<Segment>,
    /// The board's same-net tracks the leg's tracks were trimmed against
    /// (#2492), as the board held them.
    pub covers: Vec<Segment>,
    /// Where the leg ended short of the asked point, in
    /// [`RouteMode::StopAtObstacle`]; `None` when it reached it.
    pub stopped_at: Option<Point>,
    /// The leg was laid in [`RouteMode::IgnoreObstacles`]: it may cross
    /// other nets' copper.
    pub through_obstacles: bool,
}

/// The legs of a route not yet on the board.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RouteDraft {
    pub tracks: Vec<Segment>,
    pub vias: Vec<Via>,
    /// Board tracks the route pushed, at their new place; one per track.
    pub shoved: Vec<Segment>,
    /// Those tracks as the board held them before the route first pushed
    /// them: a board that no longer holds one as it was has been edited
    /// under the route ([`draft_fits`]).
    pub shoved_from: Vec<Segment>,
    /// Board tracks the route runs along and so leaves out (#2492), as the
    /// board held them: one gone or changed leaves a gap ([`draft_fits`]).
    pub covers: Vec<Segment>,
    /// A leg was laid through other nets' copper
    /// ([`RouteMode::IgnoreObstacles`]): [`draft_fits`] does not hold the
    /// draft to the clearance, the design rule check reports it instead.
    pub through_obstacles: bool,
    /// Pushed board tracks gloss merged into a neighbour (#3498): removed
    /// when the draft lands. Only a glossed draft ([`gloss::checked_gloss`])
    /// holds any; the draft a route is drawn with never does.
    pub glossed_away: Vec<Uuid>,
}

impl RouteDraft {
    /// Give the draft's tracks and vias of no net `net`: a route of no net
    /// that lands on copper of a net takes it for every leg (#3848).
    pub fn set_net(&mut self, net: u32) {
        for track in self.tracks.iter_mut().filter(|t| t.net == 0) {
            track.net = net;
        }
        for via in self.vias.iter_mut().filter(|v| v.net == 0) {
            via.net = net;
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty() && self.vias.is_empty() && self.shoved.is_empty()
    }

    /// Add a leg; a track pushed again keeps only its latest place, and
    /// the place it had before the first push. Legs go to the unglossed
    /// draft only: a glossed copy is made from it and never grows.
    pub fn add(&mut self, leg: RoutedLeg) {
        debug_assert!(
            self.glossed_away.is_empty(),
            "legs are added to the unglossed draft only"
        );
        self.through_obstacles |= leg.through_obstacles;
        self.vias.extend(leg.via);
        self.tracks.extend(leg.tracks);
        for moved in leg.shoved {
            match self.shoved.iter_mut().find(|held| held.uuid == moved.uuid) {
                Some(held) => *held = moved,
                None => self.shoved.push(moved),
            }
        }
        for was in leg.shoved_from {
            if !self.shoved_from.iter().any(|held| held.uuid == was.uuid) {
                self.shoved_from.push(was);
            }
        }
        for cover in leg.covers {
            if !self.covers.iter().any(|held| held.uuid == cover.uuid) {
                self.covers.push(cover);
            }
        }
    }

    /// `board` as it will be once the draft lands: what the next leg is
    /// routed against, what [`draft_fits`] checks and what loop removal
    /// reads. The one builder of it: pushed tracks at their new place, the
    /// tracks gloss merged away gone, the route's tracks and vias added.
    pub fn applied_to(&self, board: &PcbBoard) -> PcbBoard {
        let mut out = board.clone();
        for moved in &self.shoved {
            if let Some(track) = out.segments.iter_mut().find(|t| t.uuid == moved.uuid) {
                *track = moved.clone();
            }
        }
        out.segments
            .retain(|t| !self.glossed_away.contains(&t.uuid));
        out.segments.extend(self.tracks.iter().cloned());
        out.vias.extend(self.vias.iter().cloned());
        out
    }

    /// The draft as one undo step: its vias and tracks added, the pushed
    /// tracks replaced, the tracks gloss merged away removed. Empty for an
    /// empty draft.
    pub fn commands(&self) -> Vec<BoardCommand> {
        self.commands_removing(&[])
    }

    /// [`Self::commands`] with `also` removed in the same step (loop
    /// removal, #3498): added, then replaced, then ONE removal of every id
    /// once.
    pub fn commands_removing(&self, also: &[BoardItemId]) -> Vec<BoardCommand> {
        let added: Vec<BoardItem> = self
            .vias
            .iter()
            .cloned()
            .map(BoardItem::Via)
            .chain(self.tracks.iter().cloned().map(BoardItem::Segment))
            .collect();
        let mut commands = Vec::new();
        if !added.is_empty() {
            commands.push(BoardCommand::AddItems { items: added });
        }
        if !self.shoved.is_empty() {
            let items = self
                .shoved
                .iter()
                .cloned()
                .map(BoardItem::Segment)
                .collect();
            commands.push(BoardCommand::ReplaceItems { items });
        }
        let mut removed: Vec<BoardItemId> = (self.glossed_away.iter())
            .map(|&uuid| BoardItemId::Segment(uuid))
            .chain(also.iter().copied())
            .collect();
        removed.sort();
        removed.dedup();
        if !removed.is_empty() {
            commands.push(BoardCommand::DeleteItems { items: removed });
        }
        commands
    }
}

/// A leg to route: from the run's end to the clicked point on `style`'s
/// layer, with `via` at `from` when the leg changes layer.
#[derive(Debug, Clone, PartialEq)]
pub struct LegRequest {
    pub from: Point,
    pub to: Point,
    pub style: TrackStyle,
    pub via: Option<Via>,
}

/// Route `leg` against `board` with `draft` applied. `ids` names each new
/// track.
pub fn route_leg(
    board: &PcbBoard,
    draft: &RouteDraft,
    leg: LegRequest,
    rules: &RouteRules,
    mut ids: impl FnMut() -> Uuid,
) -> Result<RoutedLeg, RouteRefusal> {
    let LegRequest {
        from,
        to,
        style,
        via,
    } = leg;
    // A route of no net is a net of its own in the routing world (#3848).
    let net = ends::world_net(style.net);
    let leg_ends = [(from, net), (to, net)];
    let working = ends::with_joined_ends(draft.applied_to(board), leg_ends);
    let world = RouteWorld::with_reach(&working, rules.clearance, rules.reach);
    let (a, b) = (nm(from)?, nm(to)?);
    let width =
        mm_to_nm(style.width_mm, "track width").map_err(|_| RouteRefusal::Unrepresentable)?;
    let through = rules.mode == RouteMode::IgnoreObstacles;
    let new_via = match &via {
        Some(via) => {
            let shape = via_shape(via).map_err(|_| RouteRefusal::Unrepresentable)?;
            let new = NewCopper {
                kind: NewKind::Via,
                net,
                layers: via_layers(via),
                shape,
            };
            if !through && !world.is_clear(&new) {
                return Err(RouteRefusal::ViaBlocked);
            }
            Some(new)
        }
        None => None,
    };
    let walk = Walk {
        net,
        layers: 1 << layer_bit(style.layer),
        radius: width.abs() / 2,
        rule: rules.corner,
        step: lattice_step(rules.grid_mm, a, b),
        budget: rules.budget,
    };
    let (path, pushed) = match rules.mode {
        RouteMode::IgnoreObstacles => (stop::rule_path(walk.rule, a, b), Vec::new()),
        RouteMode::StopAtObstacle => (
            stop::stop_short(&world, &walk, a, b).ok_or(RouteRefusal::Blocked)?,
            Vec::new(),
        ),
        RouteMode::Shove => match pushed_way(&world, &walk, new_via, a, b) {
            Some(found) => found,
            None => (
                walkaround(&world, a, b, &walk).ok_or(RouteRefusal::Blocked)?,
                Vec::new(),
            ),
        },
        RouteMode::Walkaround => (
            walkaround(&world, a, b, &walk).ok_or(RouteRefusal::Blocked)?,
            Vec::new(),
        ),
    };
    let stopped_at = path.last().filter(|end| **end != b).map(|end| end.to_mm());
    let layer = pcb_layer_token(PcbLayer::Copper(style.layer));
    // The leg's ends are the clicked points as given, not their nm image.
    let point = |p: PointNm| match p {
        p if p == a => from,
        p if p == b => to,
        p => p.to_mm(),
    };
    let routed: Vec<Segment> = path
        .windows(2)
        .map(|leg| Segment {
            uuid: ids(),
            start: point(leg[0]),
            end: point(leg[1]),
            width: style.width_mm,
            layer: layer.clone(),
            net: style.net,
            unknown_columns: Default::default(),
            attributes: style.attributes(),
            locked: false,
        })
        .collect();
    // Same-net copper is no obstacle to the search, so a leg can run along
    // a track of its net: lay only what that copper does not cover (#2492).
    let mut tracks: Vec<Segment> = Vec::with_capacity(routed.len());
    let mut covers: Vec<Segment> = Vec::new();
    for track in routed {
        let pieces = {
            let left = cover::uncovered(track, working.segments.iter().chain(&tracks), &mut ids);
            cover::hold_board_covers(&mut covers, board, &left.covers);
            left.pieces
        };
        tracks.extend(pieces);
    }
    let shoved: Vec<Segment> = pushed
        .into_iter()
        .filter_map(|p| moved_track(&working, p))
        .collect();
    let shoved_from = shoved
        .iter()
        .filter_map(|moved| board.segments.iter().find(|s| s.uuid == moved.uuid))
        .cloned()
        .collect();
    Ok(RoutedLeg {
        tracks,
        via,
        shoved,
        shoved_from,
        covers,
        stopped_at,
        through_obstacles: through,
    })
}

/// Whether `draft` still lands legally on `board`, which may have changed
/// since the draft was routed (an undo, an edit from another window or
/// panel): every track it pushed is on the board as it was before the
/// push, every track it runs along is on the board as it was (#2492), and
/// its tracks, vias and pushed tracks keep the clearance from other nets'
/// copper and stay out of keepouts that forbid them.
pub fn draft_fits(
    board: &PcbBoard,
    draft: &RouteDraft,
    clearance: &ClearanceRule,
    reach: i64,
) -> Result<(), RouteRefusal> {
    let on_board = |uuid| board.segments.iter().find(|s| s.uuid == uuid);
    let unchanged = draft
        .shoved_from
        .iter()
        .chain(&draft.covers)
        .all(|was| on_board(was.uuid) == Some(was));
    let present = draft
        .shoved
        .iter()
        .all(|moved| on_board(moved.uuid).is_some());
    if !unchanged || !present {
        return Err(RouteRefusal::BoardChanged);
    }
    // Laid through obstacles on purpose: the check reports the crossings.
    if draft.through_obstacles {
        return Ok(());
    }
    let track_ends = draft.tracks.iter().flat_map(|t| {
        [
            (t.start, ends::world_net(t.net)),
            (t.end, ends::world_net(t.net)),
        ]
    });
    let applied = ends::with_route_net(draft.applied_to(board), draft);
    let working = ends::with_joined_ends(applied, track_ends);
    let world = RouteWorld::with_reach(&working, clearance, reach);
    let crowded = draft
        .tracks
        .iter()
        .chain(&draft.shoved)
        .map(|s| ItemRef::Track(s.uuid))
        .chain(draft.vias.iter().map(|v| ItemRef::Via(v.uuid)))
        .any(|id| world.is_crowded(id));
    if crowded {
        Err(RouteRefusal::Blocked)
    } else {
        Ok(())
    }
}

fn nm(p: Point) -> Result<PointNm, RouteRefusal> {
    PointNm::from_mm(p, "route point").map_err(|_| RouteRefusal::Unrepresentable)
}

/// The rule's legs straight to `b` (then the flipped rule's), with the
/// tracks pushed out of their way, when pushing clears it. A pushed track
/// keeps clear of `via` too.
fn pushed_way(
    world: &RouteWorld,
    walk: &Walk,
    via: Option<NewCopper>,
    a: PointNm,
    b: PointNm,
) -> Option<(Vec<PointNm>, Vec<Pushed>)> {
    [walk.rule, walk.rule.flipped()]
        .into_iter()
        .find_map(|rule| {
            let mut path = vec![a];
            path.extend(rule_legs(rule, a, b)?);
            let legs: Vec<NewCopper> = path
                .windows(2)
                .map(|leg| NewCopper::track(leg[0], leg[1], walk.radius, walk.net, walk.layers))
                .chain(via.clone())
                .collect();
            shove(world, &legs).map(|pushed| (path, pushed))
        })
}

/// A pushed track at its new ends; an end that did not move keeps the
/// value it had.
fn moved_track(board: &PcbBoard, pushed: Pushed) -> Option<Segment> {
    let track = board.segments.iter().find(|s| s.uuid == pushed.track)?;
    let keep = |was: Point, now: PointNm| {
        if PointNm::from_mm(was, "track end").ok() == Some(now) {
            was
        } else {
            now.to_mm()
        }
    };
    Some(Segment {
        start: keep(track.start, pushed.start),
        end: keep(track.end, pushed.end),
        ..track.clone()
    })
}

/// The grid in nm, or a multiple of it so a leg spans at most
/// [`MAX_STEPS`] steps.
fn lattice_step(grid_mm: f64, a: PointNm, b: PointNm) -> i64 {
    let grid = mm_to_nm(grid_mm, "grid")
        .ok()
        .filter(|g| *g > 0)
        .unwrap_or(100_000)
        .max(10_000);
    let span = (b.x - a.x).abs().max((b.y - a.y).abs());
    grid * (span / grid / MAX_STEPS + 1)
}

#[cfg(test)]
mod bus_tests;
#[cfg(test)]
mod cover_tests;
#[cfg(test)]
mod ends_tests;
#[cfg(test)]
mod fit_tests;
#[cfg(test)]
mod gloss_tests;
#[cfg(test)]
mod loops_scale_tests;
#[cfg(test)]
mod loops_tests;
#[cfg(test)]
mod mode_tests;
#[cfg(test)]
mod pair_tests;
#[cfg(test)]
mod pair_track_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tune_tests;
