//! The one route a connection is drawn along, on the canvas and in the SVG
//! and PDF exports (#3181, mockup row 171): right angles, square to each
//! end's side, and around every block it does not end on. Its label sits
//! on the longest segment no block covers. Rules:
//! `docs/architecture/snxblk-format.md`, "Routing".

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use super::geometry::{Axis, DiagramBox};
use super::{Block, BlockDiagram, BlockPort, Connection, PortSide};
use crate::schematic::Point;

/// How far a detour keeps from a block's edge, mm; a route leaves and
/// reaches its own blocks straight for this far before it turns.
pub const ROUTE_CLEARANCE_MM: f64 = 4.0;

/// What one turn costs a detour, in mm of length: a longer route with
/// fewer turns wins over a shorter one with more.
const BEND_COST_MM: f64 = 10.0;

/// A diagram with more blocks than this is not searched for detours; its
/// routes are the plain ones.
const MAX_SEARCHED_BLOCKS: usize = 200;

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
    /// [`ROUTE_CLEARANCE_MM`] clear of every block. `None` when an end is
    /// not in the diagram.
    pub fn route(&self, link: &Connection) -> Option<Vec<Point>> {
        let (from_block, from_port) = self.end_parts(link.from)?;
        let (to_block, to_port) = self.end_parts(link.to)?;
        let toward_to = to_port.map_or(to_block.bounds().centre(), |p| to_block.port_point(p));
        let toward_from =
            from_port.map_or(from_block.bounds().centre(), |p| from_block.port_point(p));
        let a = from_block.route_end(from_port, toward_to);
        let b = to_block.route_end(to_port, toward_from);
        let plain = plain_route(a, b);
        let others: Vec<DiagramBox> = self
            .blocks
            .iter()
            .filter(|blk| blk.id != from_block.id && blk.id != to_block.id)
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

    /// Where the label of a connection drawn along `route` sits: the middle
    /// of its longest level segment no block covers, else of its longest
    /// segment no block covers, else of its longest segment; the first of
    /// equal ones.
    pub fn route_label_point(&self, route: &[Point]) -> Point {
        let covered = |p: Point| self.blocks.iter().any(|b| b.bounds().contains(p));
        let segments: Vec<(Point, Point)> = route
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
/// is a crossing, numbered row by row.
struct Grid {
    xs: Vec<f64>,
    ys: Vec<f64>,
}

impl Grid {
    fn new(start: Point, goal: Point, blocks: &[DiagramBox]) -> Self {
        let mut xs = vec![start.x, goal.x, (start.x + goal.x) / 2.0];
        let mut ys = vec![start.y, goal.y, (start.y + goal.y) / 2.0];
        for area in blocks {
            let right = area.x + area.width + ROUTE_CLEARANCE_MM;
            let bottom = area.y + area.height + ROUTE_CLEARANCE_MM;
            xs.extend([area.x - ROUTE_CLEARANCE_MM, right]);
            ys.extend([area.y - ROUTE_CLEARANCE_MM, bottom]);
        }
        Self {
            xs: sorted_once(xs),
            ys: sorted_once(ys),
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

/// The shortest route from `a` to `b` with the fewest turns that keeps
/// half a clearance off every block in `blocks`, along the [`Grid`]. Each
/// end leaves straight for a clearance first. `None` when there is none.
fn detour(a: RouteEnd, b: RouteEnd, blocks: &[DiagramBox]) -> Option<Vec<Point>> {
    let keep_off = ROUTE_CLEARANCE_MM / 2.0;
    let blocked = |p: Point, q: Point| blocks.iter().any(|area| crosses(p, q, *area, keep_off));
    let start = a.out.step(a.at, ROUTE_CLEARANCE_MM);
    let goal = b.out.step(b.at, ROUTE_CLEARANCE_MM);
    if blocked(start, start) || blocked(goal, goal) {
        return None;
    }
    let grid = Grid::new(start, goal, blocks);
    let (first, last) = (grid.node_at(start)?, grid.node_at(goal)?);
    let nodes = search(&grid, (first, a.out), (last, b.out.reverse()), &blocked)?;
    let mut route = vec![a.at];
    route.extend(nodes.into_iter().map(|n| grid.point(n)));
    route.push(b.at);
    Some(straightened(route))
}

/// The cheapest walk over `grid` from `start`, leaving on its heading, to
/// `goal`, arriving on its heading or paying a turn: each step costs its
/// length, each turn [`BEND_COST_MM`]; a step `blocked` refuses is not
/// taken. The nodes in order; `None` when `goal` cannot be reached.
fn search(
    grid: &Grid,
    start: (usize, Heading),
    goal: (usize, Heading),
    blocked: &dyn Fn(Point, Point) -> bool,
) -> Option<Vec<usize>> {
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
        if node == goal.0 {
            let total = spent + turn(heading, goal.1);
            if best.is_none_or(|(c, _)| total < c) {
                best = Some((total, here));
            }
        }
        for next_heading in Heading::ALL.into_iter().filter(|h| *h != heading.reverse()) {
            let Some(next_node) = grid.neighbour(node, next_heading) else {
                continue;
            };
            let (p, q) = (grid.point(node), grid.point(next_node));
            if blocked(p, q) {
                continue;
            }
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
