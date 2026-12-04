//! The box a path's drawing fits in, in the path's own units: every end
//! point, every Bézier control point (a curve lies inside the hull of its
//! points, so the box may be a little loose, never too small) and points
//! sampled along each arc. Relative steps are followed from the current
//! point; an incomplete last step is ignored.

use std::f64::consts::TAU;

use crate::path_data::{Token, arity};

/// Points sampled along one arc; the box is within 0.3 % of its radius.
const ARC_SAMPLES: usize = 48;

/// An axis-aligned box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Extent {
    pub min_x: f64,
    pub max_x: f64,
    pub min_y: f64,
    pub max_y: f64,
}

impl Extent {
    fn point(x: f64, y: f64) -> Extent {
        Extent {
            min_x: x,
            max_x: x,
            min_y: y,
            max_y: y,
        }
    }
}

type Point = (f64, f64);

struct Walk {
    command: char,
    step: Vec<f64>,
    current: Point,
    start: Point,
    /// The last control point, for the reflected one of `S` and `T`.
    control: Option<(char, Point)>,
    extent: Option<Extent>,
}

/// The box of `tokens`; `None` when they place no point.
pub(crate) fn extent(tokens: &[Token]) -> Option<Extent> {
    let mut walk = Walk {
        command: 'M',
        step: Vec::with_capacity(7),
        current: (0.0, 0.0),
        start: (0.0, 0.0),
        control: None,
        extent: None,
    };
    for token in tokens {
        match *token {
            Token::Command(c) => {
                walk.command = c;
                walk.step.clear();
                if c.eq_ignore_ascii_case(&'z') {
                    walk.current = walk.start;
                    walk.control = None;
                }
            }
            Token::Number(value) => walk.step.push(value),
        }
        let needed = arity(walk.command);
        if needed > 0 && walk.step.len() == needed {
            walk.finish_step();
            walk.step.clear();
        }
    }
    walk.extent
}

impl Walk {
    fn add(&mut self, (x, y): Point) {
        let point = Extent::point(x, y);
        self.extent = Some(match self.extent {
            None => point,
            Some(e) => Extent {
                min_x: e.min_x.min(x),
                max_x: e.max_x.max(x),
                min_y: e.min_y.min(y),
                max_y: e.max_y.max(y),
            },
        });
    }

    fn absolute(&self, x: f64, y: f64) -> Point {
        if self.command.is_ascii_lowercase() {
            (self.current.0 + x, self.current.1 + y)
        } else {
            (x, y)
        }
    }

    /// The reflection of the last control point of a `kind` curve, else the
    /// current point.
    fn reflected(&self, kinds: &str) -> Point {
        match self.control {
            Some((kind, (x, y))) if kinds.contains(kind) => {
                (2.0 * self.current.0 - x, 2.0 * self.current.1 - y)
            }
            _ => self.current,
        }
    }

    fn finish_step(&mut self) {
        let s: [f64; 7] = std::array::from_fn(|i| self.step.get(i).copied().unwrap_or(0.0));
        let kind = self.command.to_ascii_uppercase();
        let (end, control) = match kind {
            'M' | 'L' => (self.absolute(s[0], s[1]), None),
            'H' => ((self.absolute(s[0], 0.0).0, self.current.1), None),
            'V' => ((self.current.0, self.absolute(0.0, s[0]).1), None),
            'C' => {
                let first = self.absolute(s[0], s[1]);
                let second = self.absolute(s[2], s[3]);
                self.add(first);
                (self.absolute(s[4], s[5]), Some(second))
            }
            'S' => {
                let first = self.reflected("CS");
                let second = self.absolute(s[0], s[1]);
                self.add(first);
                (self.absolute(s[2], s[3]), Some(second))
            }
            'Q' => {
                let control = self.absolute(s[0], s[1]);
                (self.absolute(s[2], s[3]), Some(control))
            }
            'T' => {
                let control = self.reflected("QT");
                (self.absolute(s[0], s[1]), Some(control))
            }
            _ => {
                let end = self.absolute(s[5], s[6]);
                self.add_arc(s, end);
                (end, None)
            }
        };
        if let Some(control) = control {
            self.add(control);
        }
        self.add(end);
        self.control = control.map(|point| (kind, point));
        self.current = end;
        if kind == 'M' {
            self.start = end;
        }
    }

    /// Points along an arc from the current point to `end` (SVG's
    /// endpoint-to-centre conversion, implementation notes F.6.5).
    fn add_arc(&mut self, s: [f64; 7], end: Point) {
        let (x1, y1) = self.current;
        let (x2, y2) = end;
        let (mut rx, mut ry) = (s[0].abs(), s[1].abs());
        let (large, sweep) = (s[3] != 0.0, s[4] != 0.0);
        let (sin, cos) = s[2].to_radians().sin_cos();
        let (dx, dy) = ((x1 - x2) / 2.0, (y1 - y2) / 2.0);
        let (xp, yp) = (cos * dx + sin * dy, -sin * dx + cos * dy);
        if rx == 0.0 || ry == 0.0 || (xp == 0.0 && yp == 0.0) {
            return;
        }
        let lambda = (xp * xp) / (rx * rx) + (yp * yp) / (ry * ry);
        if lambda > 1.0 {
            rx *= lambda.sqrt();
            ry *= lambda.sqrt();
        }
        let numerator = rx * rx * ry * ry - rx * rx * yp * yp - ry * ry * xp * xp;
        let denominator = rx * rx * yp * yp + ry * ry * xp * xp;
        let sign = if large == sweep { -1.0 } else { 1.0 };
        let coefficient = sign * (numerator / denominator).max(0.0).sqrt();
        let (cxp, cyp) = (coefficient * rx * yp / ry, -coefficient * ry * xp / rx);
        let centre = (
            cos * cxp - sin * cyp + (x1 + x2) / 2.0,
            sin * cxp + cos * cyp + (y1 + y2) / 2.0,
        );
        let angle = |ux: f64, uy: f64| uy.atan2(ux);
        let start = angle((xp - cxp) / rx, (yp - cyp) / ry);
        let mut sweep_angle = angle((-xp - cxp) / rx, (-yp - cyp) / ry) - start;
        if sweep && sweep_angle < 0.0 {
            sweep_angle += TAU;
        } else if !sweep && sweep_angle > 0.0 {
            sweep_angle -= TAU;
        }
        for i in 1..ARC_SAMPLES {
            let t = start + sweep_angle * i as f64 / ARC_SAMPLES as f64;
            let (ex, ey) = (rx * t.cos(), ry * t.sin());
            self.add((
                centre.0 + cos * ex - sin * ey,
                centre.1 + sin * ex + cos * ey,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path_data::tokens;

    fn reach(d: &str) -> Option<Extent> {
        tokens(d).and_then(|tokens| extent(&tokens))
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn lines_follow_relative_and_absolute_steps() {
        let e = reach("m 0 0 l 1 1 l 2 0 l -1 -3");
        assert_eq!(
            e,
            Some(Extent {
                min_x: 0.0,
                max_x: 3.0,
                min_y: -2.0,
                max_y: 1.0
            })
        );
        let e = reach("M 1 0 H 4 V 2 C 6 0 5 0 2 0");
        assert_eq!(e.map(|e| (e.max_x, e.max_y)), Some((6.0, 2.0)));
    }

    #[test]
    fn an_arc_reaches_past_its_end_points() {
        // A half circle of radius 1 from (0,0) to (2,0), sweep 1: it bulges
        // to y = -1 (y down in path units).
        let e = reach("m 0 0 a 1 1 0 0 1 2 0");
        assert!(e.is_some_and(|e| close(e.min_y, -1.0) && close(e.max_y, 0.0)));
        let e = reach("m 0 0 a 1 1 0 0 0 2 0");
        assert!(e.is_some_and(|e| close(e.max_y, 1.0) && close(e.min_y, 0.0)));
    }

    #[test]
    fn a_smooth_curve_uses_the_reflected_control() {
        let e = reach("M 0 0 Q 1 2 2 0 T 4 0");
        // T reflects (1,2) about (2,0) to (3,-2).
        assert!(e.is_some_and(|e| close(e.min_y, -2.0) && close(e.max_y, 2.0)));
    }

    #[test]
    fn an_empty_path_has_no_box() {
        assert_eq!(reach("m"), None);
    }
}
