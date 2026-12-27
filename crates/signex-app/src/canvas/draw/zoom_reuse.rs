//! Reusing the retained outline-text layer across a zoom (#2128): drawn under
//! a scale and a translation instead of laid out again, while the zoom stays
//! inside one quarter-octave bucket of signex's own ([`tolerance_bucket`]),
//! which caps how far the reused flattening error can grow. See
//! `docs/RENDERING_RULES.md`, "sch-rotated-text".

use std::hash::{Hash, Hasher};

use iced::{Point, Rectangle, Size, Vector};
use signex_gfx::primitive::text::{TextItem, TextRaster};
use signex_gfx::scene::Scene;

use crate::renderer_scene_canvas::SceneDrawOptions;
use crate::renderer_scene_canvas::rotated_text::outline_layer_draws;
use crate::scene_glyph_shader::TextSplit;
use crate::schematic_runtime::ScreenTransform;

/// Tolerance buckets per doubling of the scale. The same quarter-octave step
/// as the fork's glyph mesh cache (alplabai/iced#79), but a ratio cap of its
/// own: the fork buckets on the frame transform, which signex's rotate-only
/// text frames keep at its bucket 0, so a zoom reaches the fork as a new font
/// size, not a new bucket. Bound: `docs/RENDERING_RULES.md`, "sch-rotated-text".
const BUCKETS_PER_OCTAVE: f64 = 4.0;

/// The bucket of a device scale (device pixels per mm): its log2 rounded up
/// to a quarter octave. Two scales in one bucket differ by less than
/// 2^(1/4). `None` for a scale that is not finite and positive.
pub(crate) fn tolerance_bucket(scale: f32, device_px_per_logical_px: f32) -> Option<i32> {
    let device = f64::from(scale) * f64::from(device_px_per_logical_px);
    (device.is_finite() && device > 0.0).then(|| (device.log2() * BUCKETS_PER_OCTAVE).ceil() as i32)
}

/// How a retained layer built at one camera is drawn at another: scaled about
/// the frame origin by `scale`, then moved by `shift`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Placement {
    pub(crate) scale: f32,
    pub(crate) shift: Vector,
}

/// The placement that carries geometry built at camera `from` to camera `to`,
/// or `None` when the two scales are in different tolerance buckets, the
/// display differs, or the moved `clip` (where the geometry was built) no
/// longer covers the `viewport`.
pub(crate) fn zoom_placement(
    from: &ScreenTransform,
    to: &ScreenTransform,
    clip: Rectangle,
    viewport: Size,
) -> Option<Placement> {
    if from.device_px_per_logical_px != to.device_px_per_logical_px {
        return None;
    }
    let dpr = to.device_px_per_logical_px;
    if tolerance_bucket(from.scale, dpr)? != tolerance_bucket(to.scale, dpr)? {
        return None;
    }
    let scale = to.scale / from.scale;
    let shift = Vector::new(
        to.offset_x - scale * from.offset_x,
        to.offset_y - scale * from.offset_y,
    );
    let moved = Rectangle::new(
        Point::new(clip.x * scale + shift.x, clip.y * scale + shift.y),
        Size::new(clip.width * scale, clip.height * scale),
    );
    let covers = moved.x <= 0.0
        && moved.y <= 0.0
        && moved.x + moved.width >= viewport.width
        && moved.y + moved.height >= viewport.height;
    covers.then_some(Placement { scale, shift })
}

/// A rectangle in world millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct WorldRect {
    min: [f32; 2],
    max: [f32; 2],
}

impl WorldRect {
    /// The world area under the screen rectangle `screen` at `camera`.
    pub(crate) fn under(screen: Rectangle, camera: &ScreenTransform) -> Self {
        let world = |x: f32, y: f32| {
            [
                (x - camera.offset_x) / camera.scale,
                (y - camera.offset_y) / camera.scale,
            ]
        };
        Self {
            min: world(screen.x, screen.y),
            max: world(screen.x + screen.width, screen.y + screen.height),
        }
    }

    pub(crate) fn intersection(self, other: Self) -> Self {
        Self {
            min: [self.min[0].max(other.min[0]), self.min[1].max(other.min[1])],
            max: [self.max[0].min(other.max[0]), self.max[1].min(other.max[1])],
        }
    }

    /// Whether the disc of radius `reach` about `at` touches the rectangle.
    fn touches(&self, at: [f32; 2], reach: f32) -> bool {
        at[0] + reach >= self.min[0]
            && at[0] - reach <= self.max[0]
            && at[1] + reach >= self.min[1]
            && at[1] - reach <= self.max[1]
    }
}

/// One text of an outline layer: its world anchor and a digest of every field
/// of the scene's [`TextItem`]. The scene build resolves everything that
/// changes drawn text into those fields (theme and focus dimming into the
/// colour, mirroring into rotation and alignment, a hidden or unplaced text
/// into its absence), so equal marks draw equal text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TextMark {
    at: [u32; 2],
    /// How far, in world mm, the drawn text can reach from `at` in any
    /// direction (bits of an `f32`).
    reach: u32,
    digest: u64,
}

/// A conservative bound on how far a text reaches from its anchor: every
/// character, a line break included, at most one em of the face with the
/// smallest cap height, plus two ems for alignment and line height.
fn text_reach_mm(content: &str, size_mm: f32) -> f32 {
    let em_mm = size_mm / signex_types::font::MIN_MM_PER_EM;
    em_mm * (content.chars().count() as f32 + 2.0)
}

impl TextMark {
    fn of(text: &TextItem) -> Self {
        // Exhaustive on purpose: a new `TextItem` field fails to compile here
        // until the digest covers it.
        let TextItem {
            content,
            position,
            size_mm,
            color,
            bold,
            italic,
            family,
            rotation,
            h_align,
            v_align,
            overbars,
        } = text;
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        content.hash(&mut hasher);
        position.map(f32::to_bits).hash(&mut hasher);
        size_mm.to_bits().hash(&mut hasher);
        color.map(f32::to_bits).hash(&mut hasher);
        (bold, italic).hash(&mut hasher);
        family.hash(&mut hasher);
        rotation.to_bits().hash(&mut hasher);
        std::mem::discriminant(h_align).hash(&mut hasher);
        std::mem::discriminant(v_align).hash(&mut hasher);
        overbars.hash(&mut hasher);
        Self {
            at: position.map(f32::to_bits),
            reach: text_reach_mm(content, *size_mm).to_bits(),
            digest: hasher.finish(),
        }
    }

    /// Whether the drawn text can reach into `region`.
    fn touches(&self, region: &WorldRect) -> bool {
        region.touches(self.at.map(f32::from_bits), f32::from_bits(self.reach))
    }
}

/// The texts an outline layer draws from `scene` at `options`, or `None` when
/// one of them is oversize: its drawn part depends on the camera
/// (`oversize_text::reach`), so such a layer is not reused across a zoom.
/// `drawn` is false when the layer draws nothing from this scene; `split` as
/// for [`outline_layer_draws`].
pub(crate) fn outline_text_marks(
    scene: &Scene,
    options: SceneDrawOptions,
    drawn: bool,
    split: Option<&TextSplit>,
) -> Option<Vec<TextMark>> {
    if !drawn {
        return Some(Vec::new());
    }
    scene
        .texts
        .iter()
        .enumerate()
        .filter(|(index, text)| {
            !text.content.is_empty() && outline_layer_draws(*index, text, options, split)
        })
        .map(|(_, text)| {
            (options.text_raster(text) != TextRaster::Oversize).then(|| TextMark::of(text))
        })
        .collect()
}

/// Whether `built` and `live` hold the same texts among those that can reach
/// into `region` (by [`text_reach_mm`], not only by anchor, so a long text
/// anchored outside but drawn inside counts): the layer built from `built`
/// then shows what one built from `live` would. A text one side counts and
/// the other does not (culled from one scene) only causes a rebuild.
pub(crate) fn same_texts_in(built: &[TextMark], live: &[TextMark], region: WorldRect) -> bool {
    let sum = |marks: &[TextMark]| {
        marks
            .iter()
            .filter(|mark| mark.touches(&region))
            .fold((0_usize, 0_u64), |(count, digest), mark| {
                (count + 1, digest.wrapping_add(mark.digest))
            })
    };
    sum(built) == sum(live)
}

/// What a retained outline layer keeps to decide a zoom reuse.
#[derive(Default)]
pub(crate) struct ZoomMarks {
    /// The texts of the last build; `None` when it cannot be reused across a
    /// zoom (an oversize text, or no build yet).
    built: Option<Vec<TextMark>>,
    /// The texts of the scene with this generation, kept so an idle frame
    /// after a reused zoom does not digest every text again.
    live: Option<(u64, Option<Vec<TextMark>>)>,
}

impl ZoomMarks {
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Take the live scene to be the one of `generation`; `marks` runs only
    /// for a scene not seen before.
    pub(crate) fn refresh(
        &mut self,
        generation: u64,
        marks: impl FnOnce() -> Option<Vec<TextMark>>,
    ) {
        if self
            .live
            .as_ref()
            .is_none_or(|(seen, _)| *seen != generation)
        {
            self.live = Some((generation, marks()));
        }
    }

    /// The layer was rebuilt; what it was built from is not known yet.
    pub(crate) fn drop_build(&mut self) {
        self.built = None;
    }

    /// The layer was just built from the live scene.
    pub(crate) fn keep_live_as_built(&mut self) {
        self.built = self.live.as_ref().and_then(|(_, marks)| marks.clone());
    }

    /// Whether the build and the live scene hold the same texts in `region`.
    pub(crate) fn built_matches_live(&self, region: WorldRect) -> bool {
        match (&self.built, &self.live) {
            (Some(built), Some((_, Some(live)))) => same_texts_in(built, live, region),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera(offset: f32, scale: f32) -> ScreenTransform {
        ScreenTransform {
            offset_x: offset,
            offset_y: offset,
            scale,
            device_px_per_logical_px: 1.0,
        }
    }

    fn clip() -> Rectangle {
        Rectangle::new(Point::new(-100.0, -100.0), Size::new(300.0, 300.0))
    }

    #[test]
    fn a_bucket_is_a_quarter_octave_rounded_up() {
        assert_eq!(tolerance_bucket(8.0, 1.0), Some(12));
        assert_eq!(tolerance_bucket(7.0, 1.0), Some(12));
        assert_eq!(tolerance_bucket(8.5, 1.0), Some(13));
        assert_eq!(tolerance_bucket(4.0, 2.0), Some(12), "device pixels count");
        assert_eq!(tolerance_bucket(0.0, 1.0), None);
        assert_eq!(tolerance_bucket(f32::NAN, 1.0), None);
    }

    #[test]
    fn a_zoom_inside_the_bucket_places_the_layer_where_the_camera_went() {
        let (from, to) = (camera(10.0, 7.0), camera(4.0, 7.7));
        let placed = zoom_placement(&from, &to, clip(), Size::new(100.0, 100.0))
            .expect("one bucket, covered");
        // A world point lands where the live camera puts it.
        let world = 3.0_f32;
        let built = from.offset_x + world * from.scale;
        let live = to.offset_x + world * to.scale;
        assert!((built * placed.scale + placed.shift.x - live).abs() < 1e-4);
    }

    #[test]
    fn a_zoom_across_a_bucket_or_out_of_the_clip_is_not_placed() {
        let viewport = Size::new(100.0, 100.0);
        let from = camera(10.0, 7.0);
        assert_eq!(
            zoom_placement(&from, &camera(10.0, 8.5), clip(), viewport),
            None
        );
        assert_eq!(
            zoom_placement(&from, &camera(150.0, 7.0), clip(), viewport),
            None,
            "the clip no longer covers the viewport"
        );
        let display = ScreenTransform {
            device_px_per_logical_px: 2.0,
            ..camera(10.0, 7.0)
        };
        assert_eq!(zoom_placement(&from, &display, clip(), viewport), None);
    }

    #[test]
    fn marks_compare_only_inside_the_region() {
        let text = |x: f32, content: &str| TextItem {
            content: content.into(),
            position: [x, 0.0],
            size_mm: 1.0,
            rotation: 1.5,
            ..TextItem::default()
        };
        let built = [
            TextMark::of(&text(1.0, "A")),
            TextMark::of(&text(50.0, "B")),
        ];
        let live = [TextMark::of(&text(1.0, "A"))];
        let near = WorldRect {
            min: [0.0, -1.0],
            max: [10.0, 1.0],
        };
        assert!(same_texts_in(&built, &live, near));
        let all = WorldRect {
            min: [0.0, -1.0],
            max: [100.0, 1.0],
        };
        assert!(!same_texts_in(&built, &live, all));
        let changed = [TextMark::of(&text(1.0, "C"))];
        assert!(!same_texts_in(&built, &changed, near));
    }

    /// A long text anchored outside the region but reaching into it counts.
    #[test]
    fn a_long_text_anchored_outside_the_region_counts() {
        let long = |color: [f32; 4]| TextItem {
            content: "V".repeat(40),
            position: [30.0, 0.0],
            size_mm: 1.0,
            rotation: 1.5,
            color,
            ..TextItem::default()
        };
        let region = WorldRect {
            min: [0.0, -1.0],
            max: [10.0, 1.0],
        };
        let built = [TextMark::of(&long([1.0; 4]))];
        let live = [TextMark::of(&long([0.5, 0.5, 0.5, 1.0]))];
        assert!(
            !same_texts_in(&built, &live, region),
            "the recoloured text was missed"
        );
    }
}
