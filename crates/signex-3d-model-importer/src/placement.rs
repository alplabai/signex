//! Where a model's point sits in the footprint's frame: shared by the 3D
//! view, which draws it there, and DRC, which measures it there (#2939).

/// A point `p` of a model's mesh in the footprint's frame (mm, y down the
/// board, z up from the face the part stands on): turned about the model's
/// x, then y, then z axis by `rotation_deg`, then moved by `offset_mm`.
pub fn point_on_footprint(rotation_deg: [f64; 3], offset_mm: [f64; 3], p: [f32; 3]) -> [f64; 3] {
    let [rx, ry, rz] = rotation_deg.map(f64::to_radians);
    let p = turn_xyz(
        [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])],
        rx,
        ry,
        rz,
    );
    // The model's y points up the board; the footprint frame's y points
    // down it.
    [
        p[0] + offset_mm[0],
        -(p[1] + offset_mm[1]),
        p[2] + offset_mm[2],
    ]
}

/// `p` turned about x by `rx`, then y by `ry`, then z by `rz` (radians,
/// counter-clockwise looking down each axis).
fn turn_xyz(p: [f64; 3], rx: f64, ry: f64, rz: f64) -> [f64; 3] {
    let (s, c) = rx.sin_cos();
    let p = [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c];
    let (s, c) = ry.sin_cos();
    let p = [p[0] * c + p[2] * s, p[1], -p[0] * s + p[2] * c];
    let (s, c) = rz.sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_offset_moves_the_point_and_y_points_down_the_board() {
        assert_eq!(
            point_on_footprint([0.0; 3], [0.5, 0.5, 1.0], [1.0, 2.0, 3.0]),
            [1.5, -2.5, 4.0]
        );
    }

    #[test]
    fn a_quarter_turn_about_z_takes_x_to_y() {
        let [x, y, z] = point_on_footprint([0.0, 0.0, 90.0], [0.0; 3], [1.0, 0.0, 0.0]);
        assert!(x.abs() < 1e-9 && (y + 1.0).abs() < 1e-9 && z == 0.0);
    }
}
