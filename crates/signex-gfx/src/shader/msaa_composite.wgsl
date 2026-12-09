// CLEAN ROOM DECLARATION
// This shader was written without reference to GPL-licensed software.
// Sources: wgpu/WGSL public docs.

// Copies a resolved layer onto the target, texel for pixel. The layer holds
// premultiplied colour; the pipeline blends it as such.

struct Placement {
    // Where the layer's first texel is in the target, whole pixels.
    origin_px: vec2<f32>,
    _pad: vec2<f32>,
}

// Every layer's, and maybe larger than this one.
@group(0) @binding(0)
var layer: texture_2d<f32>;

// This layer's own.
@group(1) @binding(0)
var<uniform> placement: Placement;

// One triangle over the whole target; the scissor cuts it.
@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let texel = vec2<i32>(floor(at.xy - placement.origin_px));
    return textureLoad(layer, texel, 0);
}
