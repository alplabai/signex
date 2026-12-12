//! The one route a connection is drawn along, on the canvas and in the SVG
//! and PDF exports (#3181, mockup row 171): right angles, square to each
//! end's side, and around every block it does not end on; parallel
//! connections between two blocks each in their own lane (`lanes`). Its
//! label sits on the longest segment no block covers. Rules:
//! `docs/architecture/snxblk-format.md`, "Routing".

mod lanes;

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use uuid::Uuid;

use super::geometry::{Axis, DiagramBox, distance_to_segment};
use super::{Block, BlockDiagram, BlockPort, Connection, Endpoint, PortSide};
use crate::schematic::Point;

/// How far a detour keeps from a block's edge, mm; a route leaves and
/// reaches its own blocks straight for this far before it turns.
pub const ROUTE_CLEARANCE_MM: f64 = 4.0;

/// What one turn costs a detour, in mm of length: a longer route with
/// fewer turns wins over a shorter one with more.
const BEND_COST_MM: f64 = 10.0;

/// A diagram with more blocks than this is not searched for detours; its
/// routes are the plain ones. The detour grid has at most
/// `(2 * blocks + 3)^2` nodes, so this keeps one search near 70k states.
const MAX_SEARCHED_BLOCKS: usize = 64;

/// Lengths closer than this are equal.
const SAME_MM: f64 = 1e-9;

/// A step on the detour grid: right, left, down, up (y down).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Heading {
    Right,
    Left,
    Down,
    Up,
}

impl Heading {
    const ALL: [Self; 4] = [Self::Right, Self::Left, Self::Down, Self::Up];

    fn index(self) -> usize {
        self as usize
    }

    fn reverse(self) -> Self {
        match self {
            Self::Right => Self::Left,
            Self::Left => Self::Right,
            Self::Down => Self::Up,
            Self::Up => Self::Down,
        }
    }

    /// The heading that leaves a block through `side`.
    fn out_of(side: PortSide) -> Self {
        match side {
            PortSide::Left => Self::Left,
            PortSide::Right => Self::Right,
            PortSide::Top => Self::Up,
            PortSide::Bottom => Self::Down,
        }
    }

    fn step(self, p: Point, length: f64) -> Point {
        match self {
            Self::Right => Point::new(p.x + length, p.y),
            Self::Left => Point::new(p.x - length, p.y),
            Self::Down => Point::new(p.x, p.y + length),
            Self::Up => Point::new(p.x, p.y - length),
        }
    }
}

/// One end of a route: where it touches its block and which way it leaves.
#[derive(Debug, Clone, Copy)]
struct RouteEnd {
    at: Point,
    out: Heading,
}

impl RouteEnd {
    fn axis(self) -> Axis {
        match self.out {
            Heading::Right | Heading::Left => Axis::Horizontal,
            Heading::Down | Heading::Up => Axis::Vertical,
        }
    }

    /// Whether the end leaves through its block's left or right side.
    fn leaves_across(self) -> bool {
        self.axis() == Axis::Horizontal
    }
}

impl Block {
    /// The end of a route on this block: the port's point and side, or the
    /// middle of the side facing `toward`.
    fn route_end(&self, port: Option<&BlockPort>, toward: Point) -> RouteEnd {
        match port {
            Some(port) => RouteEnd {
                at: self.port_point(port),
                out: Heading::out_of(port.side),
            },
            None => RouteEnd {
                at: self.facing_point(toward),
                out: Heading::out_of(self.facing_side(toward).0),
            },
        }
    }
}

impl BlockDiagram {
    /// The route connection `link` is drawn along: from its start to its
    /// end in right angles, leaving each end square to its side. A route
    /// that would cross a block it does not end on goes around it instead,
    /// [`ROUTE_CLEARANCE_MM`] clear of every block. A connection that
    /// shares its two blocks with another runs in its own lane beside them
    /// (#3385). `None` when an end is not in the diagram.
    pub fn route(&self, link: &Connection) -> Option<Vec<Point>> {
        let Some(lane) = self.lane_of(link) else {
            return self.shared_route(link.from, link.to);
        };
        let shared = self.shared_route(lane.from, lane.to)?;
        let mut route = lanes::moved_sideways(&shared, lane.offset);
        if lane.reversed {
            route.reverse();
        }
        Some(route)
    }

    /// Where a route from `from` to `to` touches each block and which way
    /// it leaves.
    fn route_ends(&self, from: Endpoint, to: Endpoint) -> Option<(RouteEnd, RouteEnd)> {
        let (from_block, from_port) = self.end_parts(from)?;
        let (to_block, to_port) = self.end_parts(to)?;
        let toward_to = to_port.map_or(to_block.bounds().centre(), |p| to_block.port_point(p));
        let toward_from =
            from_port.map_or(from_block.bounds().centre(), |p| from_block.port_point(p));
        let a = from_block.route_end(from_port, toward_to);
        let b = to_block.route_end(to_port, toward_from);
        Some((a, b))
    }

    /// The route from `from` to `to` before any lane moves it.
    fn shared_route(&self, from: Endpoint, to: Endpoint) -> Option<Vec<Point>> {
        let (a, b) = self.route_ends(from, to)?;
        let plain = plain_route(a, b);
        let others: Vec<DiagramBox> = self
            .blocks
            .iter()
            .filter(|blk| blk.id != from.block && blk.id != to.block)
            .map(Block::bounds)
            .collect();
        if !crosses_any(&plain, &others, 0.0) || self.blocks.len() > MAX_SEARCHED_BLOCKS {
            return Some(plain);
        }
        let all: Vec<DiagramBox> = self.blocks.iter().map(Block::bounds).collect();
        Some(detour(a, b, &all).unwrap_or(plain))
    }

    /// Where connection `link`'s label is drawn: see
    /// [`Self::route_label_point`].
    pub fn label_point(&self, link: &Connection) -> Option<Point> {
        let route = self.route(link)?;
        Some(self.route_label_point(&route))
    }

    /// Every connection's route and label point, worked out once: what a
    /// view that draws and hit-tests the diagram each frame keeps until the
    /// diagram changes, so it does not search again.
    /// Every connection is drawn.
    pub fn routes(&self) -> DiagramRoutes {
        self.routes_drawn(&|_| true)
    }

    /// [`Self::routes`] for a view that draws only the connections `drawn`
    /// keeps (Show GND): a label's side counts only the drawn lanes of its
    /// group (#3466); the lanes keep their places.
    pub fn routes_drawn(&self, drawn: &dyn Fn(&Connection) -> bool) -> DiagramRoutes {
        let routed: Vec<RoutedConnection> = (self.connections.iter())
            .filter_map(|link| self.routed_drawn(link, drawn))
            .collect();
        let index = routed.iter().enumerate().map(|(i, r)| (r.id, i)).collect();
        DiagramRoutes { routed, index }
    }

    /// Connection `link` as routed: its route, its label point and the side
    /// of the route its label is drawn on, every connection drawn. `None`
    /// when an end is not in the diagram.
    pub fn routed(&self, link: &Connection) -> Option<RoutedConnection> {
        self.routed_drawn(link, &|_| true)
    }

    /// [`Self::routed`] for a view that draws only the connections `drawn`
    /// keeps: its label's side counts only the drawn lanes of its group,
    /// as in [`Self::routes_drawn`].
    pub fn routed_drawn(
        &self,
        link: &Connection,
        drawn: &dyn Fn(&Connection) -> bool,
    ) -> Option<RoutedConnection> {
        let points = self.route(link)?;
        let label = self.route_label_point(&points);
        let label_side = self.label_side(link, &points, label, drawn);
        Some(RoutedConnection {
            id: link.id,
            points,
            label,
            label_side,
        })
    }

    /// Where the label of a connection drawn along `route` sits: the middle
    /// of its longest level segment no block covers, else of its longest
    /// segment no block covers, else of its longest segment; the first of
    /// equal ones. A straight run counts as one segment however many
    /// points it passes.
    pub fn route_label_point(&self, route: &[Point]) -> Point {
        let covered = |p: Point| self.blocks.iter().any(|b| b.bounds().contains(p));
        let merged = straightened(route.to_vec());
        let segments: Vec<(Point, Point)> = merged
            .windows(2)
            .map(|w| (w[0], w[1]))
            .filter(|(a, b)| length(*a, *b) > SAME_MM)
            .collect();
        let longest = |keep: &dyn Fn(Point, Point) -> bool| {
            let mut best: Option<(Point, Point)> = None;
            for &(a, b) in segments.iter().filter(|(a, b)| keep(*a, *b)) {
                let longer = best.is_none_or(|(c, d)| length(a, b) > length(c, d) + SAME_MM);
                if longer {
                    best = Some((a, b));
                }
            }
            best
        };
        let level = |a: Point, b: Point| (a.y - b.y).abs() <= SAME_MM;
        let chosen = longest(&|a: Point, b: Point| level(a, b) && !covered(middle(a, b)))
            .or_else(|| longest(&|a: Point, b: Point| !covered(middle(a, b))))
            .or_else(|| longest(&|_: Point, _: Point| true));
        match chosen {
            Some((a, b)) => middle(a, b),
            None => route.first().copied().unwrap_or(Point::ZERO),
        }
    }
}

/// One connection as routed: its route and where its label sits.
#[derive(Debug, Clone, PartialEq)]
pub struct RoutedConnection {
    pub id: Uuid,
    pub points: Vec<Point>,
    pub label: Point,
    pub label_side: LabelSide,
}

/// Which side of its route, on the screen, a connection's label is drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LabelSide {
    #[default]
    Above,
    Below,
}

/// The routes of one state of a diagram, from [`BlockDiagram::routes`].
#[derive(Debug, Clone, Default)]
pub struct DiagramRoutes {
    /// In the diagram's connection order; a connection with an end not in
    /// the diagram has none.
    routed: Vec<RoutedConnection>,
    index: HashMap<Uuid, usize>,
}

impl DiagramRoutes {
    /// Connection `id` as routed.
    pub fn get(&self, id: Uuid) -> Option<&RoutedConnection> {
        self.index.get(&id).map(|i| &self.routed[*i])
    }

    /// The connection whose route passes within `tolerance` mm of `p`,
    /// nearest first; a later connection wins a tie.
    pub fn connection_at(&self, p: Point, tolerance: f64) -> Option<Uuid> {
        self.routed
            .iter()
            .rev()
            .map(|r| {
                let d = r
                    .points
                    .windows(2)
                    .map(|w| distance_to_segment(p, w[0], w[1]))
                    .fold(f64::INFINITY, f64::min);
                (r.id, d)
            })
            .filter(|(_, d)| *d <= tolerance)
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(id, _)| id)
    }
}

fn length(a: Point, b: Point) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

fn middle(a: Point, b: Point) -> Point {
    Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
}

/// The route with no detour: when both ends leave along one axis it turns
/// halfway between them (four points), else once where their lines meet.
fn plain_route(a: RouteEnd, b: RouteEnd) -> Vec<Point> {
    let (p, q) = (a.at, b.at);
    match (a.axis(), b.axis()) {
        (Axis::Horizontal, Axis::Horizontal) => {
            let mid = (p.x + q.x) / 2.0;
            vec![p, Point::new(mid, p.y), Point::new(mid, q.y), q]
        }
        (Axis::Vertical, Axis::Vertical) => {
            let mid = (p.y + q.y) / 2.0;
            vec![p, Point::new(p.x, mid), Point::new(q.x, mid), q]
        }
        (Axis::Horizontal, Axis::Vertical) => vec![p, Point::new(q.x, p.y), q],
        (Axis::Vertical, Axis::Horizontal) => vec![p, Point::new(p.x, q.y), q],
    }
}

/// Whether the level or upright segment `a`-`b` passes through the inside
/// of `area` grown by `margin` (its edge does not count).
fn crosses(a: Point, b: Point, area: DiagramBox, margin: f64) -> bool {
    let area = area.grown(margin);
    let (left, right) = (area.x + SAME_MM, area.x + area.width - SAME_MM);
    let (top, bottom) = (area.y + SAME_MM, area.y + area.height - SAME_MM);
    let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
    let (y0, y1) = (a.y.min(b.y), a.y.max(b.y));
    x1 > left && x0 < right && y1 > top && y0 < bottom
}

fn crosses_any(route: &[Point], areas: &[DiagramBox], margin: f64) -> bool {
    route
        .windows(2)
        .any(|w| areas.iter().any(|area| crosses(w[0], w[1], *area, margin)))
}

/// A cost on the search's queue, cheapest first.
#[derive(Debug, Clone, Copy)]
struct Queued {
    cost: f64,
    state: usize,
}

impl PartialEq for Queued {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Queued {}

impl Ord for Queued {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cost
            .total_cmp(&self.cost)
            .then_with(|| other.state.cmp(&self.state))
    }
}

impl PartialOrd for Queued {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The lines a detour may run along, a clearance outside every block's
/// sides and through both ends, and the points where they cross. A node
/// is a crossing, numbered row by row. The steps that pass through a block
/// are closed once, when the grid is made, so the search never tests a
/// step against every block.
struct Grid {
    xs: Vec<f64>,
    ys: Vec<f64>,
    /// By node: whether the step to the next node right is closed.
    closed_right: Vec<bool>,
    /// By node: whether the step to the next node down is closed.
    closed_down: Vec<bool>,
}

impl Grid {
    /// The grid from `start` to `goal`, its steps through any of `blocks`
    /// grown by `keep_off` closed.
    fn new(start: Point, goal: Point, blocks: &[DiagramBox], keep_off: f64) -> Self {
        let mut xs = vec![start.x, goal.x, (start.x + goal.x) / 2.0];
        let mut ys = vec![start.y, goal.y, (start.y + goal.y) / 2.0];
        for area in blocks {
            let right = area.x + area.width + ROUTE_CLEARANCE_MM;
            let bottom = area.y + area.height + ROUTE_CLEARANCE_MM;
            xs.extend([area.x - ROUTE_CLEARANCE_MM, right]);
            ys.extend([area.y - ROUTE_CLEARANCE_MM, bottom]);
        }
        let (xs, ys) = (sorted_once(xs), sorted_once(ys));
        let nodes = xs.len() * ys.len();
        let mut grid = Self {
            xs,
            ys,
            closed_right: vec![false; nodes],
            closed_down: vec![false; nodes],
        };
        for area in blocks {
            grid.close_through(area.grown(keep_off));
        }
        grid
    }

    /// Closes every step that passes through the inside of `area` (its
    /// edge does not count), as [`crosses`] reads it.
    fn close_through(&mut self, area: DiagramBox) {
        let (left, right) = (area.x + SAME_MM, area.x + area.width - SAME_MM);
        let (top, bottom) = (area.y + SAME_MM, area.y + area.height - SAME_MM);
        let width = self.xs.len();
        for j in lines_inside(&self.ys, top, bottom) {
            for i in steps_over(&self.xs, left, right) {
                self.closed_right[j * width + i] = true;
            }
        }
        for i in lines_inside(&self.xs, left, right) {
            for j in steps_over(&self.ys, top, bottom) {
                self.closed_down[j * width + i] = true;
            }
        }
    }

    /// Whether the step from `node` to its neighbour `next`, going
    /// `heading`, is open.
    fn open(&self, node: usize, next: usize, heading: Heading) -> bool {
        match heading {
            Heading::Right => !self.closed_right[node],
            Heading::Left => !self.closed_right[next],
            Heading::Down => !self.closed_down[node],
            Heading::Up => !self.closed_down[next],
        }
    }

    fn nodes(&self) -> usize {
        self.xs.len() * self.ys.len()
    }

    /// The node at `p`, when `p` is on a crossing.
    fn node_at(&self, p: Point) -> Option<usize> {
        let on = |v: f64, lines: &[f64]| lines.iter().position(|l| (l - v).abs() <= SAME_MM);
        Some(on(p.y, &self.ys)? * self.xs.len() + on(p.x, &self.xs)?)
    }

    fn point(&self, node: usize) -> Point {
        let width = self.xs.len();
        Point::new(self.xs[node % width], self.ys[node / width])
    }

    /// The next node from `node` going `heading`, if the grid goes on.
    fn neighbour(&self, node: usize, heading: Heading) -> Option<usize> {
        let width = self.xs.len();
        let (i, j) = (node % width, node / width);
        let (i, j) = match heading {
            Heading::Right => (Some(i + 1).filter(|i| *i < width)?, j),
            Heading::Left => (i.checked_sub(1)?, j),
            Heading::Down => (i, Some(j + 1).filter(|j| *j < self.ys.len())?),
            Heading::Up => (i, j.checked_sub(1)?),
        };
        Some(j * width + i)
    }
}

/// `lines` sorted, each once.
fn sorted_once(mut lines: Vec<f64>) -> Vec<f64> {
    lines.retain(|v| v.is_finite());
    lines.sort_by(f64::total_cmp);
    lines.dedup_by(|a, b| (*a - *b).abs() <= SAME_MM);
    lines
}

/// The indices of the sorted `lines` strictly between `low` and `high`.
fn lines_inside(lines: &[f64], low: f64, high: f64) -> std::ops::Range<usize> {
    lines.partition_point(|v| *v <= low)..lines.partition_point(|v| *v < high)
}

/// The steps between neighbouring sorted `lines` (step `k` runs from line
/// `k` to line `k + 1`) that overlap the open span `low`..`high`.
fn steps_over(lines: &[f64], low: f64, high: f64) -> std::ops::Range<usize> {
    let first = lines.partition_point(|v| *v <= low).saturating_sub(1);
    let end = lines
        .partition_point(|v| *v < high)
        .min(lines.len().saturating_sub(1));
    first..end
}

/// The shortest route from `a` to `b` with the fewest turns that keeps
/// half a clearance off every block in `blocks`, along the [`Grid`]. Each
/// end leaves straight for a clearance first. `None` when there is none.
fn detour(a: RouteEnd, b: RouteEnd, blocks: &[DiagramBox]) -> Option<Vec<Point>> {
    let keep_off = ROUTE_CLEARANCE_MM / 2.0;
    let inside = |p: Point| blocks.iter().any(|area| crosses(p, p, *area, keep_off));
    let start = a.out.step(a.at, ROUTE_CLEARANCE_MM);
    let goal = b.out.step(b.at, ROUTE_CLEARANCE_MM);
    if inside(start) || inside(goal) {
        return None;
    }
    let grid = Grid::new(start, goal, blocks, keep_off);
    let (first, last) = (grid.node_at(start)?, grid.node_at(goal)?);
    let nodes = search(&grid, (first, a.out), (last, b.out.reverse()))?;
    let mut route = vec![a.at];
    route.extend(nodes.into_iter().map(|n| grid.point(n)));
    route.push(b.at);
    Some(straightened(route))
}

/// The cheapest walk over `grid` from `start`, leaving on its heading, to
/// `goal`, arriving on its heading or paying a turn, never against it (the
/// last leg would double back): each step costs its length, each turn
/// [`BEND_COST_MM`]; a closed step is not taken. The nodes in order;
/// `None` when `goal` cannot be reached.
fn search(grid: &Grid, start: (usize, Heading), goal: (usize, Heading)) -> Option<Vec<usize>> {
    // A state is a node and the heading the walk arrived on.
    let headings = Heading::ALL.len();
    let state = |node: usize, h: Heading| node * headings + h.index();
    let turn = |from: Heading, to: Heading| if from == to { 0.0 } else { BEND_COST_MM };
    let mut cost = vec![f64::INFINITY; grid.nodes() * headings];
    let mut came_from = vec![usize::MAX; cost.len()];
    let begin = state(start.0, start.1);
    cost[begin] = 0.0;
    let mut queue = BinaryHeap::from([Queued {
        cost: 0.0,
        state: begin,
    }]);
    let mut best: Option<(f64, usize)> = None;
    while let Some(Queued {
        cost: spent,
        state: here,
    }) = queue.pop()
    {
        if best.is_some_and(|(c, _)| spent >= c) {
            break;
        }
        if spent > cost[here] {
            continue;
        }
        let (node, heading) = (here / headings, Heading::ALL[here % headings]);
        if node == goal.0 && heading != goal.1.reverse() {
            let total = spent + turn(heading, goal.1);
            if best.is_none_or(|(c, _)| total < c) {
                best = Some((total, here));
            }
        }
        for next_heading in Heading::ALL.into_iter().filter(|h| *h != heading.reverse()) {
            let Some(next_node) = grid.neighbour(node, next_heading) else {
                continue;
            };
            if !grid.open(node, next_node, next_heading) {
                continue;
            }
            let (p, q) = (grid.point(node), grid.point(next_node));
            let next = state(next_node, next_heading);
            let total = spent + length(p, q) + turn(heading, next_heading);
            if total < cost[next] {
                cost[next] = total;
                came_from[next] = here;
                queue.push(Queued {
                    cost: total,
                    state: next,
                });
            }
        }
    }
    let (_, mut at) = best?;
    let mut walk = vec![at / headings];
    while at != begin {
        at = came_from[at];
        walk.push(at / headings);
    }
    walk.reverse();
    Some(walk)
}

/// `route` without repeated points and without points in the middle of a
/// straight run.
fn straightened(route: Vec<Point>) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(route.len());
    for p in route {
        if out.last().is_some_and(|last| length(*last, p) <= SAME_MM) {
            continue;
        }
        if let [.., before, last] = out.as_slice() {
            let level = (before.y - last.y).abs() <= SAME_MM && (last.y - p.y).abs() <= SAME_MM;
            let upright = (before.x - last.x).abs() <= SAME_MM && (last.x - p.x).abs() <= SAME_MM;
            if level || upright {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One row of three nodes, 10 mm apart: no turn is possible.
    fn row_of_three() -> Grid {
        Grid {
            xs: vec![0.0, 10.0, 20.0],
            ys: vec![0.0],
            closed_right: vec![false; 3],
            closed_down: vec![false; 3],
        }
    }

    #[test]
    fn the_walk_reaches_a_goal_it_arrives_at_along_its_heading() {
        let walk = search(&row_of_three(), (0, Heading::Right), (1, Heading::Right));
        assert_eq!(walk, Some(vec![0, 1]));
    }

    #[test]
    fn the_walk_never_arrives_against_the_goal_heading() {
        // Arriving at node 1 heading right, the last leg to a block on its
        // left would double back: no route, rather than one turn.
        let walk = search(&row_of_three(), (0, Heading::Right), (1, Heading::Left));
        assert_eq!(walk, None);
    }

    #[test]
    fn a_closed_step_is_not_taken() {
        let mut grid = row_of_three();
        grid.close_through(DiagramBox {
            x: 12.0,
            y: -1.0,
            width: 2.0,
            height: 2.0,
        });
        assert_eq!(grid.closed_right, [false, true, false]);
        assert_eq!(
            search(&grid, (0, Heading::Right), (2, Heading::Right)),
            None
        );
        assert_eq!(
            search(&grid, (0, Heading::Right), (1, Heading::Right)),
            Some(vec![0, 1])
        );
    }
}
