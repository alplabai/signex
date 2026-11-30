//! The end cap of a track, a track arc or a board line (#2575): how the
//! stroke ends past its end points. Stored per item (`snxpcb/1.15`); the
//! canvas, the design rule check and the fabrication and PDF outputs all
//! read a stroke's shape from [`stroke_pieces`]. Rules: docs/PCB_TOOLS.md,
//! "End caps".

use serde::{Deserialize, Serialize};

use crate::pcb::BoardGraphic;
use crate::pcb_arc::TrackArc;
use crate::pcb_graphic::BoardGraphicKind;
use crate::schematic::Point;

/// How a stroke ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndCap {
    /// A half circle of the stroke's width past each end point.
    #[default]
    Round,
    /// Cut square, half the stroke's width past each end point.
    Square,
    /// Cut square at each end point.
    Flat,
}

impl EndCap {
    /// The caps in the Ends row's order.
    pub const ALL: [EndCap; 3] = [Self::Round, Self::Square, Self::Flat];

    /// The token on disk and in a command.
    pub fn token(self) -> &'static str {
        match self {
            Self::Round => "round",
            Self::Square => "square",
            Self::Flat => "flat",
        }
    }

    pub fn from_token(token: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|cap| cap.token() == token.trim())
    }

    pub fn is_round(&self) -> bool {
        *self == Self::Round
    }

    /// How far the stroke reaches past an end point along its direction,
    /// mm, for a stroke `width` wide (a negative width counts as its
    /// magnitude).
    pub fn reach_mm(self, width: f64) -> f64 {
        match self {
            Self::Round | Self::Square => width.abs() / 2.0,
            Self::Flat => 0.0,
        }
    }
}

/// One straight piece of a stroke, at the stroke's width: every point
/// within half the width of the segment `a`-`b` when `is_round`, else the
/// rectangle from `a` to `b` with square ends there. A round piece with
/// `a == b` is a dot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrokePiece {
    pub a: Point,
    pub b: Point,
    pub is_round: bool,
}

/// The pieces a stroke `width` wide along `points` is made of when it ends
/// in `cap`. A round stroke is one round piece per pair of points (a lone
/// point a dot), as every stroke was drawn before end caps. Any other cap
/// gives one square-ended piece per pair, the first moved back and the last
/// carried on by [`EndCap::reach_mm`], and a round dot at each inner point
/// so a bend stays filled. A lone point is an upright square of the width
/// for Square and nothing for Flat.
pub fn stroke_pieces(points: &[Point], width: f64, cap: EndCap) -> Vec<StrokePiece> {
    if cap.is_round() {
        return match points {
            [] => Vec::new(),
            [dot] => vec![round(*dot, *dot)],
            _ => points.windows(2).map(|w| round(w[0], w[1])).collect(),
        };
    }
    let mut kept: Vec<Point> = Vec::with_capacity(points.len());
    for &p in points {
        if kept.last() != Some(&p) {
            kept.push(p);
        }
    }
    let reach = cap.reach_mm(width);
    match kept.as_slice() {
        [] => Vec::new(),
        [dot] if reach > 0.0 => vec![square(
            Point::new(dot.x - reach, dot.y),
            Point::new(dot.x + reach, dot.y),
        )],
        [_] => Vec::new(),
        _ => {
            let last = kept.len() - 2;
            let mut pieces: Vec<StrokePiece> = kept
                .windows(2)
                .enumerate()
                .map(|(i, w)| {
                    let a = if i == 0 {
                        past(w[1], w[0], reach)
                    } else {
                        w[0]
                    };
                    let b = if i == last {
                        past(w[0], w[1], reach)
                    } else {
                        w[1]
                    };
                    square(a, b)
                })
                .collect();
            pieces.extend(kept[1..kept.len() - 1].iter().map(|&p| round(p, p)));
            pieces
        }
    }
}

impl TrackArc {
    /// The arc's pieces along its chords ([`TrackArc::points`] within
    /// `max_error_mm`), at its own width and cap.
    pub fn stroke_pieces(&self, max_error_mm: f64) -> Vec<StrokePiece> {
        stroke_pieces(&self.points(max_error_mm), self.width, self.end_cap)
    }
}

impl BoardGraphic {
    /// The cap the drawing is drawn with: its own for a line, Round for
    /// every other kind, which has no Ends row.
    pub fn drawn_end_cap(&self) -> EndCap {
        if self.kind() == Some(BoardGraphicKind::Line) {
            self.end_cap
        } else {
            EndCap::Round
        }
    }
}

fn round(a: Point, b: Point) -> StrokePiece {
    StrokePiece {
        a,
        b,
        is_round: true,
    }
}

fn square(a: Point, b: Point) -> StrokePiece {
    StrokePiece {
        a,
        b,
        is_round: false,
    }
}

/// `to` carried on by `reach` along the direction from `from`.
fn past(from: Point, to: Point, reach: f64) -> Point {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let length = dx.hypot(dy);
    if reach == 0.0 || length == 0.0 {
        return to;
    }
    Point::new(to.x + dx / length * reach, to.y + dy / length * reach)
}

#[cfg(test)]
#[path = "pcb_end_cap_tests.rs"]
mod tests;
