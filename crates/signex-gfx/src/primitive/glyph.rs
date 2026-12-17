//! Glyph mesh primitive: one glyph of a rotated text (#3590).
//!
//! CLEAN ROOM DECLARATION
//! This module was written without reference to GPL-licensed software.
//! Sources: wgpu/WGSL public docs.

use crate::pipeline::glyph_mesh::ToleranceBucket;
use crate::pipeline::mesh::PixelRect;
use crate::primitive::text::TextSizePolicy;

/// One text: where it is anchored and how it looks. Its glyphs come beside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphText {
    /// World position the text turns around.
    pub anchor_mm: [f32; 2],
    /// Radians, clockwise on screen (y down), as [`super::text::TextItem::rotation`].
    pub rotation: f32,
    /// World em size, before the size policy's clamp.
    pub em_mm: f32,
    /// Straight (not premultiplied) RGBA, as every signex-gfx primitive.
    pub color: [f32; 4],
}

/// One glyph on the GPU. Mirrors the instance half of `glyph.wgsl`'s input.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GlyphInstance {
    pub anchor_mm: [f32; 2],
    /// The pen position from the anchor, along the unrotated text, in em.
    pub pen_em: [f32; 2],
    pub cos_sin: [f32; 2],
    pub em_mm: f32,
    pub color: [f32; 4],
    pub _pad: f32,
}

impl GlyphInstance {
    /// Vertex attributes, after the mesh position at location 0.
    pub(crate) const ATTRIBUTES: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
        1 => Float32x2,
        2 => Float32x2,
        3 => Float32x2,
        4 => Float32,
        5 => Float32x4,
    ];

    /// `None` when it cannot be drawn: something is not finite (a NaN angle
    /// reaches here, see [`super::text::text_route`]) or the em is not positive.
    pub fn new(text: &GlyphText, pen_em: [f32; 2]) -> Option<Self> {
        let (sin, cos) = text.rotation.sin_cos();
        let instance = Self {
            anchor_mm: text.anchor_mm,
            pen_em,
            cos_sin: [cos, sin],
            em_mm: text.em_mm,
            color: text.color,
            _pad: 0.0,
        };
        let numbers: &[f32] = bytemuck::cast_slice(std::slice::from_ref(&instance));
        (numbers.iter().all(|v| v.is_finite()) && text.em_mm > 0.0).then_some(instance)
    }
}

/// How one frame shows the texts. Everything is in **physical** pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphFrame {
    /// The widget, in the render target.
    pub bounds: PixelRect,
    /// The render target's size.
    pub target_px: [u32; 2],
    /// Pan: where world (0, 0) is, from the widget's top left corner.
    pub offset_px: [f32; 2],
    pub scale_px_per_mm: f32,
    /// The surface's size policy with both bounds already times the display
    /// scale. The schematic's is `TextSizePolicy::UNCLAMPED`.
    pub size: TextSizePolicy,
    /// The antialiasing preference: 4x MSAA, or single-sample.
    pub antialias: bool,
}

impl GlyphFrame {
    pub(crate) fn sizing(&self) -> GlyphSizing {
        GlyphSizing {
            scale_px_per_mm: self.scale_px_per_mm,
            min_em_px: self.size.min_px,
            // An infinite uniform is undefined in WGSL.
            max_em_px: self.size.max_px.min(f32::MAX),
        }
    }
}

/// The part of a [`GlyphFrame`] that a pan leaves alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GlyphSizing {
    pub scale_px_per_mm: f32,
    pub min_em_px: f32,
    pub max_em_px: f32,
}

impl GlyphSizing {
    /// The em on screen; `glyph.wgsl` computes the same.
    pub fn em_px(&self, em_mm: f32) -> f32 {
        (em_mm * self.scale_px_per_mm)
            .max(self.min_em_px)
            .min(self.max_em_px)
    }

    /// Whether the size policy changes this em.
    pub fn clamps(&self, em_mm: f32) -> bool {
        self.em_px(em_mm) != em_mm * self.scale_px_per_mm
    }

    /// `None` when nothing can be drawn at this size or zoom.
    pub fn bucket(&self, em_mm: f32) -> Option<ToleranceBucket> {
        let drawable = self.scale_px_per_mm.is_finite() && self.scale_px_per_mm > 0.0;
        drawable
            .then(|| ToleranceBucket::for_em_px(self.em_px(em_mm)))
            .flatten()
    }
}

/// All a pan changes. Mirrors the `View` block of `glyph.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GlyphUniform {
    pub viewport_px: [f32; 2],
    pub offset_px: [f32; 2],
    pub scale_px_per_mm: f32,
    pub min_em_px: f32,
    pub max_em_px: f32,
    pub _pad: f32,
}

impl GlyphUniform {
    pub fn new(frame: &GlyphFrame) -> Self {
        let sizing = frame.sizing();
        Self {
            viewport_px: [frame.bounds.width, frame.bounds.height],
            offset_px: frame.offset_px,
            scale_px_per_mm: sizing.scale_px_per_mm,
            min_em_px: sizing.min_em_px,
            max_em_px: sizing.max_em_px,
            _pad: 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::glyph_mesh::REF_EM_PX;
    use std::mem::offset_of;

    const FRAME: GlyphFrame = GlyphFrame {
        bounds: PixelRect {
            x: 30.0,
            y: 40.0,
            width: 200.0,
            height: 100.0,
        },
        target_px: [400, 300],
        offset_px: [20.0, 10.0],
        scale_px_per_mm: 5.0,
        size: TextSizePolicy::new(6.0, 64.0),
        antialias: false,
    };

    const TEXT: GlyphText = GlyphText {
        anchor_mm: [8.0, 4.0],
        rotation: 0.0,
        em_mm: 4.0,
        color: [0.1, 0.2, 0.3, 0.4],
    };

    /// `glyph.wgsl`'s vertex stage: widget pixels of a mesh vertex.
    fn vertex_px(instance: &GlyphInstance, view: &GlyphUniform, vertex: [f32; 2]) -> [f32; 2] {
        let em_px = (instance.em_mm * view.scale_px_per_mm)
            .max(view.min_em_px)
            .min(view.max_em_px);
        let local = [0, 1].map(|i| (instance.pen_em[i] + vertex[i] / REF_EM_PX) * em_px);
        let [cos, sin] = instance.cos_sin;
        let turned = [
            local[0] * cos - local[1] * sin,
            local[0] * sin + local[1] * cos,
        ];
        [0, 1].map(|i| instance.anchor_mm[i] * view.scale_px_per_mm + view.offset_px[i] + turned[i])
    }

    #[test]
    fn the_gpu_layouts_match_the_shader() {
        assert_eq!(size_of::<GlyphInstance>(), 48);
        let offsets = [
            (1, offset_of!(GlyphInstance, anchor_mm)),
            (2, offset_of!(GlyphInstance, pen_em)),
            (3, offset_of!(GlyphInstance, cos_sin)),
            (4, offset_of!(GlyphInstance, em_mm)),
            (5, offset_of!(GlyphInstance, color)),
        ];
        let attributes = GlyphInstance::ATTRIBUTES.map(|a| (a.shader_location, a.offset as usize));
        assert_eq!(attributes, offsets);

        // A WGSL uniform block: vec2, vec2, then four scalars.
        assert_eq!(size_of::<GlyphUniform>(), 32);
        assert_eq!(offset_of!(GlyphUniform, offset_px), 8);
        assert_eq!(offset_of!(GlyphUniform, scale_px_per_mm), 16);
        assert_eq!(offset_of!(GlyphUniform, max_em_px), 24);

        let reference = format!("const REF_EM_PX: f32 = {REF_EM_PX:?};");
        assert!(
            crate::shader::GLYPH_WGSL.contains(&reference),
            "{reference}"
        );
    }

    /// Translate to the anchor, then turn clockwise: what the canvas does.
    #[test]
    fn a_vertex_lands_where_the_canvas_puts_it_at_every_angle() {
        let view = GlyphUniform::new(&FRAME);
        // Anchor at (8 * 5 + 20, 4 * 5 + 10) px; the vertex is one em (20 px)
        // along the text and half an em (10 px) below its pen line.
        let pen_em = [0.75, 0.25];
        let vertex = [0.25 * REF_EM_PX, 0.25 * REF_EM_PX];
        let (sin37, cos37) = 37.0_f32.to_radians().sin_cos();
        for (degrees, expected) in [
            (0.0_f32, [80.0, 40.0]),
            (90.0, [50.0, 50.0]),
            (180.0, [40.0, 20.0]),
            (270.0, [70.0, 10.0]),
            (
                37.0,
                [
                    60.0 + 20.0 * cos37 - 10.0 * sin37,
                    30.0 + 20.0 * sin37 + 10.0 * cos37,
                ],
            ),
        ] {
            let text = GlyphText {
                rotation: degrees.to_radians(),
                ..TEXT
            };
            let instance = GlyphInstance::new(&text, pen_em).expect("drawable");
            let got = vertex_px(&instance, &view, vertex);
            assert!(
                (got[0] - expected[0]).abs() < 1e-3 && (got[1] - expected[1]).abs() < 1e-3,
                "{degrees} degrees: {got:?} against {expected:?}"
            );
        }
    }

    #[test]
    fn the_em_is_clamped_after_the_zoom_and_unclamped_stays_true() {
        let at = |scale_px_per_mm, size| {
            GlyphFrame {
                scale_px_per_mm,
                size,
                ..FRAME
            }
            .sizing()
        };
        let clamped = TextSizePolicy::new(6.0, 64.0);
        assert_eq!(at(1.0, clamped).em_px(4.0), 6.0);
        assert_eq!(at(5.0, clamped).em_px(4.0), 20.0);
        assert_eq!(at(50.0, clamped).em_px(4.0), 64.0);
        assert!(at(1.0, clamped).clamps(4.0));
        assert!(!at(5.0, clamped).clamps(4.0));

        // At a display scale of 2 both bounds and the zoom double, so the em
        // is twice the logical one: the canvas's clamp, then its scale.
        let hidpi = TextSizePolicy::new(12.0, 128.0);
        for scale in [1.0, 5.0, 50.0] {
            assert_eq!(
                at(scale * 2.0, hidpi).em_px(4.0),
                at(scale, clamped).em_px(4.0) * 2.0
            );
        }

        let free = at(50.0, TextSizePolicy::UNCLAMPED);
        assert_eq!(free.em_px(4.0), 200.0);
        assert!(!free.clamps(4.0));
        assert!(free.max_em_px.is_finite());
    }

    #[test]
    fn a_pan_changes_only_the_offset_of_the_uniform() {
        let before = GlyphUniform::new(&FRAME);
        let after = GlyphUniform::new(&GlyphFrame {
            offset_px: [-3.0, 7.5],
            ..FRAME
        });
        assert_eq!(
            after,
            GlyphUniform {
                offset_px: [-3.0, 7.5],
                ..before
            }
        );
    }

    #[test]
    fn what_is_not_finite_is_not_drawn() {
        assert!(GlyphInstance::new(&TEXT, [0.0; 2]).is_some());
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let texts = [
                GlyphText {
                    rotation: bad,
                    ..TEXT
                },
                GlyphText { em_mm: bad, ..TEXT },
                GlyphText {
                    anchor_mm: [0.0, bad],
                    ..TEXT
                },
                GlyphText {
                    color: [0.0, 0.0, bad, 1.0],
                    ..TEXT
                },
            ];
            for text in texts {
                assert_eq!(GlyphInstance::new(&text, [0.0; 2]), None, "{text:?}");
            }
            assert_eq!(GlyphInstance::new(&TEXT, [bad, 0.0]), None);
        }
        for em_mm in [0.0, -1.0] {
            let text = GlyphText { em_mm, ..TEXT };
            assert_eq!(GlyphInstance::new(&text, [0.0; 2]), None);
        }
        // The floor must not give a broken zoom a size.
        for scale_px_per_mm in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let frame = GlyphFrame {
                scale_px_per_mm,
                ..FRAME
            };
            assert_eq!(frame.sizing().bucket(4.0), None, "{scale_px_per_mm}");
        }
    }
}
