//! Rotated schematic text on the GPU: the shader program and primitive over
//! [`GlyphPipeline`] (#3590).
//!
//! **Each text is drawn once.** [`GlyphMount::split`] decides for a scene which
//! texts the glyph primitive draws and which the canvas does. The canvas layer
//! of the mount asks the same `GlyphMount` with the same scene, generation and
//! options, so both get one decision, not two that have to agree.
#![allow(dead_code, reason = "#3590: the next unit mounts it")]

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use iced::advanced::graphics::geometry::GlyphKey;
use iced::advanced::graphics::text::Version;
use iced::wgpu;
use iced::widget::shader::{self, Viewport};
use iced::{Rectangle, mouse};
use signex_gfx::pipeline::glyph::{GlyphPipeline, GlyphStage};
use signex_gfx::pipeline::mesh::PixelRect;
use signex_gfx::primitive::glyph::{GlyphFrame, GlyphText};
use signex_gfx::primitive::text::{
    GlyphMeshDrawer, TextItem, TextRoute, TextSizePolicy, text_px_in,
};
use signex_gfx::scene::Scene;

use crate::app::Message;
use crate::canvas::glyph_layout::{GlyphLayouts, LaidGlyph, TextLayout};
use crate::renderer_scene_canvas::SceneDrawOptions;
use crate::renderer_scene_canvas::rotated_text::text_route;
use crate::scene_generation::next_scene_generation;
use crate::schematic_runtime::{ScreenTransform, schematic_draw_options};

/// Two scales closer than this are one view, as for the scene cache and the
/// retained text layer (`SceneInputs::same_but_pan`): a layer they keep must
/// not meet a new decision.
const SAME_SCALE: f32 = 0.0001;

/// What of the options a text's route depends on.
#[derive(Debug, Clone, Copy)]
struct RouteView {
    scale_px_per_mm: f32,
    device_px_per_logical_px: f32,
    size: TextSizePolicy,
}

impl RouteView {
    fn of(options: SceneDrawOptions) -> Self {
        Self {
            scale_px_per_mm: options.scale_px_per_mm,
            device_px_per_logical_px: options.device_px_per_logical_px,
            size: TextSizePolicy::new(options.text_min_px, options.text_max_px),
        }
    }

    fn is_same(&self, other: &Self) -> bool {
        (self.scale_px_per_mm - other.scale_px_per_mm).abs() < SAME_SCALE
            && self.device_px_per_logical_px == other.device_px_per_logical_px
            && self.size == other.size
    }
}

/// One text the glyph primitive draws.
#[derive(Debug)]
struct MeshText {
    text: GlyphText,
    glyphs: Arc<[LaidGlyph]>,
}

impl MeshText {
    fn new(text: &TextItem, glyphs: Arc<[LaidGlyph]>) -> Self {
        // At one pixel per mm the em in pixels is the em in mm.
        let em_mm = text_px_in(
            text.size_mm,
            1.0,
            TextSizePolicy::UNCLAMPED,
            text.family.as_deref(),
        );
        Self {
            text: GlyphText {
                anchor_mm: text.position,
                rotation: text.rotation,
                em_mm,
                color: text.color,
            },
            glyphs,
        }
    }
}

/// Who draws each text of one scene in one view.
#[derive(Debug)]
pub(crate) struct TextSplit {
    /// Names `meshes`, process-wide.
    revision: u64,
    /// In scene order.
    meshes: Arc<[MeshText]>,
    /// By index into the scene's texts.
    routes: Vec<TextRoute>,
}

impl TextSplit {
    /// Whether the canvas draws the scene's text `index`.
    pub(crate) fn canvas_draws(&self, index: usize) -> bool {
        self.routes
            .get(index)
            .is_some_and(|route| route.canvas_draws(GlyphMeshDrawer::Gpu))
    }

    /// Whether the glyph primitive draws the same texts of one scene in both.
    fn same_meshes(&self, routes: &[TextRoute]) -> bool {
        let is_mesh = |route: &TextRoute| *route == TextRoute::GlyphMesh;
        self.routes
            .iter()
            .map(is_mesh)
            .eq(routes.iter().map(is_mesh))
    }
}

/// The last split, and what it was decided from.
struct Decision {
    generation: Option<u64>,
    fonts: Version,
    view: RouteView,
    /// By index into the scene's texts, so that a zoom lays nothing out again.
    layouts: Vec<Option<TextLayout>>,
    split: Arc<TextSplit>,
}

impl Decision {
    fn is_of(&self, generation: Option<u64>, fonts: Version) -> bool {
        generation.is_some() && self.generation == generation && self.fonts == fonts
    }
}

/// The state of one mounted glyph primitive, kept with the canvas it is on.
pub(crate) struct GlyphMount {
    pipeline_key: u64,
    layouts: GlyphLayouts,
    decision: Option<Decision>,
}

impl Default for GlyphMount {
    fn default() -> Self {
        Self {
            pipeline_key: 0,
            layouts: GlyphLayouts::default(),
            decision: None,
        }
    }
}

impl GlyphMount {
    /// Who draws which text of `scene`, whose generation comes from
    /// [`next_scene_generation`] (`None`: not cached, a new scene every time).
    /// Call it while a widget draws: it may lay text out, see
    /// [`crate::canvas::glyph_layout`].
    pub(crate) fn split(
        &mut self,
        scene: &Scene,
        generation: Option<u64>,
        options: SceneDrawOptions,
    ) -> Arc<TextSplit> {
        let fonts = iced::advanced::graphics::text::font_system()
            .read()
            .expect("iced font system poisoned")
            .version();
        self.split_with(fonts, scene, generation, options)
    }

    fn split_with(
        &mut self,
        _fonts: Version,
        _scene: &Scene,
        _generation: Option<u64>,
        _options: SceneDrawOptions,
    ) -> Arc<TextSplit> {
        Arc::new(TextSplit {
            revision: 0,
            meshes: Arc::from([]),
            routes: Vec::new(),
        })
    }

    /// One frame of the mount: the texts of `scene` it draws at `transform`.
    /// The canvas layer must be drawn for the same scene and transform.
    pub(crate) fn primitive(
        &mut self,
        scene: &Scene,
        generation: Option<u64>,
        transform: &ScreenTransform,
        antialias: bool,
    ) -> GlyphPrimitive {
        let options = schematic_draw_options(transform);
        let split = self.split(scene, generation, options);
        GlyphPrimitive {
            pipeline_key: self.pipeline_key,
            revision: split.revision,
            meshes: Arc::clone(&split.meshes),
            offset_px: [transform.offset_x, transform.offset_y],
            scale_px_per_mm: transform.scale,
            size: TextSizePolicy::new(options.text_min_px, options.text_max_px),
            antialias,
        }
    }
}

/// [`GlyphPipeline`] as iced stores it, one per [`GlyphMount`].
pub(crate) struct SchematicGlyphPipeline(GlyphPipeline<GlyphKey>);

impl shader::Pipeline for SchematicGlyphPipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self(GlyphPipeline::new(device, format))
    }
}

/// The rotated texts of one frame. Holds all the pipeline needs, outlines
/// included: iced may drop an idle pipeline and make it again.
#[derive(Debug)]
pub(crate) struct GlyphPrimitive {
    pipeline_key: u64,
    revision: u64,
    meshes: Arc<[MeshText]>,
    /// Logical pixels, like everything here.
    offset_px: [f32; 2],
    scale_px_per_mm: f32,
    size: TextSizePolicy,
    antialias: bool,
}

impl GlyphPrimitive {
    /// The frame in physical pixels: `bounds` is logical, `dpi` the target's.
    fn frame(&self, _bounds: &Rectangle, _dpi: f32, target_px: [u32; 2]) -> GlyphFrame {
        GlyphFrame {
            bounds: PixelRect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            },
            target_px,
            offset_px: self.offset_px,
            scale_px_per_mm: self.scale_px_per_mm,
            size: self.size,
            antialias: self.antialias,
        }
    }

    fn stage(&self, stage: &mut GlyphStage<GlyphKey>) {
        for mesh in self.meshes.iter() {
            let glyphs: Vec<_> = mesh
                .glyphs
                .iter()
                .map(|glyph| {
                    let id = stage.intern(&glyph.key, || Arc::clone(&glyph.outline));
                    (id, glyph.pen_em)
                })
                .collect();
            stage.push(&mesh.text, glyphs);
        }
    }
}

impl shader::Primitive for GlyphPrimitive {
    type Pipeline = SchematicGlyphPipeline;

    fn pipeline_key(&self) -> u64 {
        self.pipeline_key
    }

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let target_px = [viewport.physical_width(), viewport.physical_height()];
        let frame = self.frame(bounds, viewport.scale_factor(), target_px);
        pipeline
            .0
            .prepare(device, queue, &frame, self.revision, |stage| {
                self.stage(stage);
            });
    }

    fn draw(&self, pipeline: &Self::Pipeline, render_pass: &mut wgpu::RenderPass<'_>) -> bool {
        pipeline.0.draw(render_pass)
    }

    fn render(
        &self,
        pipeline: &Self::Pipeline,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip_bounds: &Rectangle<u32>,
    ) {
        let clip = [
            clip_bounds.x,
            clip_bounds.y,
            clip_bounds.width,
            clip_bounds.height,
        ];
        pipeline.0.render(encoder, target, clip);
    }
}

/// The shader program: `F` makes the frame's primitive for the widget's
/// bounds, which only `draw` knows. No `update`: it never takes an event.
pub(crate) struct GlyphProgram<F>(pub(crate) F);

impl<F> shader::Program<Message> for GlyphProgram<F>
where
    F: Fn(Rectangle) -> GlyphPrimitive,
{
    type State = ();
    type Primitive = GlyphPrimitive;

    fn draw(
        &self,
        _state: &Self::State,
        _cursor: mouse::Cursor,
        bounds: Rectangle,
    ) -> Self::Primitive {
        (self.0)(bounds)
    }
}

#[cfg(test)]
mod tests;
