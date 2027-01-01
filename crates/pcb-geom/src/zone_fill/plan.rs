//! A board's pour fills as independent parts (#4138). A pour is cut by the
//! pours filled before it on its own layer only (`obstacles`), so the pours
//! of one layer fill in order and the layers in any order, at the same time
//! or not. This crate starts no thread: the caller decides where each
//! [`FillChain`] runs, and [`FillPlan::join`] gives what [`zone_fills`]
//! gives whatever order they finish in.
//!
//! [`zone_fills`]: super::zone_fills

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Mutex, PoisonError};

use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::obstacles::{GrownByDistance, GrownByLayer, GrownFills};
use super::{
    EdgeGaps, PourRun, Unfilled, ZoneFill, ZoneFills, board_area, edge, fill_pour, pour_fill_order,
};
use crate::copper::layer_mask;
use crate::region::Polygon;
use crate::workers::Workers;

/// The fills of a board's pours, split into parts that need nothing from
/// each other.
pub struct FillPlan<'a> {
    board: &'a PcbBoard,
    inside: Option<Vec<Polygon>>,
    /// The pours of each layer, in fill order.
    chains: Vec<Vec<usize>>,
    pockets: bool,
    /// Whether the rings stay in the order the polygon library gives.
    as_made: bool,
    /// The board outline clearance each pour keeps (#4299); none by default.
    edge_gaps: EdgeGaps,
}

/// An earlier version of a plan's board, with the same pours in the same
/// order, and its fills.
#[derive(Clone, Copy)]
pub(super) struct Before<'a> {
    pub board: &'a PcbBoard,
    pub fills: &'a ZoneFills,
}

/// The pours of one layer: one part of a [`FillPlan`].
#[derive(Clone, Copy)]
struct FillChain<'p> {
    plan: &'p FillPlan<'p>,
    at: usize,
    pours: &'p [usize],
}

/// What one [`FillChain`] filled.
#[derive(Debug, Clone)]
struct ChainFills {
    at: usize,
    fills: Vec<ZoneFill>,
    unfilled: Vec<(usize, Uuid, Unfilled)>,
    grown: GrownByDistance,
}

/// Parts of a [`FillPlan`] have no result, so the board's fills are not
/// known. Never read as pours without copper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingFills {
    /// How many parts have no result.
    pub missing: usize,
    /// How many parts the plan has.
    pub of: usize,
}

impl fmt::Display for MissingFills {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} of {} pour fill parts have no result",
            self.missing, self.of
        )
    }
}

impl std::error::Error for MissingFills {}

impl<'a> FillPlan<'a> {
    /// The plan of every pour of `board`.
    pub fn new(board: &'a PcbBoard) -> Self {
        Self::of(board, pour_fill_order(board), true)
    }

    /// The plan of the pours `order` names, in that order; `pockets` says
    /// whether the joined fills list the unresolved pockets.
    pub(super) fn of(board: &'a PcbBoard, order: Vec<usize>, pockets: bool) -> Self {
        // A pour names one layer, so two masks are equal or share nothing.
        let mut by_layer: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for index in order {
            let layer = board.zones[index].layer.as_str();
            let mask = layer_mask(std::iter::once(layer));
            by_layer.entry(mask).or_default().push(index);
        }
        Self {
            board,
            inside: board_area(board),
            chains: by_layer.into_values().collect(),
            pockets,
            as_made: false,
            edge_gaps: EdgeGaps::none(),
        }
    }

    /// The plan with each pour kept the board outline clearance `gaps`
    /// gives it (#4299). An earlier fill a pour starts from (#4139) must have
    /// been made with the same gaps: the splice cuts both versions with this
    /// plan's area. When the gaps change, every pour must fill again.
    pub fn with_edge_gaps(self, gaps: EdgeGaps) -> Self {
        Self {
            edge_gaps: gaps,
            ..self
        }
    }

    /// The plan with each fill's rings left in the order the polygon library
    /// gives.
    pub(super) fn left_as_made(self) -> Self {
        Self {
            as_made: true,
            ..self
        }
    }

    /// The parts, each to be filled once.
    fn chains(&self) -> impl ExactSizeIterator<Item = FillChain<'_>> {
        (self.chains.iter().enumerate()).map(|(at, pours)| FillChain {
            plan: self,
            at,
            pours,
        })
    }

    /// The board's fills from what its parts filled, in any order.
    ///
    /// # Errors
    ///
    /// [`MissingFills`] when a part of the plan is not among `parts`.
    fn join(&self, parts: impl IntoIterator<Item = ChainFills>) -> Result<ZoneFills, MissingFills> {
        let parts: BTreeMap<usize, ChainFills> =
            parts.into_iter().map(|part| (part.at, part)).collect();
        let of = self.chains.len();
        let missing = (0..of).filter(|at| !parts.contains_key(at)).count();
        if missing > 0 {
            return Err(MissingFills { missing, of });
        }
        Ok(self.assemble(parts.into_values()))
    }

    /// Fills every part on `workers`.
    ///
    /// # Errors
    ///
    /// [`MissingFills`] when `workers` did not run every part.
    pub fn fill_on(&self, workers: &dyn Workers) -> Result<ZoneFills, MissingFills> {
        self.fill_keeping_on(workers, |_| None, None)
    }

    /// [`Self::fill_on`]; a pour `kept` has a result for takes that result
    /// and is not filled again (`refill`, #3957). The others start from
    /// their fill of the version `before`, when given (#4139).
    pub(super) fn fill_keeping_on(
        &self,
        workers: &dyn Workers,
        kept: impl Fn(usize) -> Option<Result<ZoneFill, Unfilled>> + Sync,
        before: Option<Before<'_>>,
    ) -> Result<ZoneFills, MissingFills> {
        let chains: Vec<FillChain<'_>> = self.chains().collect();
        let done = Mutex::new(Vec::with_capacity(chains.len()));
        workers.run(chains.len(), &|at| {
            let part = chains[at].fill_keeping(&kept, before);
            done.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(part);
        });
        self.join(done.into_inner().unwrap_or_else(PoisonError::into_inner))
    }

    /// Fills every part here, one after the other.
    pub(super) fn fill_here(&self) -> ZoneFills {
        self.assemble(self.chains().map(|chain| chain.fill()))
    }

    fn assemble(&self, parts: impl Iterator<Item = ChainFills>) -> ZoneFills {
        let mut fills = Vec::new();
        let mut unfilled = Vec::new();
        let mut grown = Vec::with_capacity(self.chains.len());
        for part in parts {
            fills.extend(part.fills);
            unfilled.extend(part.unfilled);
            grown.push(part.grown);
        }
        fills.sort_by_key(|fill| fill.index);
        unfilled.sort_by_key(|(index, _, _)| *index);
        let source_fills = (fills.iter())
            .filter(|fill| self.board.zones[fill.index].fills_from_source())
            .map(|fill| fill.zone)
            .collect();
        let unresolved_pockets = if fills.is_empty() || !self.pockets {
            Vec::new()
        } else {
            crate::pocket_copper::unresolved_pockets(self.board)
        };
        ZoneFills {
            fills,
            unfilled,
            source_fills,
            unresolved_pockets,
            grown: GrownByLayer::new(grown),
        }
    }
}

impl FillChain<'_> {
    /// Fills the part's pours, in fill order.
    fn fill(&self) -> ChainFills {
        self.fill_keeping(&|_| None, None)
    }

    fn fill_keeping(
        &self,
        kept: &impl Fn(usize) -> Option<Result<ZoneFill, Unfilled>>,
        before: Option<Before<'_>>,
    ) -> ChainFills {
        let board = self.plan.board;
        let inside = self.plan.inside.as_deref();
        let kept_grown = before.map(|before| before.fills.grown.of(self.at));
        let grown = GrownFills::from_kept(kept_grown.unwrap_or_default());
        let mut fills: Vec<ZoneFill> = Vec::with_capacity(self.pours.len());
        let mut unfilled = Vec::new();
        for (place, &index) in self.pours.iter().enumerate() {
            let zone = &board.zones[index];
            let result = kept(index).unwrap_or_else(|| {
                if zone.is_unfilled_pour() {
                    return Err(Unfilled::UntilRepour);
                }
                if let Some(pieces) = zone.source_fill.as_deref() {
                    return super::source::stored_fill(index, zone, pieces);
                }
                let run = PourRun {
                    board,
                    index,
                    zone,
                    earlier: &fills.iter().collect::<Vec<_>>(),
                    grown: &grown,
                };
                let gap = self.plan.edge_gaps.of_zone(zone, run.layers());
                let gaps = &self.plan.edge_gaps;
                // A panel copy keeps even a gap of 0 from its own outline.
                let own_area = (gap > 0 || gaps.has_own_edge(zone.uuid))
                    .then(|| edge::pour_area(board, zone, gaps, gap));
                let inside = match &own_area {
                    Some(area) => area.as_deref(),
                    None => inside,
                };
                let was_earlier: Vec<&ZoneFill> = (before.iter())
                    .flat_map(|b| self.pours[..place].iter().filter_map(|&i| b.fills.of(i)))
                    .collect();
                let was = before.and_then(|before| {
                    let was = PourRun {
                        board: before.board,
                        zone: before.board.zones.get(index)?,
                        earlier: &was_earlier,
                        ..run
                    };
                    Some((was, before.fills.of(index)?))
                });
                fill_pour(run, inside, was, self.plan.as_made)
            });
            match result {
                Ok(fill) => fills.push(fill),
                Err(why) => unfilled.push((index, zone.uuid, why)),
            }
        }
        ChainFills {
            at: self.at,
            grown: grown.kept_for(&fills),
            fills,
            unfilled,
        }
    }
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
