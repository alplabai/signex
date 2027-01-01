//! The PCB ratsnest the canvas shows (#2192): the lines for the active
//! board, kept until the board changes, and the nets the user hid. The
//! board's pour fills (#2216) are kept with them: the lines are computed
//! through the fills, and the canvas draws the same fills.
//!
//! The lines and fills come from `pcb-geom`; drawing them is
//! `signex-renderer`'s. They are worked out off the update loop by the
//! board job (#3971, `pcb_board_job`); [`PcbRatsnest::refresh`] is the
//! same work run inline.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use pcb_geom::{ConnectionCounts, EdgeGaps, PointNm, RatLine, RouteRats, ZoneFills};
use signex_drc::Drawn;
use signex_renderer::pcb::PcbSnapshot;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::GapInputs;
use super::pcb_board_job::{BoardJob, BoardJobs, BoardWorked, RefillBase};

/// A board and the pour fills and ratsnest made of it, for a check of that
/// board (#4139).
#[derive(Debug, Clone)]
pub(crate) struct DrawnBoard {
    board: Arc<PcbBoard>,
    fills: Arc<ZoneFills>,
    lines: Vec<RatLine>,
    /// The edge gaps the fills keep (#4299): a check takes the fills only
    /// when its rules give the same.
    gaps: Arc<EdgeGaps>,
}

impl DrawnBoard {
    /// The fills and ratsnest for the check of `board`; `None` when they are
    /// of another board, one with other glyphs too (#4383).
    pub(crate) fn of(&self, board: &PcbBoard) -> Option<Drawn<'_>> {
        let same = *self.board == *board && self.board.has_same_drawn_glyphs(board);
        same.then_some(Drawn {
            fills: &self.fills,
            lines: &self.lines,
            gaps: &self.gaps,
        })
    }
}

/// A board and the revision of it the lines were computed for.
pub(crate) type RatsnestKey = (PathBuf, u64);

/// A route being drawn, as its ratsnest split is keyed: the board and its
/// revision, the route's net and where it started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RouteRatsKey {
    pub board: RatsnestKey,
    pub net: u32,
    pub start: PointNm,
}

#[derive(Debug, Default)]
pub struct PcbRatsnest {
    pub(super) key: Option<RatsnestKey>,
    lines: Vec<RatLine>,
    /// The routed net's pads split by the route's start (Caner,
    /// 2026-11-21): the board leaves out the lines from the start's copper
    /// while the route is drawn, and the route draws one from its end.
    route: Option<(RouteRatsKey, RouteRats)>,
    /// The pour fills of the board the lines were computed for.
    pub(super) fills: Arc<ZoneFills>,
    /// The edge gaps those fills keep (#4299).
    gaps: Arc<EdgeGaps>,
    /// That board: the next refresh refills from it only the pours its
    /// changes can reach (#3957).
    pub(super) board: Option<Arc<PcbBoard>>,
    /// What was held of the same board before that, when the work runs
    /// inline: the board before an edit, whose check would fill it again
    /// (#4138).
    before: Option<DrawnBoard>,
    /// The board the fills and lines are of, at whatever revision; kept
    /// past [`Self::invalidate`], so a Repour draws the old copper until
    /// the new lands.
    held: Option<PathBuf>,
    /// Hidden net numbers per board: a net number means nothing off its board.
    hidden_nets: BTreeMap<PathBuf, BTreeSet<u32>>,
    /// The status bar's Routed and Unrouted counts (#2460) of every board
    /// the lines were computed for, with that board's revision and the edge
    /// gaps its fills kept (#4389): a board shown in its own window keeps
    /// its counts while another is in view.
    pub(super) counts: BTreeMap<PathBuf, (u64, Arc<EdgeGaps>, ConnectionCounts)>,
    /// Per board, the edge gaps it keeps now and what they were worked out
    /// from: worked out again only when its revision or rules move.
    gaps_now: BTreeMap<PathBuf, (GapInputs, Arc<EdgeGaps>)>,
    /// Per board, the pockets Messages was already told take the copper
    /// of every layer (#3206), so it is told once per pocket.
    told_pockets: BTreeMap<PathBuf, BTreeSet<Uuid>>,
    /// The board jobs in flight (#3971).
    pub(super) jobs: BoardJobs,
}

impl PcbRatsnest {
    /// [`Self::refresh_keeping_edges`] with no edge gap: for tests.
    #[cfg(test)]
    pub(crate) fn refresh(&mut self, key: Option<RatsnestKey>, board: &PcbBoard) {
        self.refresh_keeping_edges(key, board, EdgeGaps::none);
    }

    /// Recompute the pour fills and the lines unless `key` is the board they
    /// were computed for. A `None` key (a board with no revision) always
    /// recomputes. The board job's work, run inline: where the job does
    /// not run (`BoardJobs::inline`) and for a board with no revision. Each
    /// pour keeps the board-edge clearance `gaps` gives (#4299), asked only
    /// when the fills are made.
    pub(crate) fn refresh_keeping_edges(
        &mut self,
        key: Option<RatsnestKey>,
        board: &PcbBoard,
        gaps: impl FnOnce() -> EdgeGaps,
    ) {
        if key.is_some() && key == self.key {
            return;
        }
        let base = match &key {
            Some((path, _)) => self.refill_base_for(path),
            None => self.refill_base(),
        };
        let job = BoardJob::new(board.clone(), base).keeping_edges(gaps());
        self.install(key, job.run());
    }

    /// The board and fills a job refills from, the last installed, and the
    /// edge gaps the fills keep.
    pub(super) fn refill_base(&self) -> Option<RefillBase> {
        let board = self.board.as_ref()?;
        let (fills, gaps) = (Arc::clone(&self.fills), Arc::clone(&self.gaps));
        Some((Arc::clone(board), fills, gaps))
    }

    /// The edge gaps the pours of the board at `path` keep (#4299): those
    /// of the fills held when they are of that board, else none.
    pub(crate) fn edge_gaps_of(&self, path: &Path) -> EdgeGaps {
        match self.holds(path) {
            true => (*self.gaps).clone(),
            false => EdgeGaps::none(),
        }
    }

    /// The board last installed with its fills and lines, for a check of the
    /// same board (#4139); `None` once a Repour threw them away.
    pub(crate) fn drawn(&self) -> Option<DrawnBoard> {
        let (board, fills, gaps) = self.refill_base()?;
        let lines = self.lines.clone();
        Some(DrawnBoard {
            board,
            fills,
            lines,
            gaps,
        })
    }

    /// What [`Self::drawn`] gave before the last install of the same board.
    pub(crate) fn drawn_before(&self) -> Option<DrawnBoard> {
        self.before.clone()
    }

    /// Drop what is held of the board at `path` before its last install:
    /// its tab closed.
    pub(crate) fn forget_before(&mut self, path: &Path) {
        if self.holds(path) {
            self.before = None;
        }
    }

    /// Hold `worked` as the fills, lines and board of `key`, with its
    /// counts when `key` names a revision.
    pub(super) fn install(&mut self, key: Option<RatsnestKey>, worked: BoardWorked) {
        // In the window a check starts before the board job lands, so what is
        // held is the board before the edit already.
        let wanted = self.runs_inline() && (key.as_ref()).is_some_and(|(path, _)| self.holds(path));
        self.before = if wanted { self.drawn() } else { None };
        if let Some((path, revision)) = &key {
            let gaps = Arc::clone(&worked.gaps);
            self.counts
                .insert(path.clone(), (*revision, gaps, worked.counts));
        }
        self.held = key.as_ref().map(|(path, _)| path.clone());
        self.fills = worked.fills;
        self.gaps = worked.gaps;
        self.board = Some(worked.board);
        self.lines = worked.lines;
        self.key = key;
    }

    /// The fills held, if they are of the board at `path` (at any
    /// revision); never another board's.
    pub(crate) fn fills_of(&self, path: &Path) -> Option<&ZoneFills> {
        self.holds(path).then_some(&*self.fills)
    }

    /// Whether the fills and lines held are of the board at `path`.
    pub(crate) fn holds(&self, path: &Path) -> bool {
        self.held.as_deref() == Some(path)
    }

    /// The connection counts of the board at `path`, if they were computed
    /// for its `revision`; `None` before that.
    pub(crate) fn counts_for(&self, path: &Path, revision: u64) -> Option<&ConnectionCounts> {
        self.counts
            .get(path)
            .filter(|(at, ..)| *at == revision)
            .map(|(.., counts)| counts)
    }

    /// [`Self::counts_for`], only when its fills kept `gaps`, the edge gaps
    /// the board keeps now: counts of other gaps (a rule edited since) are
    /// owed again (#4389).
    pub(crate) fn counts_keeping(
        &self,
        path: &Path,
        revision: u64,
        gaps: &EdgeGaps,
    ) -> Option<&ConnectionCounts> {
        self.counts
            .get(path)
            .filter(|(at, kept, _)| *at == revision && **kept == *gaps)
            .map(|(.., counts)| counts)
    }

    /// The edge gaps the board at `path` keeps now, when they were worked
    /// out from inputs `held` accepts (that board's revision and rules).
    pub(crate) fn gaps_now(
        &self,
        path: &Path,
        held: impl FnOnce(&GapInputs) -> bool,
    ) -> Option<Arc<EdgeGaps>> {
        let (inputs, gaps) = self.gaps_now.get(path)?;
        held(inputs).then(|| Arc::clone(gaps))
    }

    /// Hold `gaps` as those the board at `path` keeps now, worked out from
    /// `inputs`. When they replace other gaps of the same revision (a rule
    /// edit), a failed job of that revision may run again (#4389): the
    /// edit may be what makes its fill succeed.
    pub(crate) fn keep_gaps_now(&mut self, path: PathBuf, inputs: GapInputs, gaps: Arc<EdgeGaps>) {
        let revision = inputs.revision;
        let was = self
            .gaps_now
            .insert(path.clone(), (inputs, Arc::clone(&gaps)));
        let moved = was.is_some_and(|(at, old)| at.revision == revision && *old != *gaps);
        if moved {
            self.jobs.forget_failure(&(path, revision));
        }
    }

    /// Forget the edge gaps held for the board at `path`: its tab closed.
    pub(crate) fn forget_gaps_now(&mut self, path: &Path) {
        self.gaps_now.remove(path);
    }

    /// Move the edge gaps held for the board at `from` to `to`: its file
    /// moved (Save As, rename), so no entry stays at the old path.
    pub(crate) fn rekey_gaps_now(&mut self, from: &Path, to: &Path) {
        if let Some(held) = self.gaps_now.remove(from) {
            self.gaps_now.insert(to.to_path_buf(), held);
        }
    }

    /// Drop what is held of `key` (that board at that revision) made with
    /// other edge gaps than `gaps`, those it keeps now: a rule edit does not
    /// move the revision (#4389). The fills stay drawn until the next job
    /// or refresh, which fills every pour again, lands; the counts are owed.
    pub(crate) fn follow_gaps(&mut self, key: &RatsnestKey, gaps: &EdgeGaps) {
        if self.key.as_ref() == Some(key) && *self.gaps != *gaps {
            self.key = None;
            self.before = None;
        }
        let (path, revision) = key;
        let stale =
            (self.counts.get(path)).is_some_and(|(at, kept, _)| at == revision && **kept != *gaps);
        if stale {
            self.counts.remove(path);
        }
    }

    pub fn lines(&self) -> &[RatLine] {
        &self.lines
    }

    /// The pockets of the fills held that the stack cannot place (#3206)
    /// and Messages has not been told of on the board the fills are of,
    /// now marked told. None for fills of a board with no revision.
    pub(crate) fn untold_pockets(&mut self) -> Vec<Uuid> {
        let Some((path, _)) = &self.key else {
            return Vec::new();
        };
        let told = self.told_pockets.entry(path.clone()).or_default();
        (self.fills.unresolved_pockets().iter())
            .filter(|id| told.insert(**id))
            .copied()
            .collect()
    }

    /// The pour fills of the board last refreshed.
    pub fn zone_fills(&self) -> &ZoneFills {
        &self.fills
    }

    /// The pour fills held, if they are those of `key` (that board at that
    /// revision); `None` before they are computed for it.
    pub(crate) fn fills_for(&self, key: &RatsnestKey) -> Option<&ZoneFills> {
        (self.key.as_ref() == Some(key)).then_some(&*self.fills)
    }

    /// Forget which board revision the lines and fills are of, so the next
    /// refresh computes them again (Repour of the board at `path`, #2216).
    /// That board's failed job is tried again; its job in flight lands
    /// unused, and the next one, started once it landed, fills whole.
    /// The fills held for another board stay, its refill base too; the
    /// Repoured board's next fill is whole all the same, never refilled
    /// from that other board.
    pub(crate) fn invalidate(&mut self, path: &Path) {
        if self.holds(path) {
            self.key = None;
            self.board = None;
            self.before = None;
        }
        self.jobs.void(path);
    }

    /// How many nets of `board` have their ratsnest hidden.
    pub(crate) fn hidden_net_count(&self, board: &Path) -> usize {
        self.hidden_nets.get(board).map_or(0, BTreeSet::len)
    }

    pub fn is_net_hidden(&self, board: &Path, net: u32) -> bool {
        self.hidden_nets
            .get(board)
            .is_some_and(|nets| nets.contains(&net))
    }

    /// Hide `net`'s lines on `board`, or show them again.
    pub(crate) fn toggle_net(&mut self, board: &Path, net: u32) {
        let nets = self.hidden_nets.entry(board.to_path_buf()).or_default();
        if !nets.remove(&net) {
            nets.insert(net);
        }
        if nets.is_empty() {
            self.hidden_nets.remove(board);
        }
    }

    /// `snapshot` of a board the cache does not hold (an undocked window's
    /// board that is not the active tab), with its ratsnest as the active
    /// tab draws it. Computes the lines through `fills` (the board's) without
    /// replacing the cache.
    pub(crate) fn apply_uncached(
        &self,
        path: &Path,
        board: &PcbBoard,
        fills: &ZoneFills,
        snapshot: PcbSnapshot,
    ) -> PcbSnapshot {
        let lines = pcb_geom::ratsnest_with_fills(board, fills);
        let none = BTreeSet::new();
        let hidden = self.hidden_nets.get(path).unwrap_or(&none);
        snapshot.with_ratsnest(&lines, hidden)
    }

    /// `snapshot` with the lines of every net of `board` that is not hidden;
    /// while a route is drawn on it, without the routed net's lines from
    /// the route's start (the route draws its own, `route_line`).
    pub(crate) fn apply(&self, board: &Path, snapshot: PcbSnapshot) -> PcbSnapshot {
        let none = BTreeSet::new();
        let hidden = self.hidden_nets.get(board).unwrap_or(&none);
        match self.route_on(board) {
            Some(route) => snapshot.with_ratsnest(&route.without_start(&self.lines), hidden),
            None => snapshot.with_ratsnest(&self.lines, hidden),
        }
    }

    /// The route split held, keyed by what it was computed for.
    pub(crate) fn route_key(&self) -> Option<&RouteRatsKey> {
        self.route.as_ref().map(|(key, _)| key)
    }

    /// Split the routed net's pads for the route `key` describes on `board`
    /// (the board that key names). Reads the fills held when they are this
    /// revision's; no split while the board job of that revision failed.
    pub(crate) fn set_route(&mut self, key: RouteRatsKey, board: &PcbBoard) {
        let fresh;
        let fills = match self.fills_for(&key.board) {
            Some(fills) => fills,
            None if self.job_failed(&key.board) => {
                self.route = None;
                return;
            }
            None => {
                let gaps = self.edge_gaps_of(&key.board.0);
                fresh = pcb_geom::zone_fills_keeping_edges(board, &gaps);
                &fresh
            }
        };
        let rats = pcb_geom::route_rats(board, fills, key.net, key.start);
        self.route = Some((key, rats));
    }

    /// Forget the route split: the route ended.
    pub(crate) fn clear_route(&mut self) {
        self.route = None;
    }

    /// The route split of `board`, while the lines held are of the revision
    /// it was computed for.
    pub(crate) fn route_on(&self, board: &Path) -> Option<&RouteRats> {
        let (key, rats) = self.route.as_ref()?;
        (key.board.0 == board && self.key.as_ref() == Some(&key.board)).then_some(rats)
    }

    /// The routed net's line from `end` on `board`, unless that net is
    /// hidden; `None` without a route split.
    pub(crate) fn route_line(&self, board: &Path, end: PointNm) -> Option<RatLine> {
        let rats = self.route_on(board)?;
        (!self.is_net_hidden(board, rats.net))
            .then(|| rats.line_from(end))
            .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcb_geom::PointNm;
    use signex_types::pcb::{Footprint, Pad, PadNet, PadShape, PadType, Point};
    use uuid::Uuid;

    fn pad(n: u128, x: f64) -> Pad {
        Pad {
            uuid: Uuid::from_u128(n),
            number: n.to_string(),
            pad_type: PadType::Smd,
            shape: PadShape::Rect,
            position: Point::new(x, 0.0),
            size: Point::new(1.0, 1.0),
            drill: None,
            layers: vec!["TopCopper".into()],
            net: Some(PadNet {
                number: 1,
                name: "N1".into(),
            }),
            roundrect_ratio: 0.0,
            trapezoid_delta: Default::default(),
            custom_outline: Vec::new(),
            rotation: 0.0,
            layer_sizes: None,
            removed_rings: Vec::new(),
            net_locked: false,
            thermal: Default::default(),
            mask: Default::default(),
            unknown: Default::default(),
            unknown_columns: Default::default(),
        }
    }

    fn board(xs: &[f64]) -> PcbBoard {
        let footprint = Footprint {
            uuid: Uuid::from_u128(100),
            reference: "U1".into(),
            value: String::new(),
            footprint_id: String::new(),
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            layer: "TopCopper".into(),
            locked: false,
            cutouts: Vec::new(),
            keepouts: Vec::new(),
            schematic_link: None,
            library_ref: None,
            component: Default::default(),
            pads: xs
                .iter()
                .enumerate()
                .map(|(i, &x)| pad(i as u128 + 1, x))
                .collect(),
            graphics: Vec::new(),
            properties: Vec::new(),
            unknown: Default::default(),
            unknown_columns: Default::default(),
        };
        PcbBoard {
            sketch: None,
            stackup: None,
            rooms: Vec::new(),
            options: Default::default(),
            uuid: Uuid::nil(),
            version: 1,
            generator: String::new(),
            thickness: 1.6,
            outline: Vec::new(),
            layers: Vec::new(),
            setup: None,
            nets: Vec::new(),
            footprints: vec![footprint],
            segments: Vec::new(),
            vias: Vec::new(),
            zones: Vec::new(),
            graphics: Vec::new(),
            texts: Vec::new(),
            free: Default::default(),
            unknown: Default::default(),
        }
    }

    fn key(revision: u64) -> Option<RatsnestKey> {
        Some((PathBuf::from("a.snxpcb"), revision))
    }

    #[test]
    fn the_fills_and_lines_held_are_for_a_check_of_their_own_board_only() {
        let mut state = PcbRatsnest::default();
        assert!(state.drawn().is_none(), "nothing worked out yet");
        let (held, other) = (board(&[0.0, 5.0]), board(&[0.0, 6.0]));
        state.refresh(Some((PathBuf::from("a"), 1)), &held);
        let drawn = state.drawn().expect("the board last worked out");
        assert_eq!(drawn.of(&held).expect("its own board").lines, state.lines());
        assert!(drawn.of(&other).is_none());

        state.invalidate(Path::new("a"));
        assert!(state.drawn().is_none(), "a Repour threw them away");
    }

    #[test]
    fn the_board_before_an_edit_is_held_until_a_repour_or_another_board() {
        let (first, edited) = (board(&[0.0, 5.0]), board(&[0.0, 6.0]));
        let mut in_window = PcbRatsnest::default();
        in_window.refresh(key(1), &first);
        in_window.refresh(key(2), &edited);
        assert!(in_window.drawn_before().is_none(), "no use for it there");

        let opened_and_edited = || {
            let mut state = PcbRatsnest::default();
            state.run_inline();
            state.refresh(key(1), &first);
            assert!(state.drawn_before().is_none(), "nothing before it");
            state.refresh(key(2), &edited);
            state
        };
        let mut state = opened_and_edited();
        let before = state.drawn_before().expect("the board before the edit");
        assert_eq!(before.of(&first).expect("that board").lines.len(), 1);
        assert!(before.of(&edited).is_none());
        state.invalidate(Path::new("a.snxpcb"));
        assert!(state.drawn_before().is_none(), "a Repour threw it away");

        let mut state = opened_and_edited();
        state.refresh(Some((PathBuf::from("b.snxpcb"), 1)), &first);
        assert!(state.drawn_before().is_none(), "another board in view");
    }

    #[test]
    fn lines_are_kept_until_the_revision_changes() {
        let mut state = PcbRatsnest::default();
        state.refresh(key(1), &board(&[0.0, 5.0]));
        assert_eq!(state.lines().len(), 1);
        assert_eq!(state.lines()[0].to, PointNm::new(5_000_000, 0));
        // Same revision: the board is not read again.
        state.refresh(key(1), &board(&[0.0, 5.0, 9.0]));
        assert_eq!(state.lines().len(), 1);
        // A new revision recomputes.
        state.refresh(key(2), &board(&[0.0, 5.0, 9.0]));
        assert_eq!(state.lines().len(), 2);
        // No revision always recomputes.
        state.refresh(None, &board(&[0.0, 5.0]));
        state.refresh(None, &board(&[0.0, 5.0, 9.0, 12.0]));
        assert_eq!(state.lines().len(), 3);
    }

    /// #2460: the counts follow the lines, per board and revision, and a
    /// board's counts outlive a refresh for another board.
    #[test]
    fn the_connection_counts_are_kept_per_board_and_revision() {
        let mut state = PcbRatsnest::default();
        let a = Path::new("a.snxpcb");
        assert!(state.counts_for(a, 1).is_none());
        state.refresh(key(1), &board(&[0.0, 5.0, 9.0]));
        let counts = state.counts_for(a, 1).expect("counted");
        assert_eq!((counts.total, counts.unrouted), (2, 2));
        assert!(state.counts_for(a, 2).is_none(), "another revision");
        state.refresh(Some((PathBuf::from("b.snxpcb"), 7)), &board(&[0.0]));
        assert!(state.counts_for(a, 1).is_some(), "kept for its board");
        let b = state.counts_for(Path::new("b.snxpcb"), 7).expect("b");
        assert_eq!((b.total, b.unrouted), (0, 0));
        // No revision: nothing to key the counts by.
        state.refresh(None, &board(&[0.0, 5.0]));
        assert!(state.counts_for(a, 1).is_some());
    }

    /// LA1 A4: the Board Information tile reads this count, so one
    /// unrouted 3-pin net is two connections, not one net.
    #[test]
    fn a_three_pin_unrouted_net_counts_two_connections() {
        let mut state = PcbRatsnest::default();
        state.refresh(key(1), &board(&[0.0, 5.0, 9.0]));
        let counts = state.counts_for(Path::new("a.snxpcb"), 1).expect("counted");
        assert_eq!(counts.unrouted, 2);
        assert_eq!(counts.per_net.len(), 1);
    }

    /// #3206: a pocket the stack cannot place is told once per board, not
    /// on every refresh.
    #[test]
    fn an_unresolved_pocket_is_told_once_per_board() {
        use signex_types::pcb_sketch::{BoardSketch, PcbCutout};
        use signex_types::zone_pour::POUR_FILL;
        let mut b = board(&[0.0]);
        b.zones.push(signex_types::pcb::Zone {
            uuid: Uuid::from_u128(40),
            net: 1,
            net_name: String::new(),
            layer: "TopCopper".into(),
            outline: vec![
                Point::new(-5.0, -5.0),
                Point::new(5.0, -5.0),
                Point::new(5.0, 5.0),
                Point::new(-5.0, 5.0),
            ],
            holes: Vec::new(),
            priority: 0,
            fill_type: POUR_FILL.into(),
            thermal_relief: false,
            thermal_gap: 0.0,
            thermal_width: 0.0,
            clearance: 0.5,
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
            unknown: Default::default(),
            locked: false,
        });
        let mut stack = signex_types::pcb_stack::LayerStack::derived(&[], 1.6);
        for row in &mut stack.layers {
            row.thickness_mm = 0.0;
        }
        b.stackup = Some(stack);
        let id = Uuid::from_u128(50);
        b.sketch = Some(BoardSketch {
            cutouts: vec![PcbCutout {
                uuid: id,
                boundary: vec![
                    Point::new(-1.0, -1.0),
                    Point::new(1.0, -1.0),
                    Point::new(1.0, 1.0),
                ],
                edge_radius: 0.0,
                through: false,
                depth: Some(0.3),
                side: Default::default(),
            }],
            ..Default::default()
        });
        let mut state = PcbRatsnest::default();
        state.refresh(key(1), &b);
        assert_eq!(state.untold_pockets(), [id]);
        state.refresh(key(2), &b);
        assert!(state.untold_pockets().is_empty(), "told already");
        state.refresh(Some((PathBuf::from("b.snxpcb"), 1)), &b);
        assert_eq!(state.untold_pockets(), [id], "another board");
    }

    /// #4383: glyphs are not part of a board's `==`, but the fills are made
    /// of them.
    #[test]
    fn the_fills_are_not_of_a_board_with_other_glyphs() {
        use signex_types::pcb_text_face::{DrawnGlyphs, GlyphMiss, GlyphSource};

        let mut bare = board(&[0.0]);
        let text = serde_json::from_value(serde_json::json!({
            "uuid": uuid::Uuid::from_u128(2), "text": "AB", "font": "GlyphTestSans",
            "position": {"x": 0.0, "y": 0.0}
        }));
        bare.texts.push(text.expect("a string"));
        let mut drawn = bare.clone();
        let source = GlyphSource::of(&drawn.texts[0]).expect("a TrueType string");
        let glyphs = DrawnGlyphs::missed(source, GlyphMiss::NotInProject);
        drawn.texts[0].drawn_glyphs = Some(std::sync::Arc::new(glyphs));

        let mut view = PcbRatsnest::default();
        view.refresh(None, &bare);
        let held = view.drawn().expect("the view's fills");
        assert!(held.of(&bare).is_some());
        assert!(held.of(&drawn).is_none());
    }

    #[test]
    fn a_hidden_net_drops_out_of_the_snapshot_and_comes_back() {
        let mut state = PcbRatsnest::default();
        state.refresh(key(1), &board(&[0.0, 5.0]));
        let a = Path::new("a.snxpcb");
        let b = Path::new("b.snxpcb");
        assert_eq!(
            state.apply(a, PcbSnapshot::default()).ratsnest_lines.len(),
            1
        );
        state.toggle_net(a, 1);
        assert!(state.is_net_hidden(a, 1));
        assert!(
            state
                .apply(a, PcbSnapshot::default())
                .ratsnest_lines
                .is_empty()
        );
        // The same net number on another board is a different net.
        assert!(!state.is_net_hidden(b, 1));
        assert_eq!(
            state.apply(b, PcbSnapshot::default()).ratsnest_lines.len(),
            1
        );
        state.toggle_net(a, 1);
        assert!(!state.is_net_hidden(a, 1));
        assert_eq!(
            state.apply(a, PcbSnapshot::default()).ratsnest_lines.len(),
            1
        );
    }
}
