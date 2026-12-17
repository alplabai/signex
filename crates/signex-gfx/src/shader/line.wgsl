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
    // `CameraUniform::_pad[0]`: device pixels per logical pixel, for
    // `STYLE_SCREEN_WIDTH` lines; 0 counts as 1.
    // Three scalars, not a vec3: a `vec3<f32>` carries 16-byte alignment in
    // WGSL, which would push the struct to 112 bytes and mismatch the
    // 96-byte `CameraUniform`. wgpu rejects the bind group outright.
    device_px_per_logical_px: f32,
    _pad1: f32,
    _pad2: f32,
}

@group(0) @binding(0)
var<uniform> camera: Camera;

struct LineInstance {
    @location(0) p0: vec2<f32>,
    @location(1) p1: vec2<f32>,
    @location(2) width: f32,
    @location(3) color: vec4<f32>,
    @location(4) style: u32,
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec2<f32>,
    @location(1) p0: vec2<f32>,
    @location(2) p1: vec2<f32>,
    @location(3) half_width: f32,
    @location(4) color: vec4<f32>,
    @location(5) @interpolate(flat) style: u32,
};

// Whether the target has several samples per pixel (`pipeline::shader_options`).
// The edge is soft by itself, so such a target must not soften it again: the
// quad is then a pixel larger on each side, and a pixel is in or out as a whole,
// by its centre, as on a single-sample target.
override MULTISAMPLED: bool = false;

// Whether a pixel centre `depth` inside an edge is in. As in rasterization, a
// left or top edge has the centres on it. `inward` points in from the edge.
fn centre_is_in(depth: f32, inward: vec2<f32>) -> bool {
    let is_level = abs(inward.x) < 0.000001;
    // A slanted edge has hardly a centre on it, and a margin would only take or
    // drop pixels that the rasterizer does not.
    let tie = select(0.0, camera.mm_per_px / 256.0, is_level || abs(inward.y) < 0.000001);
    let has_ties = (is_level && inward.y > 0.0) || (!is_level && inward.x > 0.0);
    return depth > select(tie, -tie, has_ties);
}

fn centre_is_in_quad(input: VertexOut) -> bool {
    let ba = input.p1 - input.p0;
    let len = max(length(ba), 0.000001);
    let dir = ba / len;
    let normal = vec2<f32>(-dir.y, dir.x);
    let rel = input.world_pos - input.p0;
    let along = dot(rel, dir);
    let across = dot(rel, normal);
    let hw = input.half_width;
    return centre_is_in(along + hw, dir)
        && centre_is_in(len + hw - along, -dir)
        && centre_is_in(across + hw, normal)
        && centre_is_in(hw - across, -normal);
}

// Low `style` bit selects the dash pattern — mirrors `LineSegment::STYLE_DASHED`
// (`crates/signex-gfx/src/primitive/line.rs`).
const STYLE_DASHED: u32 = 1u;
// Bit 1 selects the dotted pattern - mirrors `LineSegment::STYLE_DOTTED`.
const STYLE_DOTTED: u32 = 2u;
// Bit 2 ends the segment square at its points - mirrors
// `LineSegment::STYLE_FLAT_ENDS`.
const STYLE_FLAT_ENDS: u32 = 4u;
// Bit 3 gives the width in logical screen pixels - mirrors
// `LineSegment::STYLE_SCREEN_WIDTH`.
const STYLE_SCREEN_WIDTH: u32 = 8u;

fn sdf_segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let denom = max(dot(ba, ba), 0.000001);
    let t = clamp(dot(pa, ba) / denom, 0.0, 1.0);
    return length(pa - ba * t);
}

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, inst: LineInstance) -> VertexOut {
    let dir_raw = inst.p1 - inst.p0;
    let dir_len = max(length(dir_raw), 0.000001);
    let dir = dir_raw / dir_len;
    let normal = vec2<f32>(-dir.y, dir.x);
    // Legibility floor, matching what the CPU replays apply in screen space: a
    // stroke never renders thinner than `min_stroke_px` pixels, so hairlines
    // stay visible zoomed out instead of fading to sub-pixel coverage.
    // `mm_per_px` converts that pixel floor into the world units this instance
    // is expressed in. `0.0` leaves the width untouched.
    let min_width = camera.min_stroke_px * camera.mm_per_px;
    let device_scale = select(camera.device_px_per_logical_px, 1.0, camera.device_px_per_logical_px <= 0.0);
    let screen_width = inst.width * device_scale * camera.mm_per_px;
    let width = select(inst.width, screen_width, (inst.style & STYLE_SCREEN_WIDTH) != 0u);
    let hw = max(width, min_width) * 0.5;
    var reach = hw;
    if (MULTISAMPLED) {
        reach += camera.mm_per_px;
    }
    let ext = dir * reach;

    let c0 = inst.p0 - ext + normal * reach;
    let c1 = inst.p0 - ext - normal * reach;
    let c2 = inst.p1 + ext + normal * reach;
    let c3 = inst.p1 + ext - normal * reach;

    var world = c2;
    switch (vi) {
        case 0u: {
            world = c0;
        }
        case 1u: {
            world = c1;
        }
        case 2u: {
            world = c2;
        }
        case 3u: {
            world = c1;
        }
        case 4u: {
            world = c3;
        }
        default: {
            world = c2;
        }
    }

    var out: VertexOut;
    out.clip_pos = camera.view_proj * vec4<f32>(world, 0.0, 1.0);
    out.world_pos = world;
    out.p0 = inst.p0;
    out.p1 = inst.p1;
    out.half_width = hw;
    out.color = inst.color;
    out.style = inst.style;
    return out;
}

@fragment
fn fs_main(input: VertexOut) -> @location(0) vec4<f32> {
    let edge_soft = camera.mm_per_px * 0.4;
    let d = sdf_segment(input.world_pos, input.p0, input.p1);
    var alpha = 1.0 - smoothstep(input.half_width - edge_soft, input.half_width + edge_soft, d);

    // A flat-ended segment is its rectangle: cut square at p0 and p1, no
    // half circle past them (a Square or Flat track end, #2575).
    if ((input.style & STYLE_FLAT_ENDS) != 0u) {
        let ba = input.p1 - input.p0;
        let len = length(ba);
        if (len > 0.000001) {
            let dir = ba / len;
            let rel = input.world_pos - input.p0;
            let along = dot(rel, dir);
            let across = abs(dot(rel, vec2<f32>(-dir.y, dir.x)));
            let past = max(-along, along - len);
            alpha = (1.0 - smoothstep(input.half_width - edge_soft, input.half_width + edge_soft, across))
                * (1.0 - smoothstep(-edge_soft, edge_soft, past));
        } else {
            alpha = 0.0;
        }
    }

    // Mark/gap lengths in screen px, mirroring `LineSegment::pattern_px`
    // (dashed wins over dotted). Converted to world mm via `camera.mm_per_px`
    // so the pattern reads the same at any zoom, matching the CPU replay.
    // The literals are pinned to `LineSegment::DASH_PX` and friends by
    // `the_shader_pattern_literals_match_the_constants`.
    var mark_px = 0.0;
    var gap_px = 0.0;
    if ((input.style & STYLE_DASHED) != 0u) {
        mark_px = 8.0;
        gap_px = 5.0;
    } else if ((input.style & STYLE_DOTTED) != 0u) {
        mark_px = 2.0;
        gap_px = 4.0;
    }
    if (mark_px > 0.0) {
        let dir = normalize(input.p1 - input.p0);
        let along_mm = dot(input.world_pos - input.p0, dir);
        let dash_mm = mark_px * camera.mm_per_px;
        let period_mm = (mark_px + gap_px) * camera.mm_per_px;
        let pos_in_period = along_mm - period_mm * floor(along_mm / period_mm);
        if (pos_in_period > dash_mm) {
            alpha = 0.0;
        }
    }

    if (MULTISAMPLED && !centre_is_in_quad(input)) {
        alpha = 0.0;
    }

    return vec4<f32>(input.color.rgb, input.color.a * alpha);
}
