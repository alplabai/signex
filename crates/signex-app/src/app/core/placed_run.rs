//! A wire an agent's edit list placed (#2178): plain data kept in
//! `AgentEdits` while the list runs, so its ends are judged, and its net
//! answered, on the sheet the whole list leaves (`docs/AGENT_EDITS.md`).

use signex_net::RunEnd;
use signex_types::schematic::Point;
use uuid::Uuid;

/// A wire an edit list placed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PlacedRun {
    pub(crate) start: Point,
    pub(crate) end: Point,
    /// The run's segments, from `start` to `end`.
    pub(crate) segments: Vec<(Point, Point)>,
    /// The ids the run's wires were placed under, one per segment.
    pub(crate) wires: Vec<Uuid>,
    /// `allow_open=true`: an end left open is intended.
    pub(crate) allow_open: bool,
    /// The ends that met nothing when the run landed; an end that met
    /// something and is open after the list was cut off by a later edit.
    pub(crate) open_when_placed: Vec<RunEnd>,
}
