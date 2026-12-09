// CLEAN ROOM DECLARATION
// This shader was written without reference to GPL-licensed software.
// Sources: IPC-2612-1, IEEE 315, IEC 60617, wgpu/WGSL public docs.

struct Camera {
    view_proj: mat4x4<f32>,
    viewport: vec2<f32>,
    mm_per_px: f32,
    // Screen-space legibility floors, in pixels; 0.0 disables. Mirrors
    // `CameraUniform` — the two layouts must agree byte for byte.
    min_stroke_px: f32,
    min_radius_px: f32,
    // Three scalars, not a vec3: a `vec3<f32>` carries 16-byte alignment in
    // WGSL, which would push the struct to 112 bytes and mismatch the
    // 96-byte `CameraUniform`. wgpu rejects the bind group outright.
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
}

@group(0) @binding(0)
var<uniform> camera: Camera;

struct PolygonVertex {
    @location(0) position: vec2<f32>,
    @location(1) color: vec4<f32>,
    // Stroke corners only: the signed edge normal and half the stroke width
    // in world mm. Both are zero for fill vertices, which do not move.
    @location(2) extrude: vec2<f32>,
    @location(3) half_width: f32,
    // Stroke corners only: the miter vector for this end of the edge (signed
    // like `extrude`) and the length in world mm of the shorter of the two
    // edges that meet at this corner. Zero for fill vertices.
    @location(4) miter: vec2<f32>,
    @location(5) edge_len: f32,
    // 1.0 on the stroke of a ring with only horizontal and vertical edges.
    @location(6) rectilinear: f32,
    // Stroke corners only: the ring's bounding box in world mm, (min x,
    // min y, max x, max y), the same on every corner of the ring. Zero for
    // fill vertices.
    @location(7) ring_bounds: vec4<f32>,
};

// Whether the target has several samples per pixel (`pipeline::shader_options`).
override MULTISAMPLED: bool = false;

// A stroke this wide or wider, in pixels, is not snapped.
const SNAP_BELOW_PX: f32 = 4.0;
// So that what is on a pixel boundary goes the same way here as on the CPU,
// whatever the matrix does to its last bits.
const SNAP_BIAS_PX: f32 = 0.0078125;
// An extent under this, in pixels, is none: `AXIS_EPS` of the CPU canvas.
const AXIS_EPS_PX: f32 = 0.001;

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

// How far, in half-widths, a corner is from the ring's vertex; see `vs_main`.
fn corner_offset(input: PolygonVertex, half: f32) -> vec2<f32> {
    let w = clamp(2.0 - input.edge_len / max(half, 1e-9), 0.0, 1.0);
    return mix(input.extrude, input.miter, w);
}

// Whether the camera keeps world axes on screen axes: no turn, or a turn by a
// quarter (`ortho_turned`), mirrored or not. Only then is a ring with only
// horizontal and vertical edges such a ring on screen too, which is where
// the CPU canvas decides (`snap_outline` works on the device ring). The
// factors of such a turn are exactly 0 and 1 (`ViewRotation::from_degrees`).
fn keeps_axes() -> bool {
    let m = camera.view_proj;
    let straight = m[0].y == 0.0 && m[1].x == 0.0;
    let quarter = m[0].x == 0.0 && m[1].y == 0.0;
    return straight || quarter;
}

// A world point on screen, in pixels from the top left.
fn screen_px(position: vec2<f32>) -> vec2<f32> {
    let clip = camera.view_proj * vec4<f32>(position, 0.0, 1.0);
    return (clip.xy * vec2<f32>(0.5, -0.5) + 0.5) * camera.viewport;
}

// A world direction on screen, a world mm to a pixel: turned (and mirrored)
// as the camera turns the view.
fn screen_dir(v: vec2<f32>) -> vec2<f32> {
    let clip = camera.view_proj * vec4<f32>(v, 0.0, 0.0);
    return clip.xy * vec2<f32>(0.5, -0.5) * camera.viewport * camera.mm_per_px;
}

// Where the centre line through a world point lands on the pixel grid for a
// stroke `width` whole pixels wide: a pixel middle for an odd width, a pixel
// edge for an even one (`snap_centre` of the CPU canvas).
fn snapped_px(position: vec2<f32>, is_even: bool) -> vec2<f32> {
    let exact = screen_px(position) + SNAP_BIAS_PX;
    if (is_even) {
        return floor(exact + 0.5);
    }
    return floor(exact) + 0.5;
}

// Whether snapping would squeeze the ring to under a pixel across on an axis
// it has an extent on: `collapses` of the CPU canvas. A property of the ring,
// not of the corner, so all its corners snap or none does (#3714): a ring
// with a step under a pixel at one corner still snaps whole. Both extents are
// measured on screen, as the CPU measures them, so a turned view compares
// like with like.
fn ring_collapses(input: PolygonVertex, is_even: bool) -> bool {
    let lo = input.ring_bounds.xy;
    let hi = input.ring_bounds.zw;
    let exact = abs(screen_px(hi) - screen_px(lo));
    let snapped = abs(snapped_px(hi, is_even) - snapped_px(lo, is_even));
    return any((exact > vec2<f32>(AXIS_EPS_PX)) & (snapped < vec2<f32>(1.0)));
}

// A stroke corner on whole pixels: `snap_outline` of the CPU canvas
// (`scene_line_snap.rs`). Without it several samples would blur a thin
// outline, which the CPU canvas keeps sharp. `width` is in whole pixels.
// The corner's offset is a world direction, so it turns with the view.
fn snapped_corner(input: PolygonVertex, width: f32, is_even: bool) -> vec4<f32> {
    let clip = camera.view_proj * vec4<f32>(input.position, 0.0, 1.0);
    var px = snapped_px(input.position, is_even);
    let offset = corner_offset(input, 0.5 * width * camera.mm_per_px);
    px += screen_dir(offset) * 0.5 * width;
    return vec4<f32>((px / camera.viewport - 0.5) * vec2<f32>(2.0, -2.0), clip.zw);
}

@vertex
fn vs_main(input: PolygonVertex) -> VertexOut {
    var out: VertexOut;
    // The same screen-space floor `line.wgsl` applies: a stroke never renders
    // thinner than `min_stroke_px`, and a zero-width stroke becomes exactly
    // that hairline — the CPU replay's `stroke_px` rule.
    let min_half = 0.5 * camera.min_stroke_px * camera.mm_per_px;
    let half = max(input.half_width, min_half);
    // Edge rectangles leave a small notch at each outer corner, which is
    // invisible while the stroke is thin next to its edges. A stroke thicker
    // than its edge is long (a tiny circle's many short edges, an arc-lowered
    // zone corner, anything the pixel floor thickens) leaves real gaps instead.
    // Moving each corner to the miter point makes neighbouring edges share it
    // exactly. `edge_len` belongs to the corner (the shorter of its two edges),
    // so both quads that meet there compute the same `w` and land on the same
    // point. `w` runs 0 -> 1 as that edge shrinks from twice the half-width to
    // one, so the change is continuous in zoom, and a corner whose edges are
    // both at least twice the half-width is drawn exactly as before. Only at
    // `w == 1` (edge no longer than the half-width) do neighbours meet with no
    // gap and no overlap, so a translucent stroke blends once there. For
    // `0 < w < 1` the corner moves part way: a smaller outer notch remains and
    // the inside still overlaps, no worse than a plain rectangle.
    let world = input.position + corner_offset(input, half) * half;
    out.clip_pos = camera.view_proj * vec4<f32>(world, 0.0, 1.0);
    if (MULTISAMPLED && input.rectilinear > 0.5 && keeps_axes()) {
        let width_px = 2.0 * half / camera.mm_per_px;
        let width = max(floor(width_px + 0.5), 1.0);
        let is_even = width - 2.0 * floor(width * 0.5) < 0.5;
        // A ring that would snap to under a pixel across keeps its corners.
        if (width_px < SNAP_BELOW_PX && !ring_collapses(input, is_even)) {
            out.clip_pos = snapped_corner(input, width, is_even);
        }
    }
    out.color = input.color;
    return out;
}

@fragment
fn fs_main(input: VertexOut) -> @location(0) vec4<f32> {
    return input.color;
}
