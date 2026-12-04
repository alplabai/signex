//! How far one edge-pan tick moves the view for a pointer at or past a
//! canvas edge (#2872, #3496). Pure maths in canvas pixels; the rule is in
//! docs/DECISIONS.md, 2026-12-03.

use super::EdgePointer;

/// Pointer distance past an edge, in logical pixels, at which the pan
/// reaches [`PAST_EDGE_CAP`] (Caner, 2026-12-03): 4x at 200 px, 2.5x at 100.
pub const PAST_EDGE_RAMP_PX: f32 = 200.0;
/// The fastest pan, as a multiple of the speed at the edge.
pub const PAST_EDGE_CAP: f32 = 4.0;

/// The speed `past` pixels beyond an edge: `edge_speed` at the edge,
/// growing linearly to [`PAST_EDGE_CAP`] times it at [`PAST_EDGE_RAMP_PX`]
/// and held there.
pub fn past_edge_speed(past: f32, edge_speed: f32) -> f32 {
    let past = past.max(0.0);
    let gain = 1.0 + (PAST_EDGE_CAP - 1.0) * past / PAST_EDGE_RAMP_PX;
    edge_speed * gain.min(PAST_EDGE_CAP)
}

/// The signed step on one axis for the pointer at `pos` on a canvas `len`
/// long: inside, `edge_speed` at the edge falling to nothing at the band's
/// inner side; past the edge, [`past_edge_speed`]. Positive is toward the
/// far edge (right or down).
pub fn axis_step(pos: f32, len: f32, band: f32, edge_speed: f32) -> f32 {
    if !pos.is_finite() {
        return 0.0;
    }
    if pos < 0.0 {
        return -past_edge_speed(-pos, edge_speed);
    }
    if pos > len {
        return past_edge_speed(pos - len, edge_speed);
    }
    let depth = ((band - pos.min(len - pos)) / band).clamp(0.0, 1.0);
    if pos < len / 2.0 {
        -depth * edge_speed
    } else {
        depth * edge_speed
    }
}

/// The pan one tick owes for `pointer`, in canvas pixels toward the edge it
/// is near or past (positive x: the right edge). `None` with the pointer
/// away from every edge, or on a canvas too small to have a band.
pub fn edge_step(pointer: EdgePointer, band: f32, edge_speed: f32) -> Option<(f32, f32)> {
    let EdgePointer { at, size } = pointer;
    let usable = band.is_finite() && edge_speed.is_finite() && band > 0.0 && edge_speed > 0.0;
    if !usable || size.width <= band * 2.0 || size.height <= band * 2.0 {
        return None;
    }
    let step = (
        axis_step(at.x, size.width, band, edge_speed),
        axis_step(at.y, size.height, band, edge_speed),
    );
    (step != (0.0, 0.0)).then_some(step)
}

#[cfg(test)]
mod tests {
    use iced::{Point, Size};

    use super::*;

    const SIZE: Size = Size {
        width: 800.0,
        height: 600.0,
    };
    const BAND: f32 = 24.0;
    const EDGE: f32 = 12.0;

    fn at(x: f32, y: f32) -> EdgePointer {
        EdgePointer {
            at: Point::new(x, y),
            size: SIZE,
        }
    }

    fn step_x(x: f32) -> f32 {
        edge_step(at(x, 300.0), BAND, EDGE).map_or(0.0, |(x, _)| x)
    }

    #[test]
    fn the_band_steps_toward_its_edge_faster_nearer_it() {
        let (near, _) = edge_step(at(799.0, 300.0), BAND, EDGE).expect("in the right band");
        let (far, _) = edge_step(at(780.0, 300.0), BAND, EDGE).expect("in the right band");
        assert!(near > far && far > 0.0, "{near} vs {far}");
        let (left, _) = edge_step(at(1.0, 300.0), BAND, EDGE).expect("in the left band");
        assert!(left < 0.0);
        let (_, down) = edge_step(at(400.0, 599.0), BAND, EDGE).expect("in the bottom band");
        assert!(down > 0.0);
    }

    #[test]
    fn the_middle_and_a_tiny_canvas_have_no_step() {
        assert_eq!(edge_step(at(400.0, 300.0), BAND, EDGE), None);
        let tiny = EdgePointer {
            at: Point::new(1.0, 1.0),
            size: Size::new(40.0, 40.0),
        };
        assert_eq!(edge_step(tiny, BAND, EDGE), None);
    }

    /// #3496: 200 px past the edge pans faster than 20 px past, and both
    /// faster than at the edge. Caner (2026-12-03): 4x at 200 px, 2.5x at
    /// 100 px.
    #[test]
    fn further_past_the_edge_pans_faster() {
        let edge = step_x(800.0);
        let near = step_x(820.0);
        let half = step_x(900.0);
        let far = step_x(1000.0);
        assert!((edge - EDGE).abs() < 1e-4, "the edge speed: {edge}");
        assert!(
            far > half && half > near && near > edge,
            "{far} > {half} > {near} > {edge}"
        );
        assert!(
            (half - 2.5 * EDGE).abs() < 1e-4,
            "100 px past is 2.5 times: {half}"
        );
        assert!(
            (far - 4.0 * EDGE).abs() < 1e-4,
            "200 px past is four times: {far}"
        );
        let left = step_x(-200.0);
        assert!(
            (left + 4.0 * EDGE).abs() < 1e-4,
            "the left edge mirrors: {left}"
        );
    }

    #[test]
    fn the_speed_grows_monotonically_from_the_band_out_past_the_edge() {
        let mut last = 0.0_f32;
        for x in (400..=2_400).map(|x| x as f32) {
            let speed = step_x(x);
            assert!(speed >= last, "{speed} < {last} at x = {x}");
            last = speed;
        }
        let mut last = 0.0_f32;
        for x in (-2_000..=400).rev().map(|x| x as f32) {
            let speed = -step_x(x);
            assert!(speed >= last, "{speed} < {last} at x = {x}");
            last = speed;
        }
    }

    /// No jump at the edge: a step `dx` past it changes the speed by no more
    /// than the ramp's slope times `dx`, for ever smaller `dx`.
    #[test]
    fn the_speed_is_continuous_at_the_edge() {
        let slope = EDGE * (PAST_EDGE_CAP - 1.0) / PAST_EDGE_RAMP_PX;
        for dx in [0.1_f32, 0.01, 0.001] {
            for (inside, outside) in [(800.0, 800.0 + dx), (0.0, -dx)] {
                let jump = (step_x(inside) - step_x(outside)).abs();
                let bound = slope * dx + 1e-4;
                assert!(
                    jump <= bound,
                    "a jump of {jump} at {inside}, {dx} px out (bound {bound})"
                );
            }
        }
    }

    #[test]
    fn the_speed_is_capped() {
        let cap = EDGE * PAST_EDGE_CAP;
        for past in [200.0, 600.0, 1_000.0, 100_000.0, f32::MAX] {
            let speed = past_edge_speed(past, EDGE);
            assert!(speed <= cap + 1e-4, "{speed} over the cap at {past}");
        }
        assert!(
            (step_x(800.0 + PAST_EDGE_RAMP_PX) - cap).abs() < 1e-4,
            "the cap is reached at the ramp's end"
        );
        assert!(
            step_x(800.0 + PAST_EDGE_RAMP_PX - 1.0) < cap,
            "and not before it"
        );
        assert!((step_x(-10_000.0) + cap).abs() < 1e-4);
    }

    #[test]
    fn a_pointer_past_a_corner_pans_both_ways() {
        let (x, y) = edge_step(at(900.0, -50.0), BAND, EDGE).expect("past the corner");
        assert!(x > EDGE && y < -EDGE, "({x}, {y})");
    }

    #[test]
    fn a_pointer_that_is_not_a_number_does_not_pan() {
        assert_eq!(edge_step(at(f32::NAN, 300.0), BAND, EDGE), None);
    }
}
