//! Rotated schematic text on the GPU: the shader program and primitive over
//! [`GlyphPipeline`] (#3590).
//!
//! **Each text is drawn once.** [`GlyphMount::split`] decides for a scene which
//! texts the glyph primitive draws and which the canvas does. The canvas layer
//! of the mount asks the same `GlyphMount` with the same scene, generation and
//! options, so both get one decision, not two that have to agree.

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
    /// The fonts at the last [`Self::take_font_change`].
    canvas_fonts: Option<Version>,
}

impl Default for GlyphMount {
    fn default() -> Self {
        // 0 is the key iced shares between primitives.
        static NEXT_KEY: AtomicU64 = AtomicU64::new(1);
        Self {
            pipeline_key: NEXT_KEY.fetch_add(1, Ordering::Relaxed),
            layouts: GlyphLayouts::default(),
            decision: None,
            canvas_fonts: None,
        }
    }
}

impl GlyphMount {
    /// Names the GPU state of this mount, process-wide; never 0. For every
    /// primitive type it mounts: iced keeps the state of two types apart.
    pub(crate) fn pipeline_key(&self) -> u64 {
        self.pipeline_key
    }

    /// Whether a font was loaded since the last call, for the canvas layer:
    /// what it retains may hold other texts than it now has to draw.
    pub(crate) fn take_font_change(&mut self) -> bool {
        let fonts = Some(font_version());
        std::mem::replace(&mut self.canvas_fonts, fonts) != fonts
    }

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
        self.split_with(font_version(), scene, generation, options)
    }

    fn split_with(
        &mut self,
        fonts: Version,
        scene: &Scene,
        generation: Option<u64>,
        options: SceneDrawOptions,
    ) -> Arc<TextSplit> {
        let view = RouteView::of(options);
        let mut layouts = Vec::new();
        let mut last_split = None;
        let mut same_scene = false;
        if let Some(last) = &mut self.decision {
            same_scene = last.is_of(generation, fonts);
            if same_scene && last.view.is_same(&view) {
                return Arc::clone(&last.split);
            }
            if same_scene {
                layouts = std::mem::take(&mut last.layouts);
            }
            last_split = Some(Arc::clone(&last.split));
        }

        self.layouts.use_fonts(fonts);
        layouts.resize(scene.texts.len(), None);
        let routes: Vec<TextRoute> = scene
            .texts
            .iter()
            .zip(&mut layouts)
            .map(|(text, layout)| route(text, options, layout, &mut self.layouts))
            .collect();

        let (revision, meshes) = match last_split {
            Some(last) if same_scene && last.same_meshes(&routes) => {
                (last.revision, Arc::clone(&last.meshes))
            }
            last => {
                let meshes = mesh_texts(scene, &routes, &layouts);
                // A zoom step builds a new scene, mostly of the same texts.
                let kept = last.filter(|last| {
                    (generation.is_some() || meshes.is_empty()) && same_texts(&last.meshes, &meshes)
                });
                match kept {
                    Some(last) => (last.revision, Arc::clone(&last.meshes)),
                    None => (next_scene_generation(), meshes),
                }
            }
        };
        let split = Arc::new(TextSplit {
            revision,
            meshes,
            routes,
        });
        self.decision = Some(Decision {
            generation,
            fonts,
            view,
            layouts,
            split: Arc::clone(&split),
        });
        split
    }

    /// Whether no layer has asked it anything yet.
    #[cfg(test)]
    pub(crate) fn is_unused(&self) -> bool {
        self.decision.is_none()
    }

    /// Pretend that only the canvas draws `text` right, until a font loads.
    #[cfg(test)]
    pub(crate) fn pin_to_canvas(&mut self, text: &TextItem) {
        self.layouts.use_fonts(font_version());
        self.layouts.pin(text, TextLayout::Canvas);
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
            check: None,
        }
    }
}

/// Which fonts are loaded.
pub(crate) fn font_version() -> Version {
    iced::advanced::graphics::text::font_system()
        .read()
        .expect("iced font system poisoned")
        .version()
}

/// How `text` is drawn on the mount: its [`text_route`], except that a text
/// the meshes cannot draw right stays on the canvas. `layout` is filled in
/// from `layouts` when the route needs it.
fn route(
    text: &TextItem,
    options: SceneDrawOptions,
    layout: &mut Option<TextLayout>,
    layouts: &mut GlyphLayouts,
) -> TextRoute {
    let route = text_route(text, options);
    if route != TextRoute::GlyphMesh {
        return route;
    }
    match layout.get_or_insert_with(|| layouts.layout(text)) {
        TextLayout::Meshes(_) => route,
        TextLayout::Canvas => TextRoute::CanvasOutline,
    }
}

/// The texts of `scene` routed to the glyph primitive, in scene order.
fn mesh_texts(
    scene: &Scene,
    routes: &[TextRoute],
    layouts: &[Option<TextLayout>],
) -> Arc<[MeshText]> {
    scene
        .texts
        .iter()
        .zip(routes.iter().zip(layouts))
        .filter_map(|(text, (route, layout))| match (route, layout) {
            (TextRoute::GlyphMesh, Some(TextLayout::Meshes(glyphs))) => {
                Some(MeshText::new(text, Arc::clone(glyphs)))
            }
            _ => None,
        })
        .collect()
}

/// Whether two lists draw the same. A layout is shared while it is cached, so
/// its identity stands for the content, the face and the fonts.
fn same_texts(a: &[MeshText], b: &[MeshText]) -> bool {
    let same = |a: &MeshText, b: &MeshText| a.text == b.text && Arc::ptr_eq(&a.glyphs, &b.glyphs);
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
}

/// [`GlyphPipeline`] as iced stores it, one per [`GlyphMount`]: built, or
/// refused by the device with the reason (`crate::gpu_check`). A refused one
/// draws nothing.
pub(crate) struct SchematicGlyphPipeline(Result<GlyphPipeline<GlyphKey>, String>);

impl SchematicGlyphPipeline {
    /// Whether the device builds the pipeline; `Err` has the reason.
    pub(crate) fn build(device: &wgpu::Device, format: wgpu::TextureFormat) -> Result<(), String> {
        Self::new_checked(device, format).0.map(drop)
    }

    fn new_checked(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        Self(crate::gpu_check::build_checked(
            device,
            "glyph pipelines",
            || GlyphPipeline::new(device, format),
        ))
    }
}

impl shader::Pipeline for SchematicGlyphPipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self::new_checked(device, format)
    }

    fn trim(&mut self) {
        if let Ok(pipeline) = &mut self.0 {
            pipeline.end_frame();
        }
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
    /// Told if the device refuses the pipeline.
    check: Option<crate::gpu_check::PipelineCheck>,
}

impl GlyphPrimitive {
    /// Tell `check` if the device refuses the pipeline this is drawn with
    /// (#199). Without one a refusal is only logged; either way it draws
    /// nothing.
    #[must_use]
    pub(crate) fn checked_by(mut self, check: Option<crate::gpu_check::PipelineCheck>) -> Self {
        self.check = check;
        self
    }

    /// How many texts it draws.
    #[cfg(test)]
    pub(crate) fn text_count(&self) -> usize {
        self.meshes.len()
    }

    /// The frame in physical pixels: `bounds` is logical, `dpi` the target's.
    fn frame(&self, bounds: &Rectangle, dpi: f32, target_px: [u32; 2]) -> GlyphFrame {
        GlyphFrame {
            bounds: PixelRect {
                x: bounds.x * dpi,
                y: bounds.y * dpi,
                width: bounds.width * dpi,
                height: bounds.height * dpi,
            },
            target_px,
            offset_px: self.offset_px.map(|v| v * dpi),
            scale_px_per_mm: self.scale_px_per_mm * dpi,
            size: TextSizePolicy::new(self.size.min_px * dpi, self.size.max_px * dpi),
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
        crate::gpu_check::PipelineCheck::tell_refusal(self.check.as_ref(), &pipeline.0);
        let Ok(pipeline) = &mut pipeline.0 else {
            return;
        };
        let target_px = [viewport.physical_width(), viewport.physical_height()];
        let frame = self.frame(bounds, viewport.scale_factor(), target_px);
        pipeline.prepare(device, queue, &frame, self.revision, |stage| {
            self.stage(stage);
        });
    }

    fn draw(&self, pipeline: &Self::Pipeline, render_pass: &mut wgpu::RenderPass<'_>) -> bool {
        // Refused: nothing to draw with.
        pipeline
            .0
            .as_ref()
            .map_or(true, |pipeline| pipeline.draw(render_pass))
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
        if let Ok(pipeline) = &pipeline.0 {
            pipeline.render(encoder, target, clip);
        }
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
