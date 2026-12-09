// CLEAN ROOM DECLARATION
// This shader was written without reference to GPL-licensed software.
// Sources: wgpu/WGSL public docs.

// Mirrors `GlyphUniform`.
struct View {
    viewport_px: vec2<f32>,
    offset_px: vec2<f32>,
    scale_px_per_mm: f32,
    min_em_px: f32,
    max_em_px: f32,
    _pad: f32,
}

@group(0) @binding(0)
var<uniform> view: View;

// Mirrors `pipeline::glyph_mesh::REF_EM_PX`, the em of the mesh vertices.
const REF_EM_PX: f32 = 64.0;

struct VertexIn {
    @location(0) position: vec2<f32>,
    // Mirrors `GlyphInstance`.
    @location(1) anchor_mm: vec2<f32>,
    @location(2) pen_em: vec2<f32>,
    @location(3) cos_sin: vec2<f32>,
    @location(4) em_mm: f32,
    @location(5) color: vec4<f32>,
}

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
}

@vertex
fn vs_main(input: VertexIn) -> VertexOut {
    let em_px = clamp(input.em_mm * view.scale_px_per_mm, view.min_em_px, view.max_em_px);
    let local = (input.pen_em + input.position / REF_EM_PX) * em_px;
    let turn = input.cos_sin;
    let turned = vec2<f32>(
        local.x * turn.x - local.y * turn.y,
        local.x * turn.y + local.y * turn.x,
    );
    let px = input.anchor_mm * view.scale_px_per_mm + view.offset_px + turned;

    var out: VertexOut;
    out.color = input.color;
    // Off screen, and no area: a broken turn draws nothing. NaN fails both.
    out.clip_pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
    let unit = dot(turn, turn);
    if (unit > 0.5 && unit < 1.5) {
        let ndc = px / view.viewport_px * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
        out.clip_pos = vec4<f32>(ndc, 0.0, 1.0);
    }
    return out;
}

// Straight colour: blended by `ALPHA_BLENDING`, as the other 2D pipelines.
@fragment
fn fs_main(input: VertexOut) -> @location(0) vec4<f32> {
    return input.color;
}
