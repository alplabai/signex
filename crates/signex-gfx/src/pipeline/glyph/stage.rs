//! The CPU half of the glyph pipeline: which instances, in which draws.

use std::collections::HashMap;
use std::hash::Hash;
use std::ops::Range;
use std::sync::Arc;

use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{AABB, RTree};

use crate::pipeline::glyph_mesh::{
    GlyphId, GlyphMesh, GlyphMeshCache, MeshArena, OutlineCommand, REF_EM_PX, ToleranceBucket,
};
use crate::primitive::glyph::{GlyphInstance, GlyphSizing, GlyphText};

/// Past this many pixels from the origin a text is nowhere near a screen.
const MAX_PX: f32 = 1.0e9;

/// The texts of one glyph primitive, with the meshes they need.
///
/// **Paint order.** Texts are drawn by level, and inside a level by glyph and
/// tolerance bucket. A text's level is one above every earlier text of another
/// colour whose box meets its own, so texts of different colours that could
/// overlap keep scene order. Texts of one RGBA may swap: blending the same
/// colour is the same in any order.
pub struct GlyphStage<K> {
    cache: GlyphMeshCache<K>,
    /// The box of each interned outline that has one.
    ink: HashMap<GlyphId, InkBox>,
    texts: Vec<StagedText>,
    glyphs: Vec<(GlyphId, GlyphInstance)>,

    revision: Option<u64>,
    sizing: Option<GlyphSizing>,
    sizes: Vec<TextSize>,
    /// Scratch, so that a zoom frame allocates nothing.
    next_sizes: Vec<TextSize>,

    instances: Vec<GlyphInstance>,
    draws: Vec<GlyphDraw>,
}

struct StagedText {
    text: GlyphText,
    glyphs: Range<usize>,
    /// Around all its glyphs, unrotated, from the anchor.
    ink: InkBox,
}

/// What a zoom can change about a text.
#[derive(Clone, Copy, PartialEq)]
struct TextSize {
    bucket: Option<ToleranceBucket>,
    /// The size policy holds it, so its overlaps change with the zoom.
    clamped: bool,
}

/// One instanced draw.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct GlyphDraw {
    pub mesh: GlyphMesh,
    pub instances: Range<u32>,
}

impl<K: Hash + Eq + Clone> GlyphStage<K> {
    pub(super) fn new() -> Self {
        Self {
            cache: GlyphMeshCache::new(),
            ink: HashMap::new(),
            texts: Vec::new(),
            glyphs: Vec::new(),
            revision: None,
            sizing: None,
            sizes: Vec::new(),
            next_sizes: Vec::new(),
            instances: Vec::new(),
            draws: Vec::new(),
        }
    }

    /// The id of the glyph `key`; `outline` is asked for only the first time.
    /// See [`GlyphMeshCache::intern`].
    pub fn intern(&mut self, key: &K, outline: impl FnOnce() -> Arc<[OutlineCommand]>) -> GlyphId {
        let mut ink = None;
        let id = self.cache.intern(key, || {
            let outline = outline();
            ink = InkBox::of(&outline);
            outline
        });
        if let Some(ink) = ink {
            self.ink.insert(id, ink);
        }
        id
    }

    /// Add `text` on top of those before it: its glyphs, each with its pen
    /// position in em from the anchor, unrotated. What cannot be drawn is
    /// left out.
    pub fn push(
        &mut self,
        text: &GlyphText,
        glyphs: impl IntoIterator<Item = (GlyphId, [f32; 2])>,
    ) {
        let first = self.glyphs.len();
        let mut ink: Option<InkBox> = None;
        for (glyph, pen_em) in glyphs {
            let (Some(glyph_ink), Some(instance)) =
                (self.ink.get(&glyph), GlyphInstance::new(text, pen_em))
            else {
                continue;
            };
            let placed = glyph_ink.moved(pen_em);
            ink = Some(ink.map_or(placed, |ink| ink.union(placed)));
            self.glyphs.push((glyph, instance));
        }
        if let Some(ink) = ink {
            self.texts.push(StagedText {
                text: *text,
                glyphs: first..self.glyphs.len(),
                ink,
            });
        }
    }

    /// Bring the draws up to date; `true` when the GPU copy must follow.
    pub(super) fn update(
        &mut self,
        revision: u64,
        sizing: GlyphSizing,
        stage: impl FnOnce(&mut Self),
    ) -> bool {
        let restaged = self.revision != Some(revision);
        if restaged {
            self.texts.clear();
            self.glyphs.clear();
            stage(self);
            self.revision = Some(revision);
        } else if self.sizing == Some(sizing) {
            return false;
        }
        self.sizing = Some(sizing);

        self.next_sizes.clear();
        self.next_sizes
            .extend(self.texts.iter().map(|staged| TextSize {
                bucket: sizing.bucket(staged.text.em_mm),
                clamped: sizing.clamps(staged.text.em_mm),
            }));
        let only_scaled =
            self.sizes == self.next_sizes && !self.sizes.iter().any(|size| size.clamped);
        if !restaged && only_scaled {
            return false;
        }
        std::mem::swap(&mut self.sizes, &mut self.next_sizes);
        self.rebuild(sizing);
        true
    }

    fn rebuild(&mut self, sizing: GlyphSizing) {
        let levels = self.levels(sizing);
        let mut order: Vec<(u32, GlyphId, ToleranceBucket, usize)> = Vec::new();
        for ((staged, size), level) in self.texts.iter().zip(&self.sizes).zip(levels) {
            let Some(bucket) = size.bucket else { continue };
            order.extend(
                staged
                    .glyphs
                    .clone()
                    .map(|index| (level, self.glyphs[index].0, bucket, index)),
            );
        }
        order.sort_unstable();

        self.instances.clear();
        self.instances
            .extend(order.iter().map(|&(.., index)| self.glyphs[index].1));

        // One call for the whole frame, so that all its meshes are valid.
        let groups: Vec<_> = order
            .chunk_by(|a, b| (a.0, a.1, a.2) == (b.0, b.1, b.2))
            .collect();
        let wanted: Vec<_> = groups
            .iter()
            .map(|group| (group[0].1, group[0].2))
            .collect();
        let meshes = self.cache.resolve(&wanted);

        self.draws.clear();
        let mut first = 0;
        for (group, mesh) in groups.iter().zip(meshes) {
            let end = first + group.len() as u32;
            if !mesh.is_empty() {
                self.draws.push(GlyphDraw {
                    mesh,
                    instances: first..end,
                });
            }
            first = end;
        }
    }

    /// The paint level of every text.
    fn levels(&self, sizing: GlyphSizing) -> Vec<u32> {
        let mut levels = vec![0; self.texts.len()];
        let one_color = self
            .texts
            .iter()
            .all(|staged| staged.text.color == self.texts[0].text.color);
        if one_color {
            return levels;
        }

        let boxes: Vec<_> = self
            .texts
            .iter()
            .map(|staged| staged.on_screen(sizing))
            .collect();
        let index = RTree::bulk_load(
            boxes
                .iter()
                .enumerate()
                .filter_map(|(i, ink)| {
                    let ink = (*ink)?;
                    Some(GeomWithData::new(
                        Rectangle::from_corners(ink.min, ink.max),
                        i,
                    ))
                })
                .collect(),
        );
        for (i, ink) in boxes.iter().enumerate() {
            let Some(ink) = ink else { continue };
            let level = index
                .locate_in_envelope_intersecting(&AABB::from_corners(ink.min, ink.max))
                .map(|found| found.data)
                .filter(|&j| j < i && self.texts[j].text.color != self.texts[i].text.color)
                .map(|j| levels[j] + 1)
                .max();
            levels[i] = level.unwrap_or(0);
        }
        levels
    }

    pub(super) fn instances(&self) -> &[GlyphInstance] {
        &self.instances
    }

    pub(super) fn draws(&self) -> &[GlyphDraw] {
        &self.draws
    }

    pub(super) fn arena(&self) -> &MeshArena {
        self.cache.arena()
    }

    #[cfg(test)]
    pub(super) fn generation(&self) -> u64 {
        self.cache.generation()
    }
}

impl StagedText {
    /// The box on screen, wherever the pan puts it: before the offset.
    fn on_screen(&self, sizing: GlyphSizing) -> Option<InkBox> {
        let em_px = sizing.em_px(self.text.em_mm);
        let (sin, cos) = self.text.rotation.sin_cos();
        let anchor = self.text.anchor_mm.map(|v| v * sizing.scale_px_per_mm);
        let InkBox { min, max } = self.ink;
        let corners = [min, [max[0], min[1]], max, [min[0], max[1]]].map(|[x, y]| {
            [
                anchor[0] + (x * cos - y * sin) * em_px,
                anchor[1] + (x * sin + y * cos) * em_px,
            ]
        });
        InkBox::around(corners).filter(|ink| {
            [ink.min, ink.max]
                .iter()
                .flatten()
                .all(|v| v.abs() <= MAX_PX)
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct InkBox {
    min: [f32; 2],
    max: [f32; 2],
}

impl InkBox {
    /// Around an outline, in em: its control points hold all of its ink.
    /// `None` for one with no points, or a broken one.
    fn of(outline: &[OutlineCommand]) -> Option<Self> {
        let points = outline.iter().flat_map(|command| match *command {
            OutlineCommand::MoveTo(to) | OutlineCommand::LineTo(to) => vec![to],
            OutlineCommand::QuadTo { control, to } => vec![control, to],
            OutlineCommand::CubicTo {
                control_a,
                control_b,
                to,
            } => vec![control_a, control_b, to],
            OutlineCommand::Close => Vec::new(),
        });
        Self::around(points.map(|point| point.map(|v| v / REF_EM_PX)))
    }

    /// `None` without points, or when one is not finite.
    fn around(points: impl IntoIterator<Item = [f32; 2]>) -> Option<Self> {
        points
            .into_iter()
            .map(|p| {
                p.iter()
                    .all(|v| v.is_finite())
                    .then_some(Self { min: p, max: p })
            })
            .reduce(|a, b| Some(a?.union(b?)))
            .flatten()
    }

    fn union(self, other: Self) -> Self {
        Self {
            min: [0, 1].map(|i| self.min[i].min(other.min[i])),
            max: [0, 1].map(|i| self.max[i].max(other.max[i])),
        }
    }

    fn moved(self, by: [f32; 2]) -> Self {
        Self {
            min: [0, 1].map(|i| self.min[i] + by[i]),
            max: [0, 1].map(|i| self.max[i] + by[i]),
        }
    }
}

#[cfg(test)]
mod tests;
