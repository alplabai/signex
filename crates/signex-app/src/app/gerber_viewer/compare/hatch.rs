//! The hatch of a board keep-out on the canvas (mockup row 193d): 45°
//! lines, `spacing` pixels apart along the x axis, cut to the inside of the
//! ring by the even-odd rule, so a ring of any shape is hatched without a
//! clip. Only the lines that cross the frame (from the origin to its size)
//! are walked, so a keep-out zoomed far past the view costs no more than
//! one that fits it.

use iced::{Point, Size};

/// The pieces of the lines `x + y = c` that lie inside `ring`, for the
/// lines that cross `frame`. The lines keep their phase from the ring, so
/// a pan does not slide the hatch along the keep-out.
pub(super) fn hatch(ring: &[Point], spacing: f32, frame: Size) -> Vec<(Point, Point)> {
    if ring.len() < 3 || spacing <= 0.0 {
        return Vec::new();
    }
    let along = |p: &Point| p.x + p.y;
    let low = ring.iter().map(along).fold(f32::INFINITY, f32::min);
    let high = ring
        .iter()
        .map(along)
        .fold(f32::NEG_INFINITY, f32::max)
        .min(frame.width + frame.height);
    if !low.is_finite() || !high.is_finite() {
        return Vec::new();
    }
    let first = low + spacing / 2.0;
    let skipped = (-first / spacing).ceil().max(0.0);
    let mut pieces = Vec::new();
    let mut c = first + skipped * spacing;
    while c < high {
        let mut crossings: Vec<Point> = ring
            .iter()
            .zip(ring.iter().cycle().skip(1))
            .filter_map(|(p, q)| crossing(*p, *q, c))
            .collect();
        crossings.sort_by(|a, b| a.x.total_cmp(&b.x));
        pieces.extend(
            crossings
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| (pair[0], pair[1])),
        );
        c += spacing;
    }
    pieces
}

/// Where the edge `p`–`q` crosses `x + y = c`, counting its start and not
/// its end, so a vertex on the line is crossed once.
fn crossing(p: Point, q: Point, c: f32) -> Option<Point> {
    let (u, v) = (p.x + p.y, q.x + q.y);
    if (u <= c) == (v <= c) {
        return None;
    }
    let t = (c - u) / (v - u);
    Some(Point::new(p.x + t * (q.x - p.x), p.y + t * (q.y - p.y)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_is_hatched_inside_its_edges() {
        let square = [
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 10.0),
            Point::new(0.0, 10.0),
        ];
        let pieces = hatch(&square, 2.0, FRAME);
        assert_eq!(pieces.len(), 10, "{pieces:?}");
        for (a, b) in pieces {
            for p in [a, b] {
                assert!((-1e-3..=10.001).contains(&p.x) && (-1e-3..=10.001).contains(&p.y));
            }
            assert!((a.x + a.y - (b.x + b.y)).abs() < 1e-3, "one 45° line");
        }
    }

    #[test]
    fn too_few_points_or_no_spacing_hatch_nothing() {
        let line = [Point::new(0.0, 0.0), Point::new(5.0, 5.0)];
        assert!(hatch(&line, 1.0, FRAME).is_empty());
        let square = [
            Point::new(0.0, 0.0),
            Point::new(1.0, 0.0),
            Point::new(1.0, 1.0),
        ];
        assert!(hatch(&square, 0.0, FRAME).is_empty());
    }

    /// A keep-out zoomed millions of pixels past the view walks only the
    /// lines that cross the view, still one spacing apart.
    #[test]
    fn a_ring_far_larger_than_the_frame_walks_only_the_frame() {
        let reach = 2.0e6;
        let ring = [
            Point::new(-reach, -reach),
            Point::new(reach, -reach),
            Point::new(reach, reach),
            Point::new(-reach, reach),
        ];
        let frame = Size::new(800.0, 600.0);
        let spacing = 10.0;
        let pieces = hatch(&ring, spacing, frame);
        // One piece per line across the frame's 1400 px of x + y: no more,
        // and no gap.
        let across = frame.width + frame.height;
        let lines = (across / spacing).ceil() as usize;
        assert!(
            (lines - 1..=lines + 1).contains(&pieces.len()),
            "{}",
            pieces.len()
        );
        // f32 at two million pixels is good to a fraction of a pixel.
        let at: Vec<f32> = pieces.iter().map(|(a, _)| a.x + a.y).collect();
        assert!(
            at.iter().all(|c| (-1.0..=across + 1.0).contains(c)),
            "{at:?}"
        );
        for pair in at.windows(2) {
            assert!((pair[1] - pair[0] - spacing).abs() < 1.0, "{pair:?}");
        }
    }

    /// A frame far from a small ring hatches nothing.
    #[test]
    fn a_ring_past_the_frame_hatches_nothing() {
        let square = [
            Point::new(-50.0, -50.0),
            Point::new(-40.0, -50.0),
            Point::new(-40.0, -40.0),
            Point::new(-50.0, -40.0),
        ];
        assert!(hatch(&square, 2.0, FRAME).is_empty());
    }

    const FRAME: Size = Size::new(100.0, 100.0);
}
