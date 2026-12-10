//! Marker geometry and style shared by the schematic ERC and the PCB DRC
//! markers: the error triangle, the warning diamond and the stroke and fill
//! proportions both draw them with.

/// Smallest marker radius drawn, mm.
pub(crate) const MIN_RADIUS_MM: f32 = 0.05;
/// Fill opacity relative to the marker's stroke colour.
pub(crate) const FILL_ALPHA_MUL: f32 = 0.28;
/// Outline width of the marker shape: radius share and floor, mm.
pub(crate) const SHAPE_STROKE_RATIO: f32 = 0.12;
pub(crate) const SHAPE_STROKE_MIN_MM: f32 = 0.03;
/// Width of the ring around the marker: radius share and floor, mm.
pub(crate) const RING_STROKE_RATIO: f32 = 0.18;
pub(crate) const RING_STROKE_MIN_MM: f32 = 0.04;

/// `radius_mm` raised to [`MIN_RADIUS_MM`].
pub(crate) fn radius(radius_mm: f32) -> f32 {
    radius_mm.max(MIN_RADIUS_MM)
}

/// An equilateral triangle, apex up, inscribed in the circle of `radius`.
pub(crate) fn error_triangle(center: [f32; 2], radius: f32) -> Vec<[f32; 2]> {
    let [cx, cy] = center;
    let half_width = radius * 0.866_025_4;
    vec![
        [cx, cy - radius],
        [cx + half_width, cy + radius * 0.5],
        [cx - half_width, cy + radius * 0.5],
    ]
}

/// A diamond with its corners on the circle of `radius`.
pub(crate) fn warning_diamond(center: [f32; 2], radius: f32) -> Vec<[f32; 2]> {
    let [cx, cy] = center;
    vec![
        [cx, cy - radius],
        [cx + radius, cy],
        [cx, cy + radius],
        [cx - radius, cy],
    ]
}

/// An axis-aligned square with its edges on the circle of `radius`.
pub(crate) fn info_square(center: [f32; 2], radius: f32) -> Vec<[f32; 2]> {
    let [cx, cy] = center;
    vec![
        [cx - radius, cy - radius],
        [cx + radius, cy - radius],
        [cx + radius, cy + radius],
        [cx - radius, cy + radius],
    ]
}
