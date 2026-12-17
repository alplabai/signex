//! Parallel connections between the same two blocks (#3385, mockup row
//! 171): each is drawn in its own lane, so two connections never lie on
//! one line and their labels never sit at one point. Rules:
//! `docs/architecture/snxblk-format.md`, "Routing".

use super::{LabelSide, ROUTE_CLEARANCE_MM, SAME_MM, straightened};
use crate::block_diagram::{BlockDiagram, Connection, Endpoint, distance_to_segment};
use crate::schematic::Point;

/// Where one connection of a group runs: the group's shared route, moved
/// sideways by `offset`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Lane {
    /// The group's first connection's ends: the route every lane of the
    /// group is moved from, so all lanes share one shape.
    pub from: Endpoint,
    pub to: Endpoint,
    /// How far this lane runs to the left of the shared route, along its
    /// direction (y down), mm.
    pub offset: f64,
    /// The connection runs from the group's `to` block to its `from`.
    pub reversed: bool,
}

impl BlockDiagram {
    /// The lane of `link` when it shares its two blocks with another
    /// connection, both ends on the blocks' edges (no port). The group's
    /// connections, in the diagram's order, are spread
    /// [`ROUTE_CLEARANCE_MM`] apart, centred on the shared route; the step
    /// shrinks so every lane stays on the side of each block. A ground
    /// connection is counted whether Show GND draws it or not, so a lane
    /// keeps its place when it is toggled. `None` for a connection drawn
    /// alone.
    pub(super) fn lane_of(&self, link: &Connection) -> Option<Lane> {
        let pair = edge_pair(link)?;
        let group: Vec<&Connection> = self
            .connections
            .iter()
            .filter(|c| edge_pair(c) == Some(pair))
            .collect();
        if group.len() < 2 {
            return None;
        }
        let index = group.iter().position(|c| c.id == link.id)?;
        let first = group[0];
        let (a, b) = self.route_ends(first.from, first.to)?;
        let side = |block: uuid::Uuid, axis_across: bool| {
            let block = self.block(block)?;
            Some(if axis_across {
                block.height_mm
            } else {
                block.width_mm
            })
        };
        // A route leaving across (left or right) runs along a side as tall
        // as its block; one leaving up or down, along one as wide.
        let room = side(first.from.block, a.leaves_across())?
            .min(side(first.to.block, b.leaves_across())?);
        let count = group.len() as f64;
        let step = ROUTE_CLEARANCE_MM.min(room / count);
        Some(Lane {
            from: first.from,
            to: first.to,
            offset: (index as f64 - (count - 1.0) / 2.0) * step,
            reversed: link.from.block != first.from.block,
        })
    }

    /// The side of `route` that `link`'s label, at `label`, is drawn on
    /// (#3466): the lowest lane of its group on the screen, when it lies
    /// below the group's shared route, carries the label below, on the side
    /// away from the other lanes; every other label sits above. Only the
    /// lanes `drawn` says are drawn count, so a lane whose partners are all
    /// hidden (Show GND off) keeps its label above.
    pub(super) fn label_side(
        &self,
        link: &Connection,
        route: &[Point],
        label: Point,
        drawn: &dyn Fn(&Connection) -> bool,
    ) -> LabelSide {
        let Some(lane) = self.lane_of(link) else {
            return LabelSide::Above;
        };
        let level_run = route.windows(2).find(|w| {
            let level = (w[0].y - w[1].y).abs() <= SAME_MM && (w[1].x - w[0].x).abs() > SAME_MM;
            level && distance_to_segment(label, w[0], w[1]) <= SAME_MM
        });
        let Some(w) = level_run else {
            return LabelSide::Above;
        };
        // A lane drawn reversed is the shared route reversed: the shared
        // route runs the other way along this run.
        let run = if lane.reversed {
            w[0].x - w[1].x
        } else {
            w[1].x - w[0].x
        };
        // How far a lane lies below the shared route on the screen: the
        // left of a run going right (y down) is up.
        let below = |offset: f64| -run.signum() * offset;
        let own = below(lane.offset);
        if own <= SAME_MM {
            return LabelSide::Above;
        }
        let pair = edge_pair(link);
        let others: Vec<f64> = (self.connections.iter())
            .filter(|c| c.id != link.id && edge_pair(c) == pair && drawn(c))
            .filter_map(|c| self.lane_of(c))
            .map(|l| below(l.offset))
            .collect();
        if others.is_empty() || others.iter().any(|o| *o > own) {
            LabelSide::Above
        } else {
            LabelSide::Below
        }
    }
}

/// The two blocks of a connection with no port at either end and two
/// different blocks, in a fixed order; `None` for any other.
fn edge_pair(link: &Connection) -> Option<(uuid::Uuid, uuid::Uuid)> {
    let (a, b) = (link.from.block, link.to.block);
    if link.from.port.is_some() || link.to.port.is_some() || a == b {
        return None;
    }
    Some(if a < b { (a, b) } else { (b, a) })
}

/// `route` moved `offset` mm to the left of its direction (y down): every
/// segment keeps its direction and moves square to it, the corners where
/// the moved segments meet, so the two ends slide along the sides they
/// leave. The lanes of one route never cross each other.
pub(super) fn moved_sideways(route: &[Point], offset: f64) -> Vec<Point> {
    let route = straightened(route.to_vec());
    if route.len() < 2 || offset.abs() <= SAME_MM {
        return route;
    }
    // The left of a segment going (dx, dy), y down, is (dy, -dx).
    let left: Vec<Point> = route
        .windows(2)
        .map(|w| {
            let (dx, dy) = (w[1].x - w[0].x, w[1].y - w[0].y);
            let length = dx.hypot(dy);
            Point::new(dy / length * offset, -dx / length * offset)
        })
        .collect();
    let last = left.len() - 1;
    route
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let before = if i > 0 { left[i - 1] } else { Point::ZERO };
            let after = if i <= last { left[i] } else { Point::ZERO };
            Point::new(p.x + before.x + after.x, p.y + before.y + after.y)
        })
        .collect()
}
