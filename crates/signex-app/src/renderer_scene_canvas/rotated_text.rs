//! Scene text on the canvas: atlas text, and the rotated and oversize texts
//! iced draws as vector outlines. Layering and caching rules in
//! `docs/RENDERING_RULES.md`, "sch-rotated-text".

use super::*;
use iced::advanced::text as advanced_text;
use iced::alignment;
use signex_gfx::primitive::text::{GlyphMeshDrawer, TextHAlign, TextRoute, TextVAlign};

use crate::scene_glyph_shader::TextSplit;

/// Which texts of the text bucket one replay draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextPass {
    /// Every text: the atlas ones first, the outline ones after (#2166).
    All,
    /// Only the atlas texts; the outline ones are on a layer of their own
    /// ([`draw_outline_texts`]).
    AtlasOnly,
}

/// What one replay handed to the frame. Counted in tests only, for the
/// retained-layer counters; empty otherwise.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct TextPassCounts {
    /// Texts drawn from the glyph atlas.
    #[cfg(test)]
    pub(crate) atlas: u32,
    /// Texts laid out as vector outlines (rotated or oversize).
    #[cfg(test)]
    pub(crate) outlines: u32,
    /// Runs of one kind in draw order. iced starts a section at every switch
    /// from atlas text to outlines (#2128), so this is what stays constant.
    #[cfg(test)]
    pub(crate) runs: u32,
    /// The kind of the last text counted, `true` for atlas.
    #[cfg(test)]
    last: Option<bool>,
}

impl TextPassCounts {
    /// Count one text handed to the frame; `atlas` says whether the glyph atlas
    /// draws it, evaluated only in tests.
    #[cfg(test)]
    fn count(&mut self, atlas: impl FnOnce() -> bool) {
        let atlas = atlas();
        if atlas {
            self.atlas += 1;
        } else {
            self.outlines += 1;
        }
        if self.last != Some(atlas) {
            self.runs += 1;
            self.last = Some(atlas);
        }
    }

    #[cfg(not(test))]
    fn count(&mut self, _atlas: impl FnOnce() -> bool) {}
}

fn to_text_h_align(align: TextHAlign) -> advanced_text::Alignment {
    match align {
        TextHAlign::Left => advanced_text::Alignment::Left,
        TextHAlign::Center => advanced_text::Alignment::Center,
        TextHAlign::Right => advanced_text::Alignment::Right,
    }
}

fn to_text_v_align(align: TextVAlign) -> alignment::Vertical {
    match align {
        TextVAlign::Top => alignment::Vertical::Top,
        TextVAlign::Center => alignment::Vertical::Center,
        TextVAlign::Bottom => alignment::Vertical::Bottom,
    }
}

/// The canvas face for one item. `bold` used to be ignored here while the GPU
/// pipeline honoured it, so the same item rendered at two weights (#645).
/// `italic` maps the same way on both sides; it needs the italic Iosevka
/// faces in `fonts::bundled`, or the request leaves the family (#654).
pub(super) fn canvas_font(text: &TextItem) -> iced::Font {
    // `family_or` is the same call the GPU pipeline's `attrs_for_item` makes,
    // so an item's own family reaches both replays through one rule.
    let family = text.family_or(crate::render_config::CANVAS_FONT_FAMILY);
    let mut font = if family == crate::render_config::CANVAS_FONT_FAMILY {
        crate::render_config::IOSEVKA
    } else {
        crate::fonts::iced_font_for_family(family)
    };
    if text.bold {
        // The weight the family holds nearest bold, as the GPU pipeline asks
        // for it (`held_attrs`), so a family with no bold face stays itself.
        font.weight = crate::fonts::measure::held_bold_weight(family, text.italic)
            .map_or(iced::font::Weight::Bold, iced_weight);
    }
    if text.italic {
        font.style = iced::font::Style::Italic;
    }
    font
}

/// The iced weight nearest the OpenType `weight` (100 to 900).
fn iced_weight(weight: u16) -> iced::font::Weight {
    use iced::font::Weight;
    match weight.saturating_add(50) / 100 {
        0 | 1 => Weight::Thin,
        2 => Weight::ExtraLight,
        3 => Weight::Light,
        4 => Weight::Normal,
        5 => Weight::Medium,
        6 => Weight::Semibold,
        7 => Weight::Bold,
        8 => Weight::ExtraBold,
        _ => Weight::Black,
    }
}

/// Translate-then-rotate placement for a rotated label: the text is drawn at
/// the local origin so its h/v alignment pivots around the anchor. `None` for
/// axis-aligned items, which are placed directly.
pub(super) fn rotated_text_transform(
    text: &TextItem,
    position: Point,
) -> Option<(iced::Vector, iced::Radians)> {
    (!text.is_axis_aligned()).then(|| {
        (
            iced::Vector::new(position.x, position.y),
            iced::Radians(text.rotation),
        )
    })
}

pub(super) fn draw_text_bucket<F>(
    frame: &mut canvas::Frame,
    texts: &[TextItem],
    world_to_screen: F,
    options: SceneDrawOptions,
    pass: TextPass,
) -> TextPassCounts
where
    F: Fn([f32; 2]) -> Point + Copy,
{
    match pass {
        TextPass::All => draw_text_items(
            frame,
            text_draw_order(texts, options).into_iter(),
            world_to_screen,
            options,
        ),
        TextPass::AtlasOnly => draw_text_items(
            frame,
            texts.iter().filter(|text| gpu_stages_text(text, options)),
            world_to_screen,
            options,
        ),
    }
}

/// `texts` with the atlas-drawn ones first and the outline-drawn ones (rotated,
/// oversize) after, each group in scene order. iced opens a new layer at every
/// switch between the two, cache hit or not (#2128); the GPU mount draws them
/// in this order too.
pub(super) fn text_draw_order(texts: &[TextItem], options: SceneDrawOptions) -> Vec<&TextItem> {
    let (atlas, outline): (Vec<&TextItem>, Vec<&TextItem>) = texts
        .iter()
        .partition(|text| gpu_stages_text(text, options));
    atlas.into_iter().chain(outline).collect()
}

/// Canvas pass for a scene whose atlas text draws on the GPU: paints only what
/// the glyph atlas cannot, the rotated and the oversize texts
/// ([`cpu_draws_beside_gpu`]), through the same path as the full replay so
/// they match it pixel for pixel.
pub fn draw_canvas_texts<F>(
    frame: &mut canvas::Frame,
    scene: &Scene,
    world_to_screen: F,
    options: SceneDrawOptions,
) where
    F: Fn([f32; 2]) -> Point + Copy,
{
    draw_outline_texts(frame, scene, world_to_screen, options, None);
}

/// [`draw_canvas_texts`], with what it laid out; only the texts
/// [`outline_layer_draws`] with `split`.
pub(crate) fn draw_outline_texts<F>(
    frame: &mut canvas::Frame,
    scene: &Scene,
    world_to_screen: F,
    options: SceneDrawOptions,
    split: Option<&TextSplit>,
) -> TextPassCounts
where
    F: Fn([f32; 2]) -> Point + Copy,
{
    // Past the atlas ceiling only the canvas draws text (iced turns it into
    // vector outlines), so a GPU-mounted sheet hands it to this overlay too.
    let cpu_texts = scene
        .texts
        .iter()
        .enumerate()
        .filter(|(index, text)| outline_layer_draws(*index, text, options, split))
        .map(|(_, text)| text);
    draw_text_items(frame, cpu_texts, world_to_screen, options)
}

/// Whether the outline texts of `scene` can move to a layer of their own above
/// the rest without changing the paint order: nothing is drawn after the text
/// bucket. The content scene has no overlay or ERC marker items.
pub(crate) fn scene_ends_with_texts(scene: &Scene) -> bool {
    CPU_SCHEMATIC_DRAW_ORDER
        .iter()
        .skip_while(|&&bucket| bucket != SceneBucket::Texts)
        .skip(1)
        .all(|&bucket| bucket_is_empty(scene, bucket))
}

/// Whether the CPU canvas draws any text of `scene` on its outline-text
/// layer: the scene can be split ([`scene_ends_with_texts`]) and holds a text
/// the atlas does not draw.
pub(crate) fn cpu_layer_draws_texts(scene: &Scene, options: SceneDrawOptions) -> bool {
    scene_ends_with_texts(scene)
        && scene
            .texts
            .iter()
            .any(|text| cpu_draws_beside_gpu(text, options))
}

fn bucket_is_empty(scene: &Scene, bucket: SceneBucket) -> bool {
    match bucket {
        SceneBucket::Lines => scene.lines.is_empty(),
        SceneBucket::Circles => scene.circles.is_empty(),
        SceneBucket::Arcs => scene.arcs.is_empty(),
        SceneBucket::Polygons => scene.polygons.is_empty(),
        SceneBucket::TopPolygons => scene.top_polygons.is_empty(),
        SceneBucket::Drawings => scene.drawings.is_empty(),
        SceneBucket::DrawingsFront => scene.drawings_front.is_empty(),
        SceneBucket::Texts => scene.texts.is_empty(),
        SceneBucket::OverlayLines => scene.overlay_lines.is_empty(),
        SceneBucket::OverlayCircles => scene.overlay_circles.is_empty(),
        SceneBucket::OverlayPolygons => scene.overlay_polygons.is_empty(),
        SceneBucket::ErcMarkerLines => scene.erc_marker_lines.is_empty(),
        SceneBucket::ErcMarkerCircles => scene.erc_marker_circles.is_empty(),
        SceneBucket::ErcMarkerPolygons => scene.erc_marker_polygons.is_empty(),
    }
}

/// Open a layer of outline texts with an empty atlas text. The outlines drawn
/// after it then start a section of their own, so the renderer puts them in a
/// layer above the atlas texts of the geometry before, as when both were one
/// frame (#2128).
pub(crate) fn start_above_atlas_texts(frame: &mut canvas::Frame) {
    frame.fill_text(canvas::Text {
        content: String::new(),
        ..canvas::Text::default()
    });
}

/// How `text` is drawn at this scale and display.
pub(crate) fn text_route(text: &TextItem, options: SceneDrawOptions) -> TextRoute {
    let dpr = options.device_px_per_logical_px;
    signex_gfx::primitive::text::text_route(
        text.rotation,
        options.text_px(text.size_mm, text.family.as_deref()) * dpr,
        ATLAS_TEXT_LIMIT_PX * dpr,
    )
}

/// Whether signex's GPU glyph pipeline stages `text`: axis-aligned (the atlas
/// cannot rotate) and within the atlas limit.
pub(crate) fn gpu_stages_text(text: &TextItem, options: SceneDrawOptions) -> bool {
    text_route(text, options) == TextRoute::Atlas
}

/// Whether the canvas draws `text` beside the atlas: everything that is drawn
/// at all and not staged on the GPU, so each text is drawn exactly once. The
/// CPU canvas's own outline layer reads this too, so a GPU-mounted layer that
/// hands its glyph meshes to the GPU needs [`canvas_draws_text`] instead.
pub(crate) fn cpu_draws_beside_gpu(text: &TextItem, options: SceneDrawOptions) -> bool {
    canvas_draws_text(text, options, GlyphMeshDrawer::Canvas)
}

/// [`cpu_draws_beside_gpu`], with who draws the rotated texts of the layer
/// (#3590).
pub(crate) fn canvas_draws_text(
    text: &TextItem,
    options: SceneDrawOptions,
    glyph_meshes: GlyphMeshDrawer,
) -> bool {
    text_route(text, options).canvas_draws(glyph_meshes)
}

/// Whether a layer of outline texts draws `text`, the scene's `index`th: by
/// `split` where the glyph meshes of #3590 are mounted under it, else whenever
/// the atlas does not ([`cpu_draws_beside_gpu`]).
pub(crate) fn outline_layer_draws(
    index: usize,
    text: &TextItem,
    options: SceneDrawOptions,
    split: Option<&TextSplit>,
) -> bool {
    match split {
        Some(split) => split.canvas_draws(index),
        None => cpu_draws_beside_gpu(text, options),
    }
}

/// `text` as iced lays it out at an em of `size_px`, anchored at the origin
/// and unrotated. The glyph meshes are laid out from it too (#3590).
pub(crate) fn canvas_text(text: &TextItem, content: String, size_px: f32) -> canvas::Text {
    canvas::Text {
        content,
        position: Point::ORIGIN,
        color: color_from_rgba(text.color),
        size: iced::Pixels(size_px),
        line_height: iced::widget::text::LineHeight::Relative(
            signex_gfx::primitive::text::LINE_HEIGHT_EM,
        ),
        font: canvas_font(text),
        align_x: to_text_h_align(text.h_align),
        align_y: to_text_v_align(text.v_align),
        ..canvas::Text::default()
    }
}

fn draw_text_items<'a, F>(
    frame: &mut canvas::Frame,
    texts: impl Iterator<Item = &'a TextItem>,
    world_to_screen: F,
    options: SceneDrawOptions,
) -> TextPassCounts
where
    F: Fn([f32; 2]) -> Point + Copy,
{
    let texts: Vec<&TextItem> = texts.filter(|text| !text.content.is_empty()).collect();
    // iced draws oversize text as outlines past its own atlas limit; nothing
    // reaches it that cannot be seen, and what does is bounded, the viewport
    // ahead of the pan margin (#2084). Drawing stays in document order.
    let oversize: Vec<_> = texts
        .iter()
        .map(|text| {
            if text_route(text, options) != TextRoute::CanvasOutline {
                return None;
            }
            let size_px = options.text_px(text.size_mm, text.family.as_deref());
            let position = world_to_screen(text.position);
            let reach = crate::oversize_text::reach(frame, options, text, position, size_px)?;
            Some((text.content.as_str(), reach))
        })
        .collect();
    let admitted = crate::oversize_text::OversizeBudget::default().admit_all(&oversize);
    let mut counts = TextPassCounts::default();
    for (text, admitted) in texts.into_iter().zip(admitted) {
        let size_px = options.text_px(text.size_mm, text.family.as_deref());
        let position = world_to_screen(text.position);
        let route = text_route(text, options);
        let content = match route {
            TextRoute::Skip => continue,
            TextRoute::CanvasOutline => match admitted {
                Some(content) => content.to_string(),
                None => continue,
            },
            TextRoute::Atlas | TextRoute::GlyphMesh => text.content.clone(),
        };
        counts.count(|| route == TextRoute::Atlas);
        let draw_text = canvas_text(text, content, size_px);

        match rotated_text_transform(text, position) {
            None => {
                let mut placed = draw_text;
                placed.position = position;
                frame.fill_text(placed);
            }
            Some((translation, angle)) => frame.with_save(|inner| {
                inner.translate(translation);
                inner.rotate(angle);
                inner.fill_text(draw_text);
            }),
        }
    }
    counts
}
