//! Gloss while routing (#3498, Phase B item 2): a route's own tracks, and
//! the other nets' tracks it pushed, made shorter by cutting their free
//! corners (`pcb_geom::gloss_with`) with an effort each: Off, Weak (only
//! cuts that keep the corner rules) or Strong (any angle).
//!
//! The draft a route is drawn and extended with is never glossed. A
//! glossed draft is a value derived from it, made only by
//! [`checked_gloss`], which checks it in full against the board as it is
//! and gives `None` when it cannot be landed, so the unglossed draft lands
//! as before; the unchecked `gloss_draft` stays private to it. Rules and limits: `docs/PCB_TOOLS.md`, "Gloss
//! while routing"; the decisions, `docs/DECISIONS.md` (2026-12-04, #3498).

use std::collections::{BTreeMap, BTreeSet};

use pcb_geom::{
    EdgeGaps, GlossDirections, GlossRules, Glossed, PointNm, StrictGloss, gloss_with,
    islands_match_keeping_edges, layer_mask, net_routed_length_mm, track_length_mm,
};
use signex_types::corner::CornerMode;
use signex_types::net_class::NetClass;
use signex_types::pcb::{PcbBoard, Point, Segment};
use uuid::Uuid;

use super::{ClearanceRule, RouteDraft, diff_pair_of, draft_fits};

/// How hard gloss smooths a set of tracks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GlossEffort {
    #[default]
    Off,
    /// Only cuts that keep the corner rules, no turn sharper than 90°.
    Weak,
    /// Any angle, whatever the corner rule.
    Strong,
}

impl GlossEffort {
    pub const ALL: [Self; 3] = [Self::Off, Self::Weak, Self::Strong];

    /// The effort's name in `prefs.json` and for an agent or the CLI.
    pub const fn token(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Weak => "weak",
            Self::Strong => "strong",
        }
    }

    /// The effort named `token` ([`Self::token`]), any case.
    pub fn from_token(token: &str) -> Option<Self> {
        let token = token.trim();
        Self::ALL
            .into_iter()
            .find(|e| e.token().eq_ignore_ascii_case(token))
    }
}

/// The efforts of one route: its own tracks and the tracks it pushed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RouteGloss {
    pub route: GlossEffort,
    pub pushed: GlossEffort,
}

impl RouteGloss {
    pub fn is_off(self) -> bool {
        self.route == GlossEffort::Off && self.pushed == GlossEffort::Off
    }
}

/// What a route's gloss is asked to keep.
pub struct GlossAsk<'a> {
    pub efforts: RouteGloss,
    /// The corner rule when the route started.
    pub frozen: CornerMode,
    /// The corner rule each route track was laid with, by uuid.
    pub laid: &'a BTreeMap<Uuid, CornerMode>,
    /// Points no corner may be cut at: the route's start and current end,
    /// the pads it joins (its vias, pads and free pads are pinned anyway).
    pub pinned: Vec<Point>,
    /// The gap two nets keep (`DrcRules::net_pair_clearance`).
    pub net_gap: &'a dyn Fn(u32, u32) -> i64,
    /// The board-edge clearance a glossed track of a net on a layer
    /// ([`pcb_geom::layer_bit`] mask) keeps, in nm, as the design rule check
    /// measures it (`DrcRules::edge_clearance`); touching the edge is
    /// refused at 0 too.
    pub edge: &'a dyn Fn(u32, u32) -> i64,
    /// The widest edge clearance any rule sets: for a track whose layer
    /// cannot be read.
    pub widest_edge: i64,
    /// The board's net classes: what makes a net one of a differential
    /// pair ([`diff_pair_of`]) for [`gloss_limits`].
    pub classes: &'a [NetClass],
    /// More pushed nets never glossed, besides those [`gloss_limits`]
    /// leaves alone.
    pub excluded: &'a BTreeSet<u32>,
}

/// Why a route asked to gloss was not glossed at all (#3547), as a route
/// answer names it (`gloss_skipped`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GlossSkip {
    /// The route is of one net of a differential pair (Decision 4).
    Pair,
}

/// Why `draft`, asked to gloss with `efforts`, is not glossed at all;
/// `None` when no effort is asked or the gloss may run.
pub fn gloss_skip(
    board: &PcbBoard,
    draft: &RouteDraft,
    efforts: RouteGloss,
    classes: &[NetClass],
) -> Option<GlossSkip> {
    let route_net = draft.tracks.first().map_or(0, |t| t.net);
    (!efforts.is_off() && diff_pair_of(board, classes, route_net).is_some())
        .then_some(GlossSkip::Pair)
}

/// The efforts `draft` is glossed with and the pushed nets left alone,
/// whoever asks (#3547): a route of one net of a differential pair is not
/// glossed at all, its pushed tracks neither (Decision 4, [`gloss_skip`]);
/// a pushed track of a pair's net or of a length group's member never is
/// (Decision 9); nor one of `ask.excluded`.
pub fn gloss_limits(
    board: &PcbBoard,
    draft: &RouteDraft,
    ask: &GlossAsk,
) -> (RouteGloss, BTreeSet<u32>) {
    let in_pair = |net: u32| diff_pair_of(board, ask.classes, net).is_some();
    let efforts = match gloss_skip(board, draft, ask.efforts, ask.classes) {
        Some(_) => RouteGloss::default(),
        None => ask.efforts,
    };
    let grouped: BTreeSet<&str> = (board.options.length_groups.iter())
        .flat_map(|group| group.members.iter().map(String::as_str))
        .collect();
    let in_group = |net: u32| {
        (board.nets.iter())
            .find(|n| n.number == net)
            .is_some_and(|n| grouped.contains(n.name.as_str()))
    };
    let mut excluded: BTreeSet<u32> = (draft.shoved.iter())
        .map(|t| t.net)
        .filter(|&net| in_pair(net) || in_group(net))
        .collect();
    excluded.extend(ask.excluded.iter().copied());
    (efforts, excluded)
}

/// `draft` glossed on `board` as `ask` asks, within [`gloss_limits`],
/// unchecked beyond what gloss itself keeps (clearance by net pair,
/// keepouts, the board edge, no lost or new contact of a net). `None` when
/// nothing is glossed: every effort off, a leg laid through obstacles, or
/// no corner to cut. Private: every caller lands through [`checked_gloss`].
fn gloss_draft(board: &PcbBoard, draft: &RouteDraft, ask: &GlossAsk) -> Option<RouteDraft> {
    let (efforts, excluded) = gloss_limits(board, draft, ask);
    if draft.through_obstacles || efforts.is_off() || draft.tracks.is_empty() {
        return None;
    }
    let mut working = draft.applied_to(board);
    let mut out = draft.clone();
    let pinned = pinned_points(draft, ask);
    let gap = |a: u32, b: u32| (ask.net_gap)(a, b);
    if efforts.route != GlossEffort::Off {
        let selected: BTreeSet<Uuid> = draft.tracks.iter().map(|t| t.uuid).collect();
        let rules = gloss_rules(efforts.route, ask, ask.laid, &pinned, &draft.tracks);
        let glossed = gloss_with(&working, &selected, gap, &rules);
        apply(&mut out.tracks, &glossed);
        apply(&mut working.segments, &glossed);
    }
    if efforts.pushed != GlossEffort::Off {
        let selected: BTreeSet<Uuid> = (draft.shoved.iter())
            .filter(|t| !t.locked && !excluded.contains(&t.net))
            .map(|t| t.uuid)
            .collect();
        let laid = pushed_rules(draft);
        let rules = gloss_rules(efforts.pushed, ask, &laid, &pinned, &draft.shoved);
        let glossed = gloss_with(&working, &selected, gap, &rules);
        apply(&mut out.shoved, &glossed);
        out.glossed_away.extend(glossed.removed.iter().copied());
    }
    (out != *draft).then_some(out)
}

/// `draft` glossed on `board` as `ask` asks, within [`gloss_limits`], and
/// checked in full against `board` as it is now, `None` on any doubt so
/// the unglossed draft lands:
/// - the glossed draft fits under the router's rules ([`draft_fits`]);
/// - every item of the route's nets, the pushed nets and the nets of the
///   pours near the moved tracks keeps its island, both ways, each board's
///   pours filled again (`pcb_geom::islands_match_keeping_edges`);
/// - no pushed net, nor any pushed chain of it, ends shorter than before
///   the route (a tuned net keeps its length).
pub fn checked_gloss(
    board: &PcbBoard,
    draft: &RouteDraft,
    ask: &GlossAsk,
    clearance: &ClearanceRule,
    reach: i64,
) -> Option<RouteDraft> {
    checked_gloss_keeping_edges(board, draft, ask, clearance, reach, &EdgeGaps::none())
}

/// [`checked_gloss`] whose island check fills each pour keeping the board
/// outline clearance `gaps` gives it (#4382), as the board shows it.
pub fn checked_gloss_keeping_edges(
    board: &PcbBoard,
    draft: &RouteDraft,
    ask: &GlossAsk,
    clearance: &ClearanceRule,
    reach: i64,
    gaps: &EdgeGaps,
) -> Option<RouteDraft> {
    let glossed = gloss_draft(board, draft, ask)?;
    let kept = |id: &Uuid| {
        glossed
            .shoved
            .iter()
            .chain(&glossed.tracks)
            .any(|t| t.uuid == *id)
    };
    debug_assert!(
        !glossed.glossed_away.iter().any(kept),
        "a merged track is neither landed nor replaced"
    );
    draft_fits(board, &glossed, clearance, reach).ok()?;
    let before = draft.applied_to(board);
    let after = glossed.applied_to(board);
    let nets = touched_nets(board, draft, &glossed);
    if !islands_match_keeping_edges(&before, &after, &nets, gaps) {
        return None;
    }
    keeps_pushed_lengths(board, draft, &glossed, &after).then_some(glossed)
}

/// The rules of one gloss of `tracks`: Weak's directions, the pins, and
/// strict with each track's own edge clearance (its net and layer).
fn gloss_rules(
    effort: GlossEffort,
    ask: &GlossAsk,
    laid: &BTreeMap<Uuid, CornerMode>,
    pinned: &[PointNm],
    tracks: &[Segment],
) -> GlossRules {
    let directions = (effort == GlossEffort::Weak).then(|| GlossDirections {
        frozen: ask.frozen,
        per_track: laid.clone(),
    });
    let edge = (tracks.iter())
        .map(|t| (t.net, layer_mask(std::iter::once(t.layer.as_str()))))
        .filter(|&(_, layers)| layers != 0)
        .map(|(net, layers)| ((net, layers), (ask.edge)(net, layers)))
        .collect();
    GlossRules {
        directions,
        pinned: pinned.to_vec(),
        strict: Some(StrictGloss {
            edge,
            widest_edge: ask.widest_edge,
        }),
    }
}

/// The route's start and current end, its vias and the asked pins, in nm.
fn pinned_points(draft: &RouteDraft, ask: &GlossAsk) -> Vec<PointNm> {
    let ends = draft
        .tracks
        .first()
        .map(|t| t.start)
        .into_iter()
        .chain(draft.tracks.last().map(|t| t.end));
    ends.chain(draft.vias.iter().map(|v| v.position))
        .chain(ask.pinned.iter().copied())
        .filter_map(|p| PointNm::from_mm(p, "gloss pin").ok())
        .collect()
}

/// `tracks` with `glossed`'s new geometry and without its merged tracks.
fn apply(tracks: &mut Vec<Segment>, glossed: &Glossed) {
    tracks.retain(|t| !glossed.removed.contains(&t.uuid));
    for new in &glossed.replaced {
        if let Some(held) = tracks.iter_mut().find(|t| t.uuid == new.uuid) {
            *held = new.clone();
        }
    }
}

/// The nets whose islands a gloss can change: the route's, the pushed
/// tracks', and those of the pours whose outline comes near a moved track
/// (old or new place): within its box grown by half its width, the widest
/// pour clearance and a millimetre more.
fn touched_nets(board: &PcbBoard, draft: &RouteDraft, glossed: &RouteDraft) -> BTreeSet<u32> {
    let mut nets: BTreeSet<u32> = (draft.tracks.iter().chain(&draft.shoved))
        .map(|t| t.net)
        .collect();
    let moved: Vec<&Segment> = (draft.tracks.iter().chain(&draft.shoved))
        .chain(glossed.tracks.iter().chain(&glossed.shoved))
        .collect();
    let reach = 1.0 + board.zones.iter().map(|z| z.clearance).fold(0.0, f64::max);
    let reaches = |zone: &[Point]| {
        let Some((lo, hi)) = box_of(zone) else {
            return false;
        };
        moved.iter().any(|t| {
            let Some((a, b)) = box_of(&[t.start, t.end]) else {
                return false;
            };
            let grow = reach + t.width.abs() / 2.0;
            lo.x <= b.x + grow && hi.x >= a.x - grow && lo.y <= b.y + grow && hi.y >= a.y - grow
        })
    };
    for zone in board.zones.iter().filter(|z| z.is_pour() && z.net != 0) {
        if reaches(&zone.outline) {
            nets.insert(zone.net);
        }
    }
    nets.remove(&0);
    nets
}

/// The box round `points`: its lowest and highest corner.
fn box_of(points: &[Point]) -> Option<(Point, Point)> {
    let first = *points.first()?;
    Some(points.iter().fold((first, first), |(lo, hi), p| {
        (
            Point::new(lo.x.min(p.x), lo.y.min(p.y)),
            Point::new(hi.x.max(p.x), hi.y.max(p.y)),
        )
    }))
}

/// Whether every pushed net the gloss changed, and every chain of its
/// pushed tracks, is at least as long as before the route (#3498 C): shove
/// only lengthens a net, so this keeps any tuning. A length that cannot be
/// read fails.
fn keeps_pushed_lengths(
    board: &PcbBoard,
    draft: &RouteDraft,
    glossed: &RouteDraft,
    after: &PcbBoard,
) -> bool {
    let changed: BTreeSet<u32> = (draft.shoved.iter())
        .filter(|t| !glossed.shoved.contains(t))
        .map(|t| t.net)
        .collect();
    for &net in &changed {
        let (Some(was), Some(now)) = (
            net_routed_length_mm(board, net),
            net_routed_length_mm(after, net),
        ) else {
            return false;
        };
        if now < was - LENGTH_SLACK_MM {
            return false;
        }
    }
    for chain in pushed_chains(draft, &changed) {
        let was: Option<f64> = (draft.shoved_from.iter())
            .filter(|t| chain.contains(&t.uuid))
            .map(track_length_mm)
            .sum();
        let now: Option<f64> = (glossed.shoved.iter())
            .filter(|t| chain.contains(&t.uuid))
            .map(track_length_mm)
            .sum();
        match (was, now) {
            (Some(was), Some(now)) if now >= was - LENGTH_SLACK_MM => {}
            _ => return false,
        }
    }
    true
}

/// How much shorter, in mm, a length may read and still be the same: the
/// rounding of a track's ends to nm.
const LENGTH_SLACK_MM: f64 = 1e-6;

/// The corner rule Weak holds each pushed track to (#3547): the loosest
/// direction any track of its chain ran in before the push (an axis: 90°;
/// a diagonal, exactly in nm: 45°; else any angle). A pushed track with no
/// place before the push, or one that cannot be read, keeps 90°.
fn pushed_rules(draft: &RouteDraft) -> BTreeMap<Uuid, CornerMode> {
    let nets: BTreeSet<u32> = draft.shoved_from.iter().map(|t| t.net).collect();
    let mut rules: BTreeMap<Uuid, CornerMode> = (draft.shoved.iter())
        .map(|t| (t.uuid, CornerMode::Ortho90))
        .collect();
    for chain in pushed_chains(draft, &nets) {
        let rule = (draft.shoved_from.iter())
            .filter(|t| chain.contains(&t.uuid))
            .map(laid_direction)
            .max_by_key(|&mode| looseness(mode))
            .unwrap_or(CornerMode::Ortho90);
        for uuid in chain {
            rules.insert(uuid, rule);
        }
    }
    rules
}

/// The corner rule `track` runs under, by its direction exactly in nm; 90°
/// when its ends cannot be read.
fn laid_direction(track: &Segment) -> CornerMode {
    let ends = (
        PointNm::from_mm(track.start, "pushed track"),
        PointNm::from_mm(track.end, "pushed track"),
    );
    let (Ok(a), Ok(b)) = ends else {
        return CornerMode::Ortho90;
    };
    let (dx, dy) = ((b.x - a.x).abs(), (b.y - a.y).abs());
    if dx == 0 || dy == 0 {
        CornerMode::Ortho90
    } else if dx == dy {
        CornerMode::Angle45End
    } else {
        CornerMode::FreeAngle
    }
}

/// How loose a corner rule is: 90° tightest, then 45°, then any angle.
fn looseness(mode: CornerMode) -> u8 {
    match mode {
        CornerMode::Ortho90 => 0,
        CornerMode::Angle45Start | CornerMode::Angle45End => 1,
        CornerMode::FreeAngle => 2,
    }
}

/// The chains of pushed tracks of `nets`, as they were before the route:
/// tracks of one net and layer joined end to end.
fn pushed_chains(draft: &RouteDraft, nets: &BTreeSet<u32>) -> Vec<BTreeSet<Uuid>> {
    let tracks: Vec<&Segment> = (draft.shoved_from.iter())
        .filter(|t| nets.contains(&t.net))
        .collect();
    let mut chain_of: Vec<usize> = (0..tracks.len()).collect();
    fn root(chain_of: &mut [usize], mut i: usize) -> usize {
        while chain_of[i] != i {
            i = chain_of[i];
        }
        i
    }
    for i in 0..tracks.len() {
        for j in i + 1..tracks.len() {
            let (a, b) = (tracks[i], tracks[j]);
            let ends = [a.start, a.end];
            let meet = a.net == b.net
                && a.layer == b.layer
                && (ends.contains(&b.start) || ends.contains(&b.end));
            if meet {
                let (ri, rj) = (root(&mut chain_of, i), root(&mut chain_of, j));
                chain_of[rj] = ri;
            }
        }
    }
    let mut chains: BTreeMap<usize, BTreeSet<Uuid>> = BTreeMap::new();
    for (i, track) in tracks.iter().enumerate() {
        let r = root(&mut chain_of, i);
        chains.entry(r).or_default().insert(track.uuid);
    }
    chains.into_values().collect()
}
