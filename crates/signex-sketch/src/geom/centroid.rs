//! Polygon centre of mass.

/// The centre of a polygon ring: the area-weighted shoelace centroid,
/// NOT a vertex mean. A ring can carry far more vertices on one side
/// than another (a tessellated arc side contributes ~16 points, a
/// straight side 2), and a vertex mean skews toward the densely
/// subdivided side. Falls back to the vertex mean when the signed area
/// is ~zero (a bowtie or other self-intersecting ring) and returns the
/// origin for an empty list.
pub fn polygon_centroid(vertices: &[[f64; 2]]) -> [f64; 2] {
    if vertices.is_empty() {
        return [0.0, 0.0];
    }
    let n = vertices.len();
    let mut area_x2 = 0.0;
    let mut cx = 0.0;
    let mut cy = 0.0;
    for i in 0..n {
        let [x0, y0] = vertices[i];
        let [x1, y1] = vertices[(i + 1) % n];
        let cross = x0 * y1 - x1 * y0;
        area_x2 += cross;
        cx += (x0 + x1) * cross;
        cy += (y0 + y1) * cross;
    }
    if area_x2.abs() < 1e-9 {
        return polygon_vertex_mean(vertices);
    }
    // 6 * signed_area == 6 * (area_x2 / 2) == 3 * area_x2.
    let area_x6 = area_x2 * 3.0;
    [cx / area_x6, cy / area_x6]
}

/// Plain vertex mean, [`polygon_centroid`]'s degenerate-ring fallback.
fn polygon_vertex_mean(vertices: &[[f64; 2]]) -> [f64; 2] {
    let n = vertices.len().max(1) as f64;
    let (sx, sy) = vertices
        .iter()
        .fold((0.0, 0.0), |(sx, sy), v| (sx + v[0], sy + v[1]));
    [sx / n, sy / n]
}
